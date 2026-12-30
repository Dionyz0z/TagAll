use crate::db::{
    get_queue_stats, prune_orphan_tags, resolve_thumbnail_path, sync_image_fts, ImageDetail,
    QueueStats,
};
use crate::indexer::media::regenerate_media_extras;
use crate::state::SharedState;
use rusqlite::params;
use std::path::Path;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn get_image_details(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    state.get_image_detail_resolved(&conn, image_id)
}

#[tauri::command]
pub fn update_image_metadata(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
    notes: String,
    creator: String,
    source_name: String,
    source_url: String,
    rating: String,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    conn.execute(
        "UPDATE images
         SET notes = ?1, creator = ?2, source_name = ?3, source_url = ?4, rating = ?5
         WHERE id = ?6",
        params![notes, creator, source_name, source_url, rating, image_id],
    )
    .map_err(|e| e.to_string())?;
    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    state.get_image_detail_resolved(&conn, image_id)
}

#[tauri::command]
pub fn requeue_images_for_tagging(
    state: State<'_, Arc<SharedState>>,
    image_ids: Vec<i64>,
) -> Result<usize, String> {
    let mut count = 0usize;
    {
        let conn = state.db.lock();
        for id in image_ids {
            // Reset previously dismissed AI suggestions when the user explicitly requests a Re-tag on an image
            let _ = conn.execute(
                "DELETE FROM image_tags WHERE image_id = ?1 AND status = 'dismissed'",
                params![id],
            );
            count += conn
                .execute(
                    "UPDATE images SET tag_status = 'pending', tag_error = '' WHERE id = ?1",
                    params![id],
                )
                .map_err(|e| e.to_string())?;
        }
    }
    if count > 0 {
        state.worker_wake.notify_one();
    }
    Ok(count)
}

#[tauri::command]
pub fn queue_all_untagged(state: State<'_, Arc<SharedState>>) -> Result<usize, String> {
    let count = {
        let conn = state.db.lock();
        conn.execute(
            "UPDATE images SET tag_status = 'pending', tag_error = ''
             WHERE tag_status != 'processing'
               AND (tag_status IN ('untagged', 'error') OR tagged_at IS NULL)",
            [],
        )
        .map_err(|e| e.to_string())?
    };
    if count > 0 {
        state.worker_wake.notify_one();
    }
    Ok(count)
}

#[tauri::command]
pub fn cancel_tagging_queue(state: State<'_, Arc<SharedState>>) -> Result<usize, String> {
    let conn = state.db.lock();
    let cancelled = conn
        .execute(
            "UPDATE images
             SET tag_status = CASE WHEN tagged_at IS NULL THEN 'untagged' ELSE 'done' END
             WHERE tag_status = 'pending'",
            [],
        )
        .map_err(|e| e.to_string())?;
    Ok(cancelled)
}

#[tauri::command]
pub fn clear_image_ocr(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    conn.execute("DELETE FROM ocr_blocks WHERE image_id = ?1", params![image_id])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE images SET ocr_full_text = '' WHERE id = ?1",
        params![image_id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM image_tags WHERE image_id = ?1 AND source = 'ocr' AND status != 'confirmed'",
        params![image_id],
    )
    .map_err(|e| e.to_string())?;
    let _ = crate::ai::concepts::prune_text_gated_siglip_tags_for_image(&conn, image_id, 0);
    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    state.get_image_detail_resolved(&conn, image_id)
}

#[tauri::command]
pub fn delete_ocr_block(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
    block_id: i64,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    conn.execute(
        "DELETE FROM ocr_blocks WHERE id = ?1 AND image_id = ?2",
        params![block_id, image_id],
    )
    .map_err(|e| e.to_string())?;

    let remaining: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT text FROM ocr_blocks WHERE image_id = ?1 ORDER BY id ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![image_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };

    let joined = remaining.join("\n");
    conn.execute(
        "UPDATE images SET ocr_full_text = ?1 WHERE id = ?2",
        params![joined, image_id],
    )
    .map_err(|e| e.to_string())?;

    if joined.is_empty() {
        conn.execute(
            "DELETE FROM image_tags WHERE image_id = ?1 AND source = 'ocr' AND status != 'confirmed'",
            params![image_id],
        )
        .map_err(|e| e.to_string())?;
    }
    let rem_alnum = crate::ai::concepts::count_ocr_alnum_chars(&joined);
    let _ = crate::ai::concepts::prune_text_gated_siglip_tags_for_image(&conn, image_id, rem_alnum);

    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    state.get_image_detail_resolved(&conn, image_id)
}

#[tauri::command]
pub fn clear_batch_ocr(
    state: State<'_, Arc<SharedState>>,
    image_ids: Vec<i64>,
) -> Result<usize, String> {
    let conn = state.db.lock();
    conn.execute_batch("SAVEPOINT sp_clear_batch_ocr")
        .map_err(|e| e.to_string())?;
    let res = (|| -> Result<usize, String> {
        let mut cleared = 0usize;
        for image_id in image_ids {
            conn.execute("DELETE FROM ocr_blocks WHERE image_id = ?1", params![image_id])
                .map_err(|e| e.to_string())?;
            cleared += conn
                .execute(
                    "UPDATE images SET ocr_full_text = '' WHERE id = ?1",
                    params![image_id],
                )
                .map_err(|e| e.to_string())?;
            conn.execute(
                "DELETE FROM image_tags WHERE image_id = ?1 AND source = 'ocr' AND status != 'confirmed'",
                params![image_id],
            )
            .map_err(|e| e.to_string())?;
            let _ = crate::ai::concepts::prune_text_gated_siglip_tags_for_image(&conn, image_id, 0);
            sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
        }
        let _ = prune_orphan_tags(&conn);
        Ok(cleared)
    })();
    match res {
        Ok(n) => {
            conn.execute_batch("RELEASE SAVEPOINT sp_clear_batch_ocr")
                .map_err(|e| e.to_string())?;
            Ok(n)
        }
        Err(e) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO SAVEPOINT sp_clear_batch_ocr; RELEASE SAVEPOINT sp_clear_batch_ocr;",
            );
            Err(e)
        }
    }
}

#[tauri::command]
pub fn clear_auto_tags(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
) -> Result<Option<ImageDetail>, String> {
    {
        let conn = state.db.lock();
        conn.execute_batch("SAVEPOINT sp_clear_auto_tags")
            .map_err(|e| e.to_string())?;
        let res = (|| -> Result<(), String> {
            conn.execute(
                "DELETE FROM image_tags WHERE image_id = ?1 AND status != 'confirmed'",
                params![image_id],
            )
            .map_err(|e| e.to_string())?;
            conn.execute("DELETE FROM ocr_blocks WHERE image_id = ?1", params![image_id])
                .map_err(|e| e.to_string())?;
            conn.execute(
                "DELETE FROM image_embeddings WHERE image_id = ?1",
                params![image_id],
            )
            .map_err(|e| e.to_string())?;
            conn.execute(
                "UPDATE images
                 SET ocr_full_text = '',
                     tagger_model_id = '',
                     tag_status = 'untagged',
                     tag_error = '',
                     tagged_at = NULL
                 WHERE id = ?1",
                params![image_id],
            )
            .map_err(|e| e.to_string())?;
            let _ = prune_orphan_tags(&conn);
            sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
            Ok(())
        })();
        match res {
            Ok(()) => {
                conn.execute_batch("RELEASE SAVEPOINT sp_clear_auto_tags")
                    .map_err(|e| e.to_string())?;
            }
            Err(e) => {
                let _ = conn.execute_batch(
                    "ROLLBACK TO SAVEPOINT sp_clear_auto_tags; RELEASE SAVEPOINT sp_clear_auto_tags;",
                );
                return Err(e);
            }
        }
    }
    state.vector_index.write().remove(image_id);
    let conn = state.db.lock();
    state.get_image_detail_resolved(&conn, image_id)
}

#[tauri::command]
pub fn get_tagging_queue_stats(state: State<'_, Arc<SharedState>>) -> Result<QueueStats, String> {
    let conn = state.db.lock();
    get_queue_stats(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn recompute_media_extras(
    state: State<'_, Arc<SharedState>>,
    image_ids: Option<Vec<i64>>,
) -> Result<usize, String> {
    let state_clone = Arc::clone(&state);
    tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let targets: Vec<(i64, String)> = {
            let conn = state_clone.db.lock();
            match image_ids {
                Some(ids) if !ids.is_empty() => {
                    let mut list = Vec::with_capacity(ids.len());
                    for id in ids {
                        if let Ok(path) = conn.query_row(
                            "SELECT file_path FROM images WHERE id = ?1",
                            params![id],
                            |r| r.get::<_, String>(0),
                        ) {
                            list.push((id, path));
                        }
                    }
                    list
                }
                Some(_) => Vec::new(),
                None => {
                    let mut stmt = conn
                        .prepare("SELECT id, file_path FROM images")
                        .map_err(|e| e.to_string())?;
                    let rows = stmt
                        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                        .map_err(|e| e.to_string())?;
                    rows.flatten().collect()
                }
            }
        };

        let mut updated = 0usize;
        for (img_id, fpath) in targets {
            let p = Path::new(&fpath);
            if !p.is_file() {
                continue;
            }
            if let Ok((colors, thumb_path)) = regenerate_media_extras(p, &state_clone.thumb_dir) {
                let cjson = serde_json::to_string(&colors).map_err(|e| e.to_string())?;
                let thumb_str = thumb_path.to_string_lossy().to_string();
                let conn = state_clone.db.lock();
                conn.execute(
                    "UPDATE images SET dominant_colors = ?1, thumbnail_path = ?2 WHERE id = ?3",
                    params![cjson, thumb_str, img_id],
                )
                .map_err(|e| e.to_string())?;
                updated += 1;
            }
        }
        Ok(updated)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn reveal_in_explorer(
    state: State<'_, Arc<SharedState>>,
    path: String,
) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("File path is empty".to_string());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid characters in file path".to_string());
    }

    // Normalize slashes and strip extended-length UNC prefix (\\?\) which explorer.exe /select ignores
    let normalized = trimmed
        .replace('/', "\\")
        .trim_start_matches(r"\\?\")
        .to_string();
    let p = Path::new(&normalized);

    // Block arbitrary remote SMB/UNC paths (`\\server\share`) unless inside a user-configured watched folder
    if normalized.starts_with(r"\\") {
        let allowed_unc = {
            let conn = state.db.lock();
            crate::indexer::find_matching_folder_for_path(&conn, p)
                .ok()
                .flatten()
                .is_some()
        };
        if !allowed_unc {
            return Err("Refusing to open untrusted remote UNC path".to_string());
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        if p.exists() {
            if p.is_file() {
                std::process::Command::new("explorer.exe")
                    .raw_arg(format!("/select,\"{normalized}\""))
                    .spawn()
                    .map_err(|e| format!("Failed to launch Explorer: {e}"))?;
            } else {
                std::process::Command::new("explorer.exe")
                    .raw_arg(format!("\"{normalized}\""))
                    .spawn()
                    .map_err(|e| format!("Failed to launch Explorer: {e}"))?;
            }
            return Ok(());
        }
        if let Some(parent) = p.parent() {
            if parent.exists() {
                let parent_str = parent.to_string_lossy().replace('/', "\\");
                std::process::Command::new("explorer.exe")
                    .raw_arg(format!("\"{parent_str}\""))
                    .spawn()
                    .map_err(|e| format!("Failed to launch Explorer: {e}"))?;
                return Ok(());
            }
        }
        Err(format!("Path does not exist on disk: {normalized}"))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = p;
        Err("Show in Explorer is only supported on Windows".to_string())
    }
}

#[tauri::command]
pub async fn copy_image_to_clipboard(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
) -> Result<(), String> {
    let file_path: String = {
        let conn = state.db.lock();
        conn.query_row(
            "SELECT file_path FROM images WHERE id = ?1",
            params![image_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Image not found: {e}"))?
    };

    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let img = crate::indexer::media::decode_image_forgiving(Path::new(&file_path))
            .map_err(|e| format!("Failed to decode image for clipboard: {e}"))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        let mut cb =
            arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
        cb.set_image(arboard::ImageData {
            width: w as usize,
            height: h as usize,
            bytes: std::borrow::Cow::Borrowed(img.as_raw()),
        })
        .map_err(|e| format!("Failed to copy image to clipboard: {e}"))?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn trash_images(
    state: State<'_, Arc<SharedState>>,
    image_ids: Vec<i64>,
) -> Result<usize, String> {
    if image_ids.is_empty() {
        return Ok(0);
    }

    let state_clone = Arc::clone(&state);
    tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let mut targets: Vec<(i64, String, String)> = Vec::with_capacity(image_ids.len());
        {
            let conn = state_clone.db.lock();
            for &id in &image_ids {
                if let Ok(row) = conn.query_row(
                    "SELECT id, file_path, thumbnail_path FROM images WHERE id = ?1",
                    params![id],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
                ) {
                    targets.push(row);
                }
            }
        }

        let mut trashed: Vec<(i64, String)> = Vec::with_capacity(targets.len());
        let mut first_error: Option<String> = None;

        for (id, file_path, thumb_path) in targets {
            let p = Path::new(&file_path);
            if p.exists() {
                if let Err(e) = trash::delete(p) {
                    if first_error.is_none() {
                        first_error = Some(format!(
                            "Failed to move '{}' to Recycle Bin: {e}",
                            p.display()
                        ));
                    }
                    continue;
                }
            }
            trashed.push((id, thumb_path));
        }

        if !trashed.is_empty() {
            let unreferenced_thumbs: Vec<String> = {
                let conn = state_clone.db.lock();
                let _ = conn.execute_batch("SAVEPOINT sp_trash_images");
                for &(id, _) in &trashed {
                    let _ = conn.execute("DELETE FROM images_fts WHERE rowid = ?1", params![id]);
                    let _ = conn.execute("DELETE FROM image_tags WHERE image_id = ?1", params![id]);
                    let _ = conn.execute("DELETE FROM images WHERE id = ?1", params![id]);
                }
                let _ = prune_orphan_tags(&conn);
                let _ = conn.execute_batch("RELEASE SAVEPOINT sp_trash_images");

                // Collect all resolved thumbnail paths still used by surviving duplicate images
                let surviving_thumbs: std::collections::HashSet<String> = conn
                    .prepare("SELECT DISTINCT thumbnail_path FROM images WHERE thumbnail_path != ''")
                    .ok()
                    .and_then(|mut s| {
                        s.query_map([], |r| r.get::<_, String>(0))
                            .ok()
                            .map(|rows| {
                                rows.flatten()
                                    .map(|tp| {
                                        let res = resolve_thumbnail_path(&tp, &state_clone.thumb_dir);
                                        if cfg!(windows) {
                                            res.replace('/', "\\").to_lowercase()
                                        } else {
                                            res
                                        }
                                    })
                                    .collect()
                            })
                    })
                    .unwrap_or_default();

                trashed
                    .iter()
                    .filter_map(|(_, tp)| {
                        if tp.trim().is_empty() {
                            return None;
                        }
                        let resolved = resolve_thumbnail_path(tp, &state_clone.thumb_dir);
                        let key = if cfg!(windows) {
                            resolved.replace('/', "\\").to_lowercase()
                        } else {
                            resolved.clone()
                        };
                        if surviving_thumbs.contains(&key) {
                            None
                        } else {
                            Some(resolved)
                        }
                    })
                    .collect()
            };

            for resolved_tp in unreferenced_thumbs {
                let _ = std::fs::remove_file(&resolved_tp);
            }

            let mut v = state_clone.vector_index.write();
            for &(id, _) in &trashed {
                v.remove(id);
            }
        }

        if let Some(err) = first_error {
            if trashed.is_empty() {
                return Err(err);
            }
        }

        Ok(trashed.len())
    })
    .await
    .map_err(|e| e.to_string())?
}
