use crate::ai::{
    caformer::CaformerOutput,
    gpu_info::GpuVramInfoDto,
    model_manager::ModelId,
    siglip2::ZeroShotPrediction,
    ImageAiAnalysis,
};
use crate::db::{
    classify_tag_status, ensure_tag, get_queue_stats, load_tag_rules, load_tag_thresholds,
    reclassify_auto_tags_for_image, sync_image_fts,
    vector_index::{encode_f32_blob, is_valid_embedding},
    QueueStats, TagRules,
};
use crate::renamer::{execute_batch_rename, RenameOptions};
use crate::state::SharedState;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{atomic::Ordering, Arc};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerProgressPayload {
    pub stats: QueueStats,
    pub active_image_id: Option<i64>,
    pub active_provider: String,
    pub gpu: Option<GpuVramInfoDto>,
}

fn persist_analysis(
    conn: &Connection,
    image_id: i64,
    analysis: &ImageAiAnalysis,
) -> Result<bool> {
    conn.execute_batch("SAVEPOINT sp_persist_analysis")?;
    let res = (|| -> Result<bool> {
        let exists: Option<i64> = conn
            .query_row(
                "SELECT id FROM images WHERE id = ?1",
                params![image_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(false);
        }

        // Load existing user decisions (confirmed or dismissed tags) so we never overwrite manual curation
        let mut protected_tag_ids: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn.prepare(
            "SELECT tag_id FROM image_tags WHERE image_id = ?1 AND status IN ('confirmed', 'dismissed')",
        )?;
        let rows = stmt.query_map(params![image_id], |r| r.get::<_, i64>(0))?;
        for r in rows.flatten() {
            protected_tag_ids.insert(r);
        }
    }

    // Clear previous non-confirmed auto-tagging predictions
    conn.execute(
        "DELETE FROM image_tags WHERE image_id = ?1 AND status NOT IN ('confirmed', 'dismissed')",
        params![image_id],
    )?;
    conn.execute("DELETE FROM ocr_blocks WHERE image_id = ?1", params![image_id])?;

    let thresholds = load_tag_thresholds(conn);
    let tag_rules = load_tag_rules(conn);
    let alias_map = tag_rules.parsed_aliases();
    let blacklist_set = tag_rules.parsed_blacklist();

    // Save active Art/Booru Tagger tags classified against configured live thresholds, aliases & blacklist
    let tagger_mid_opt = analysis.tagger_model_id.as_deref();
    let tagger_source = tagger_mid_opt
        .and_then(|s| ModelId::from_id(s).ok())
        .map(|m| m.tagger_source_label())
        .unwrap_or("caformer");

    for pred in &analysis.caformer_tags {
        let Some(mapped_name) =
            TagRules::transform_prediction(&pred.name, &alias_map, &blacklist_set)
        else {
            continue;
        };
        let effective_cat = if mapped_name != pred.name && pred.category == "meta" {
            "general"
        } else {
            pred.category.as_str()
        };
        let tag_id = ensure_tag(conn, &mapped_name, effective_cat)?;
        if !protected_tag_ids.contains(&tag_id) {
            let status = classify_tag_status(effective_cat, pred.confidence, &thresholds);
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(image_id, tag_id) DO UPDATE SET
                    source = CASE WHEN excluded.confidence > image_tags.confidence THEN excluded.source ELSE image_tags.source END,
                    confidence = MAX(image_tags.confidence, excluded.confidence)",
                params![image_id, tag_id, status, tagger_source, pred.confidence as f64],
            )?;
        }
    }

    // Save SigLIP 2 zero-shot meme / pop-culture / custom tags classified with Booru categories
    for pred in &analysis.siglip_tags {
        let Some(mapped_name) =
            TagRules::transform_prediction(&pred.name, &alias_map, &blacklist_set)
        else {
            continue;
        };
        let effective_cat = if pred.category.is_empty() {
            "general"
        } else {
            pred.category.as_str()
        };
        let tag_id = ensure_tag(conn, &mapped_name, effective_cat)?;
        if !protected_tag_ids.contains(&tag_id) {
            let status = classify_tag_status(effective_cat, pred.confidence, &thresholds);
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (?1, ?2, ?3, 'siglip2', ?4)
                 ON CONFLICT(image_id, tag_id) DO UPDATE SET
                    source = CASE WHEN excluded.confidence > image_tags.confidence THEN excluded.source ELSE image_tags.source END,
                    confidence = MAX(image_tags.confidence, excluded.confidence)",
                params![image_id, tag_id, status, pred.confidence as f64],
            )?;
        }
    }

    // Save PP-OCRv6s text lines
    let mut full_ocr_lines = Vec::new();
    for line in &analysis.ocr_lines {
        full_ocr_lines.push(line.text.clone());
        let bbox_json = serde_json::to_string(&line.bbox)?;
        conn.execute(
            "INSERT INTO ocr_blocks (image_id, text, confidence, bbox_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![image_id, line.text, line.confidence as f64, bbox_json],
        )?;
    }

    if !full_ocr_lines.is_empty() {
        // Also suggest 'has_text' searchable tag when substantial OCR text is detected
        let total_chars: usize = full_ocr_lines.iter().map(|s| s.len()).sum();
        if total_chars >= 6 {
            let text_tag_id = ensure_tag(conn, "text", "general")?;
            if !protected_tag_ids.contains(&text_tag_id) {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO image_tags (image_id, tag_id, status, source, confidence)
                     VALUES (?1, ?2, 'searchable_suggestion', 'ocr', 0.85)",
                    params![image_id, text_tag_id],
                );
            }
        }
    }

    // Save SigLIP 2 L2-normalized embedding keyed by active semantic model_id
    if let Some(ref emb) = analysis.embedding {
        if is_valid_embedding(emb) {
            let model_id = analysis
                .semantic_model_id
                .as_deref()
                .unwrap_or("siglip2_base");
            let blob = encode_f32_blob(emb);
            conn.execute(
                "INSERT INTO image_embeddings (image_id, model_id, dim, vector)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(image_id, model_id) DO UPDATE SET dim = excluded.dim, vector = excluded.vector",
                params![image_id, model_id, emb.len() as i64, blob],
            )?;
        }
    }

    // Always recompute status from final MAX(confidence) + tag category so merged CAFormer/SigLIP2 tags never drift
    reclassify_auto_tags_for_image(conn, image_id, &thresholds)?;

    let full_ocr = full_ocr_lines.join("\n");
    let tagger_mid_str = tagger_mid_opt.unwrap_or("");
    conn.execute(
        "UPDATE images
         SET rating = ?1,
             ocr_full_text = ?2,
             tagger_model_id = ?3,
             tag_status = 'done',
             tag_error = '',
             tagged_at = CURRENT_TIMESTAMP
         WHERE id = ?4",
        params![analysis.rating, full_ocr, tagger_mid_str, image_id],
    )?;

    sync_image_fts(conn, image_id)?;
    Ok(true)
    })();

    match res {
        Ok(saved) => {
            conn.execute_batch("RELEASE SAVEPOINT sp_persist_analysis")?;
            Ok(saved)
        }
        Err(e) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO SAVEPOINT sp_persist_analysis; RELEASE SAVEPOINT sp_persist_analysis;",
            );
            Err(e)
        }
    }
}

/// Fast tagger-only persistence used when re-tagging images after switching Booru/Art Tagger presets
/// without re-running PP-OCR or SigLIP 2 embeddings.
/// When `mark_done_if_untagged` is false (because PP-OCR or SigLIP 2 is also installed and hasn't run
/// on an untagged/pending image yet), `tag_status` and `tagged_at` are preserved so full tagging isn't skipped.
pub fn persist_tagger_only(
    conn: &Connection,
    image_id: i64,
    model: ModelId,
    output: &CaformerOutput,
    mark_done_if_untagged: bool,
) -> Result<bool> {
    conn.execute_batch("SAVEPOINT sp_persist_tagger_only")?;
    let res = (|| -> Result<bool> {
        let existing_status: Option<String> = conn
            .query_row(
                "SELECT tag_status FROM images WHERE id = ?1",
                params![image_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(cur_status) = existing_status else {
            return Ok(false);
        };

        let mut protected_tag_ids: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn.prepare(
            "SELECT tag_id FROM image_tags WHERE image_id = ?1 AND status IN ('confirmed', 'dismissed')",
        )?;
        let rows = stmt.query_map(params![image_id], |r| r.get::<_, i64>(0))?;
        for r in rows.flatten() {
            protected_tag_ids.insert(r);
        }
    }

    conn.execute(
        "DELETE FROM image_tags
         WHERE image_id = ?1
           AND source NOT IN ('manual', 'ocr', 'siglip2')
           AND status NOT IN ('confirmed', 'dismissed')",
        params![image_id],
    )?;

    let thresholds = load_tag_thresholds(conn);
    let tag_rules = load_tag_rules(conn);
    let alias_map = tag_rules.parsed_aliases();
    let blacklist_set = tag_rules.parsed_blacklist();
    let tagger_source = model.tagger_source_label();

    for pred in &output.tags {
        let Some(mapped_name) =
            TagRules::transform_prediction(&pred.name, &alias_map, &blacklist_set)
        else {
            continue;
        };
        let effective_cat = if mapped_name != pred.name && pred.category == "meta" {
            "general"
        } else {
            pred.category.as_str()
        };
        let tag_id = ensure_tag(conn, &mapped_name, effective_cat)?;
        if !protected_tag_ids.contains(&tag_id) {
            let status = classify_tag_status(effective_cat, pred.confidence, &thresholds);
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(image_id, tag_id) DO UPDATE SET
                    source = CASE WHEN excluded.confidence > image_tags.confidence THEN excluded.source ELSE image_tags.source END,
                    confidence = MAX(image_tags.confidence, excluded.confidence)",
                params![image_id, tag_id, status, tagger_source, pred.confidence as f64],
            )?;
        }
    }

    reclassify_auto_tags_for_image(conn, image_id, &thresholds)?;

    let should_mark_done = cur_status == "done"
        || (mark_done_if_untagged && !matches!(cur_status.as_str(), "pending" | "processing"));

    if should_mark_done {
        conn.execute(
            "UPDATE images
             SET rating = ?1,
                 tagger_model_id = ?2,
                 tag_status = 'done',
                 tag_error = '',
                 tagged_at = COALESCE(tagged_at, CURRENT_TIMESTAMP)
             WHERE id = ?3",
            params![output.rating, model.as_str(), image_id],
        )?;
    } else {
        conn.execute(
            "UPDATE images
             SET rating = ?1,
                 tagger_model_id = ?2
             WHERE id = ?3",
            params![output.rating, model.as_str(), image_id],
        )?;
    }

    sync_image_fts(conn, image_id)?;
    Ok(true)
    })();

    match res {
        Ok(saved) => {
            conn.execute_batch("RELEASE SAVEPOINT sp_persist_tagger_only")?;
            Ok(saved)
        }
        Err(e) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO SAVEPOINT sp_persist_tagger_only; RELEASE SAVEPOINT sp_persist_tagger_only;",
            );
            Err(e)
        }
    }
}

/// Fast semantic-only persistence used when re-indexing embeddings & zero-shot meme/custom tags
/// without re-running CAFormer or PP-OCR.
pub fn persist_semantic_only(
    conn: &Connection,
    image_id: i64,
    model_id: &str,
    embedding: &[f32],
    siglip_tags: &[ZeroShotPrediction],
) -> Result<bool> {
    if !is_valid_embedding(embedding) {
        anyhow::bail!("Computed embedding contains non-finite or zero values");
    }
    conn.execute_batch("SAVEPOINT sp_persist_semantic_only")?;
    let res = (|| -> Result<bool> {
        let exists: Option<i64> = conn
            .query_row(
                "SELECT id FROM images WHERE id = ?1",
                params![image_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(false);
        }

        let mut protected_tag_ids: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn.prepare(
            "SELECT tag_id FROM image_tags WHERE image_id = ?1 AND status IN ('confirmed', 'dismissed')",
        )?;
        let rows = stmt.query_map(params![image_id], |r| r.get::<_, i64>(0))?;
        for r in rows.flatten() {
            protected_tag_ids.insert(r);
        }
    }

    conn.execute(
        "DELETE FROM image_tags WHERE image_id = ?1 AND source = 'siglip2' AND status NOT IN ('confirmed', 'dismissed')",
        params![image_id],
    )?;

    let thresholds = load_tag_thresholds(conn);
    let tag_rules = load_tag_rules(conn);
    let alias_map = tag_rules.parsed_aliases();
    let blacklist_set = tag_rules.parsed_blacklist();

    for pred in siglip_tags {
        let Some(mapped_name) =
            TagRules::transform_prediction(&pred.name, &alias_map, &blacklist_set)
        else {
            continue;
        };
        let effective_cat = if pred.category.is_empty() {
            "general"
        } else {
            pred.category.as_str()
        };
        let tag_id = ensure_tag(conn, &mapped_name, effective_cat)?;
        if !protected_tag_ids.contains(&tag_id) {
            let status = classify_tag_status(effective_cat, pred.confidence, &thresholds);
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (?1, ?2, ?3, 'siglip2', ?4)
                 ON CONFLICT(image_id, tag_id) DO UPDATE SET
                    source = CASE WHEN excluded.confidence > image_tags.confidence THEN excluded.source ELSE image_tags.source END,
                    confidence = MAX(image_tags.confidence, excluded.confidence)",
                params![image_id, tag_id, status, pred.confidence as f64],
            )?;
        }
    }

    let blob = encode_f32_blob(embedding);
    conn.execute(
        "INSERT INTO image_embeddings (image_id, model_id, dim, vector)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(image_id, model_id) DO UPDATE SET dim = excluded.dim, vector = excluded.vector",
        params![image_id, model_id, embedding.len() as i64, blob],
    )?;

    // Recompute status for all non-confirmed/non-dismissed auto-tags on this image from final MAX(confidence)
    reclassify_auto_tags_for_image(conn, image_id, &thresholds)?;

    sync_image_fts(conn, image_id)?;
    Ok(true)
    })();

    match res {
        Ok(saved) => {
            conn.execute_batch("RELEASE SAVEPOINT sp_persist_semantic_only")?;
            Ok(saved)
        }
        Err(e) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO SAVEPOINT sp_persist_semantic_only; RELEASE SAVEPOINT sp_persist_semantic_only;",
            );
            Err(e)
        }
    }
}

pub fn spawn_background_worker(app: AppHandle, state: Arc<SharedState>) {
    tauri::async_runtime::spawn(async move {
        // Reset any interrupted 'processing' rows from previous session back to 'pending'
        {
            let conn = state.db.lock();
            let _ = conn.execute(
                "UPDATE images SET tag_status = 'pending' WHERE tag_status = 'processing'",
                [],
            );
        }

        let mut last_emitted_vram: Option<(u64, u64)> = None;

        loop {
            // Check if worker is paused (e.g. during database reset) or if any model is installed
            let is_paused = state.worker_paused.load(Ordering::SeqCst);
            let any_model_ready = !is_paused && state.has_any_installed_model();
            let next_job: Option<(i64, String, bool, String)> = if any_model_ready {
                let conn = state.db.lock();
                if state.worker_paused.load(Ordering::SeqCst) {
                    None
                } else {
                    let job = conn
                        .query_row(
                            "SELECT i.id, i.file_path, f.auto_rename, f.rename_template
                             FROM images i
                             JOIN folders f ON f.id = i.folder_id
                             WHERE i.tag_status = 'pending'
                             ORDER BY i.id ASC
                             LIMIT 1",
                            [],
                            |r| {
                                Ok((
                                    r.get::<_, i64>(0)?,
                                    r.get::<_, String>(1)?,
                                    r.get::<_, i64>(2)? != 0,
                                    r.get::<_, String>(3)?,
                                ))
                            },
                        )
                        .optional()
                        .unwrap_or(None);

                    if let Some((img_id, _, _, _)) = &job {
                        state.worker_busy.store(true, Ordering::SeqCst);
                        let _ = conn.execute(
                            "UPDATE images SET tag_status = 'processing' WHERE id = ?1",
                            params![img_id],
                        );
                    }
                    job
                }
            } else {
                None
            };

            let Some((image_id, file_path, auto_rename, rename_template)) = next_job else {
                // Unload ONNX sessions from GPU VRAM after 90s idle
                let unloaded = {
                    let mut ai = state.ai.lock();
                    let did_unload = ai.unload_if_idle(90);
                    if did_unload {
                        let (sem, _) = state.sync_semantic_cache_from_ai(&ai);
                        Some(sem)
                    } else {
                        None
                    }
                };
                if let Some(sem) = unloaded {
                    state.emit_semantic_status(&app, "idle", sem);
                    let stats = {
                        let conn = state.db.lock();
                        get_queue_stats(&conn).unwrap_or_default()
                    };
                    let prov = state.ai.lock().active_provider().to_string();
                    let gpu = state.sample_gpu_vram();
                    if let Some(ref g) = gpu {
                        last_emitted_vram = Some((g.system_used_bytes, g.app_used_bytes));
                    }
                    let _ = app.emit(
                        "tagging://progress",
                        WorkerProgressPayload {
                            stats,
                            active_image_id: None,
                            active_provider: prov,
                            gpu,
                        },
                    );
                } else if let Some(gpu) = state.sample_gpu_vram() {
                    let changed = match last_emitted_vram {
                        None => true,
                        Some((prev_sys, prev_app)) => {
                            gpu.system_used_bytes.abs_diff(prev_sys) >= 24 * 1024 * 1024
                                || gpu.app_used_bytes.abs_diff(prev_app) >= 16 * 1024 * 1024
                        }
                    };
                    if changed {
                        last_emitted_vram = Some((gpu.system_used_bytes, gpu.app_used_bytes));
                        let _ = app.emit("gpu://vram-updated", gpu);
                    }
                }
                tokio::select! {
                    _ = state.worker_wake.notified() => {},
                    _ = tokio::time::sleep(Duration::from_secs(4)) => {},
                }
                continue;
            };

            state.worker_busy.store(true, Ordering::SeqCst);

            // Emit processing state
            {
                let stats = {
                    let conn = state.db.lock();
                    get_queue_stats(&conn).unwrap_or(QueueStats {
                        processing: 1,
                        ..QueueStats::default()
                    })
                };
                let prov = state.ai.lock().active_provider().to_string();
                let gpu = state.sample_gpu_vram();
                if let Some(ref g) = gpu {
                    last_emitted_vram = Some((g.system_used_bytes, g.app_used_bytes));
                }
                let _ = app.emit(
                    "tagging://progress",
                    WorkerProgressPayload {
                        stats,
                        active_image_id: Some(image_id),
                        active_provider: prov,
                        gpu,
                    },
                );
            }

            // Run heavy image decode + ONNX DirectML inference on blocking thread pool
            let state_clone = Arc::clone(&state);
            let app_for_sem = app.clone();
            let path_buf = PathBuf::from(&file_path);
            let infer_res = tokio::task::spawn_blocking(move || -> Result<ImageAiAnalysis> {
                let img = crate::indexer::media::decode_image_forgiving(&path_buf)?;
                let mut ai = state_clone.ai.lock();
                let was_loaded = ai.is_semantic_text_loaded();
                let res = ai.analyze_image(&img);
                let (sem, now_loaded) = state_clone.sync_semantic_cache_from_ai(&ai);
                if !was_loaded && now_loaded {
                    state_clone.emit_semantic_status(&app_for_sem, "ready", sem);
                }
                res
            })
            .await;

            match infer_res {
                Ok(Ok(analysis)) => {
                    let mut saved_in_db = false;
                    {
                        let conn = state.db.lock();
                        match persist_analysis(&conn, image_id, &analysis) {
                            Ok(saved) => {
                                saved_in_db = saved;
                                if saved && auto_rename {
                                    let opts = RenameOptions {
                                        template: rename_template,
                                        ..RenameOptions::default()
                                    };
                                    let _ = execute_batch_rename(&conn, &[image_id], &opts);
                                }
                            }
                            Err(e) => {
                                let _ = conn.execute(
                                    "UPDATE images SET tag_status = 'error', tag_error = ?1 WHERE id = ?2",
                                    params![e.to_string(), image_id],
                                );
                            }
                        }
                    }
                    if saved_in_db {
                        if let (Some(emb), Some(sem_mid)) =
                            (&analysis.embedding, &analysis.semantic_model_id)
                        {
                            state
                                .vector_index
                                .write()
                                .upsert_for_model(sem_mid, image_id, emb);
                        }
                    }
                    let _ = app.emit("tagging://image-updated", image_id);
                }
                Ok(Err(err)) => {
                    let conn = state.db.lock();
                    let _ = conn.execute(
                        "UPDATE images SET tag_status = 'error', tag_error = ?1 WHERE id = ?2",
                        params![err.to_string(), image_id],
                    );
                    let _ = app.emit("tagging://image-updated", image_id);
                }
                Err(join_err) => {
                    let conn = state.db.lock();
                    let _ = conn.execute(
                        "UPDATE images SET tag_status = 'error', tag_error = ?1 WHERE id = ?2",
                        params![join_err.to_string(), image_id],
                    );
                }
            }

            state.worker_busy.store(false, Ordering::SeqCst);

            // Emit updated queue stats
            {
                let stats = {
                    let conn = state.db.lock();
                    get_queue_stats(&conn).unwrap_or_default()
                };
                let prov = state.ai.lock().active_provider().to_string();
                let gpu = state.sample_gpu_vram();
                if let Some(ref g) = gpu {
                    last_emitted_vram = Some((g.system_used_bytes, g.app_used_bytes));
                }
                let _ = app.emit(
                    "tagging://progress",
                    WorkerProgressPayload {
                        stats,
                        active_image_id: None,
                        active_provider: prov,
                        gpu,
                    },
                );
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::caformer::CaformerPrediction;
    use crate::db::schema;

    #[test]
    fn test_persist_tagger_only_replaces_old_tagger_but_keeps_siglip_ocr_and_manual() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (id, path) VALUES (1, 'C:\\Test')", [])?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256, ocr_full_text, tagger_model_id, tag_status)
             VALUES (1, 1, 'C:\\Test\\1.png', '1.png', '1.png', 'h1', 'hello world', 'caformer_b36', 'done')",
            [],
        )?;

        let t_old = ensure_tag(&conn, "old_caformer_tag", "general")?;
        let t_manual = ensure_tag(&conn, "my_favorite", "general")?;
        let t_siglip = ensure_tag(&conn, "pepe_the_frog", "character")?;
        let t_ocr = ensure_tag(&conn, "text", "general")?;

        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (1, ?1, 'searchable_suggestion', 'caformer', 0.80)",
            params![t_old],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (1, ?1, 'confirmed', 'manual', 1.0)",
            params![t_manual],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (1, ?1, 'searchable_suggestion', 'siglip2', 0.88)",
            params![t_siglip],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (1, ?1, 'searchable_suggestion', 'ocr', 0.85)",
            params![t_ocr],
        )?;

        let out = CaformerOutput {
            rating: "sensitive".to_string(),
            tags: vec![
                CaformerPrediction {
                    name: "1girl".to_string(),
                    category: "general".to_string(),
                    confidence: 0.96,
                },
                CaformerPrediction {
                    name: "watercolor_(medium)".to_string(),
                    category: "style".to_string(),
                    confidence: 0.72,
                },
            ],
        };

        persist_tagger_only(&conn, 1, ModelId::PixaiTaggerV1, &out, false)?;

        let (rating, tagger_mid, ocr_txt): (String, String, String) = conn.query_row(
            "SELECT rating, tagger_model_id, ocr_full_text FROM images WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        assert_eq!(rating, "sensitive");
        assert_eq!(tagger_mid, "pixai_v1");
        assert_eq!(ocr_txt, "hello world");

        let mut stmt = conn.prepare(
            "SELECT t.name, it.source FROM image_tags it JOIN tags t ON t.id = it.tag_id WHERE it.image_id = 1 ORDER BY t.name",
        )?;
        let saved: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .flatten()
            .collect();

        assert!(saved.iter().all(|(n, _)| n != "old_caformer_tag"));
        assert!(saved.contains(&("1girl".to_string(), "pixai_v1".to_string())));
        assert!(saved.contains(&("watercolor_(medium)".to_string(), "pixai_v1".to_string())));
        assert!(saved.contains(&("my_favorite".to_string(), "manual".to_string())));
        assert!(saved.contains(&("pepe_the_frog".to_string(), "siglip2".to_string())));
        assert!(saved.contains(&("text".to_string(), "ocr".to_string())));

        // Verify an untagged image stays 'untagged' when OCR/SigLIP2 still need to run (`mark_done_if_untagged = false`)
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256, tag_status)
             VALUES (2, 1, 'C:\\Test\\2.png', '2.png', '2.png', 'h2', 'untagged')",
            [],
        )?;
        persist_tagger_only(&conn, 2, ModelId::PixaiTaggerV1, &out, false)?;
        let (st2, tagged_at2, mid2): (String, Option<String>, String) = conn.query_row(
            "SELECT tag_status, tagged_at, tagger_model_id FROM images WHERE id = 2",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        assert_eq!(st2, "untagged");
        assert!(tagged_at2.is_none());
        assert_eq!(mid2, "pixai_v1");
        Ok(())
    }
}
