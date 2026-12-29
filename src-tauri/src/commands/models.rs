use crate::ai::{
    concepts::count_ocr_alnum_chars,
    gpu_info::GpuVramInfoDto,
    model_manager::{download_model_bundle, list_models_status, ModelId, ModelInfoDto},
    worker::{persist_semantic_only, persist_tagger_only},
};
use crate::db::{prune_orphan_tags, set_setting};
use crate::state::SharedState;
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering, Arc};
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsOverviewDto {
    pub models_root: String,
    pub active_provider: String,
    pub active_tagger_model: String,
    pub active_semantic_model: String,
    pub total_images: i64,
    pub indexed_for_active_tagger: i64,
    pub indexed_for_active_model: i64,
    pub gpu: Option<GpuVramInfoDto>,
    pub models: Vec<ModelInfoDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticReindexProgress {
    pub model_id: String,
    pub processed: usize,
    pub total: usize,
}

fn build_models_overview(state: &SharedState) -> Result<ModelsOverviewDto, String> {
    let (root, provider, active_tagger, active_sem, loaded_models) = {
        let ai = state.ai.lock();
        (
            ai.models_root().to_path_buf(),
            ai.active_provider().to_string(),
            ai.tagger_model(),
            ai.semantic_model(),
            ai.loaded_model_ids(),
        )
    };

    let (total_images, indexed_by_model) = {
        let conn = state.db.lock();
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM images", [], |r| r.get(0))
            .unwrap_or(0);
        let mut map: HashMap<String, i64> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT ie.model_id, COUNT(*)
             FROM image_embeddings ie
             JOIN images i ON i.id = ie.image_id
             GROUP BY ie.model_id",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            }) {
                for row in rows.flatten() {
                    map.insert(row.0, row.1);
                }
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT tagger_model_id, COUNT(*)
             FROM images
             WHERE tagger_model_id != ''
             GROUP BY tagger_model_id",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            }) {
                for row in rows.flatten() {
                    map.insert(row.0, row.1);
                }
            }
        }
        (total, map)
    };

    let active_tagger_str = active_tagger.as_str().to_string();
    let indexed_for_active_tagger = indexed_by_model
        .get(&active_tagger_str)
        .copied()
        .unwrap_or(0);

    let active_sem_str = active_sem.as_str().to_string();
    let indexed_for_active_model = indexed_by_model
        .get(&active_sem_str)
        .copied()
        .unwrap_or(0);
    let models = list_models_status(&root, &indexed_by_model, &loaded_models);
    let gpu = state.sample_gpu_vram();

    Ok(ModelsOverviewDto {
        models_root: root.to_string_lossy().to_string(),
        active_provider: provider,
        active_tagger_model: active_tagger_str,
        active_semantic_model: active_sem_str,
        total_images,
        indexed_for_active_tagger,
        indexed_for_active_model,
        gpu,
        models,
    })
}

#[tauri::command]
pub fn get_models_overview(state: State<'_, Arc<SharedState>>) -> Result<ModelsOverviewDto, String> {
    build_models_overview(&state)
}

#[tauri::command]
pub fn set_active_tagger_model(
    state: State<'_, Arc<SharedState>>,
    model_id: String,
) -> Result<ModelsOverviewDto, String> {
    let model = ModelId::from_id(&model_id).map_err(|e| e.to_string())?;
    if !model.is_tagger() {
        return Err(format!("{model_id} is not an Art/Booru tagger model"));
    }

    {
        let conn = state.db.lock();
        set_setting(&conn, "tagger_model_id", model.as_str()).map_err(|e| e.to_string())?;
    }
    {
        let mut ai = state.ai.lock();
        ai.set_tagger_model(model);
    }
    if state.has_any_installed_model() {
        state.worker_wake.notify_one();
    }

    build_models_overview(&state)
}

#[tauri::command]
pub fn set_active_semantic_model(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    model_id: String,
) -> Result<ModelsOverviewDto, String> {
    let model = ModelId::from_id(&model_id).map_err(|e| e.to_string())?;
    if !model.is_semantic() {
        return Err(format!("{model_id} is not a semantic search model"));
    }

    let (sem, loaded) = {
        let mut ai = state.ai.lock();
        ai.set_semantic_model(model);
        state.sync_semantic_cache_from_ai(&ai)
    };
    state.emit_semantic_status(&app, if loaded { "ready" } else { "idle" }, sem);
    {
        let conn = state.db.lock();
        set_setting(&conn, "semantic_model_id", model.as_str()).map_err(|e| e.to_string())?;
        let mut idx = state.vector_index.write();
        let _ = idx.load_from_conn(&conn, model.as_str());
    }

    build_models_overview(&state)
}

#[tauri::command]
pub fn set_custom_models_dir(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    path: String,
) -> Result<ModelsOverviewDto, String> {
    let target = PathBuf::from(&path);
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    {
        let conn = state.db.lock();
        if target == state.default_models_dir {
            let _ = conn.execute("DELETE FROM app_settings WHERE key = 'models_dir'", []);
        } else {
            set_setting(&conn, "models_dir", &path).map_err(|e| e.to_string())?;
        }
    }
    let (sem, loaded) = {
        let mut ai = state.ai.lock();
        ai.set_models_root(target);
        state.sync_semantic_cache_from_ai(&ai)
    };
    state.emit_semantic_status(&app, if loaded { "ready" } else { "idle" }, sem);
    if state.has_any_installed_model() {
        state.worker_wake.notify_one();
    }
    build_models_overview(&state)
}

#[tauri::command]
pub async fn download_ai_model(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    model_id: String,
) -> Result<ModelsOverviewDto, String> {
    let model = ModelId::from_id(&model_id).map_err(|e| e.to_string())?;
    {
        let mut active = state.active_downloads.lock();
        if !active.insert(model) {
            return Err(format!(
                "{} is already being downloaded",
                model.display_name()
            ));
        }
    }

    struct ActiveDownloadGuard {
        state: Arc<SharedState>,
        model: ModelId,
    }
    impl Drop for ActiveDownloadGuard {
        fn drop(&mut self) {
            self.state.active_downloads.lock().remove(&self.model);
        }
    }
    let _dl_guard = ActiveDownloadGuard {
        state: Arc::clone(&state),
        model,
    };

    let root = state.current_models_dir();
    let app_for_events = app.clone();

    // Unload in-memory ONNX sessions if re-downloading a model so Windows file locks don't block rename
    {
        let mut ai = state.ai.lock();
        if (model.is_tagger() && ai.tagger_model() == model)
            || (model.is_semantic() && ai.semantic_model() == model)
            || model == ModelId::PpOcrV6s
        {
            ai.unload_all();
            let (sem, _) = state.sync_semantic_cache_from_ai(&ai);
            state.emit_semantic_status(&app, "idle", sem);
        }
    }

    download_model_bundle(model, &root, move |ev| {
        let _ = app_for_events.emit("models://download-progress", ev);
    })
    .await
    .map_err(|e| e.to_string())?;

    if model.is_tagger() {
        state.ai.lock().set_tagger_model(model);
        let conn = state.db.lock();
        let _ = set_setting(&conn, "tagger_model_id", model.as_str());
    } else if model.is_semantic() {
        let (sem, loaded) = {
            let mut ai = state.ai.lock();
            ai.set_semantic_model(model);
            state.sync_semantic_cache_from_ai(&ai)
        };
        state.emit_semantic_status(&app, if loaded { "ready" } else { "idle" }, sem);
        let conn = state.db.lock();
        let _ = set_setting(&conn, "semantic_model_id", model.as_str());
        let mut idx = state.vector_index.write();
        let _ = idx.load_from_conn(&conn, model.as_str());
    }

    state.worker_wake.notify_one();
    build_models_overview(&state)
}

#[tauri::command]
pub async fn reindex_tagger_tags(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    force_all: bool,
) -> Result<usize, String> {
    let (active_tagger, active_sem, root) = {
        let ai = state.ai.lock();
        (
            ai.tagger_model(),
            ai.semantic_model(),
            ai.models_root().to_path_buf(),
        )
    };
    if !active_tagger.is_installed(&root) {
        return Err(format!(
            "{} is not downloaded yet. Please download it first.",
            active_tagger.display_name()
        ));
    }

    let other_models_installed =
        ModelId::PpOcrV6s.is_installed(&root) || active_sem.is_installed(&root);
    let mark_done_if_untagged = !other_models_installed;

    let model_id_str = active_tagger.as_str().to_string();
    let targets: Vec<(i64, String)> = {
        let conn = state.db.lock();
        let sql = if force_all {
            "SELECT id, file_path FROM images WHERE tag_status != 'processing' ORDER BY id ASC"
        } else {
            "SELECT id, file_path FROM images WHERE tagger_model_id != ?1 AND tag_status != 'processing' ORDER BY id ASC"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let mapped = if force_all {
            stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .map_err(|e| e.to_string())?
                .flatten()
                .collect()
        } else {
            stmt.query_map(params![model_id_str], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect()
        };
        mapped
    };

    let total = targets.len();
    let _ = app.emit(
        "models://tagger-reindex-progress",
        SemanticReindexProgress {
            model_id: model_id_str.clone(),
            processed: 0,
            total,
        },
    );
    if total == 0 {
        return Ok(0);
    }

    let st = Arc::clone(&state);
    let app_h = app.clone();
    let mid_for_worker = model_id_str.clone();

    let updated = tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let mut done = 0usize;
        for (idx, (image_id, fpath)) in targets.iter().enumerate() {
            if st.worker_paused.load(Ordering::SeqCst) {
                break;
            }
            let p = Path::new(fpath);
            if p.is_file() {
                if let Ok(img) = crate::indexer::media::decode_image_forgiving(p) {
                    let tag_res = {
                        let mut ai = st.ai.lock();
                        if ai.tagger_model() != active_tagger {
                            break;
                        }
                        ai.analyze_tagger_only(&img)
                    };
                    if let Ok(Some((run_model, out))) = tag_res {
                        let saved = {
                            let conn = st.db.lock();
                            persist_tagger_only(
                                &conn,
                                *image_id,
                                run_model,
                                &out,
                                mark_done_if_untagged,
                            )
                            .unwrap_or(false)
                        };
                        if saved {
                            done += 1;
                        }
                    }
                }
            }
            let _ = app_h.emit(
                "models://tagger-reindex-progress",
                SemanticReindexProgress {
                    model_id: mid_for_worker.clone(),
                    processed: idx + 1,
                    total,
                },
            );
        }
        {
            let conn = st.db.lock();
            let _ = prune_orphan_tags(&conn);
        }
        let _ = app_h.emit("tagging://image-updated", 0i64);
        Ok(done)
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(updated)
}

#[tauri::command]
pub async fn reindex_semantic_embeddings(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    force_all: bool,
) -> Result<usize, String> {
    let (active_model, root) = {
        let ai = state.ai.lock();
        (ai.semantic_model(), ai.models_root().to_path_buf())
    };
    if !active_model.is_installed(&root) {
        return Err(format!(
            "{} is not downloaded yet. Please download it first.",
            active_model.display_name()
        ));
    }

    let ocr_installed = ModelId::PpOcrV6s.is_installed(&root);
    let model_id_str = active_model.as_str().to_string();
    let targets: Vec<(i64, String, String, String)> = {
        let conn = state.db.lock();
        let sql = if force_all {
            "SELECT id, file_path, ocr_full_text, tag_status FROM images ORDER BY id ASC"
        } else {
            "SELECT i.id, i.file_path, i.ocr_full_text, i.tag_status
             FROM images i
             WHERE NOT EXISTS (
                 SELECT 1 FROM image_embeddings ie
                 WHERE ie.image_id = i.id AND ie.model_id = ?1
             )
             ORDER BY i.id ASC"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let mapped = if force_all {
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect()
        } else {
            stmt.query_map(params![model_id_str], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect()
        };
        mapped
    };

    let total = targets.len();
    let _ = app.emit(
        "models://reindex-progress",
        SemanticReindexProgress {
            model_id: model_id_str.clone(),
            processed: 0,
            total,
        },
    );
    if total == 0 {
        return Ok(0);
    }

    let st = Arc::clone(&state);
    let app_h = app.clone();
    let mid_for_worker = model_id_str.clone();

    let updated = tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let mut done = 0usize;
        for (idx, (image_id, fpath, ocr_full_text, tag_status)) in targets.iter().enumerate() {
            if st.worker_paused.load(Ordering::SeqCst) {
                break;
            }
            let known_ocr_chars = if !ocr_full_text.is_empty() {
                Some(count_ocr_alnum_chars(ocr_full_text))
            } else if ocr_installed && tag_status == "done" {
                Some(0)
            } else {
                None
            };

            let p = Path::new(fpath);
            if p.is_file() {
                if let Ok(img) = crate::indexer::media::decode_image_forgiving(p) {
                    let sem_res = {
                        let mut ai = st.ai.lock();
                        if ai.semantic_model() != active_model {
                            break;
                        }
                        let res = ai.analyze_semantic_only(&img, known_ocr_chars);
                        let (sem, loaded) = st.sync_semantic_cache_from_ai(&ai);
                        if loaded {
                            st.emit_semantic_status(&app_h, "ready", sem);
                        }
                        res
                    };
                    if let Ok(Some((run_model, emb, zs_tags))) = sem_res {
                        let run_mid = run_model.as_str();
                        let saved = {
                            let conn = st.db.lock();
                            persist_semantic_only(&conn, *image_id, run_mid, &emb, &zs_tags)
                                .unwrap_or(false)
                        };
                        if saved {
                            st.vector_index
                                .write()
                                .upsert_for_model(run_mid, *image_id, &emb);
                            done += 1;
                        }
                    }
                }
            }
            let _ = app_h.emit(
                "models://reindex-progress",
                SemanticReindexProgress {
                    model_id: mid_for_worker.clone(),
                    processed: idx + 1,
                    total,
                },
            );
        }
        {
            let conn = st.db.lock();
            let _ = prune_orphan_tags(&conn);
        }
        let _ = app_h.emit("tagging://image-updated", 0i64);
        Ok(done)
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(updated)
}

#[tauri::command]
pub fn unload_vram_models(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
) -> Result<ModelsOverviewDto, String> {
    let sem = {
        let mut ai = state.ai.lock();
        ai.unload_all();
        let (sem, _) = state.sync_semantic_cache_from_ai(&ai);
        sem
    };
    state.emit_semantic_status(&app, "idle", sem);
    build_models_overview(&state)
}
