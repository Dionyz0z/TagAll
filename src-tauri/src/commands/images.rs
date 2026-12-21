use crate::db::{get_image_detail, get_queue_stats, sync_image_fts, ImageDetail, QueueStats};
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
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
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
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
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
             WHERE tag_status IN ('untagged', 'error') OR tagged_at IS NULL",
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
    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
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

    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_batch_ocr(
    state: State<'_, Arc<SharedState>>,
    image_ids: Vec<i64>,
) -> Result<usize, String> {
    let conn = state.db.lock();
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
        sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    }
    Ok(cleared)
}

#[tauri::command]
pub fn clear_auto_tags(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
) -> Result<Option<ImageDetail>, String> {
    {
        let conn = state.db.lock();
        conn.execute(
            "DELETE FROM image_tags WHERE image_id = ?1 AND status != 'confirmed'",
            params![image_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM ocr_blocks WHERE image_id = ?1", params![image_id])
            .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE images SET ocr_full_text = '' WHERE id = ?1",
            params![image_id],
        )
        .map_err(|e| e.to_string())?;
        sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    }
    let conn = state.db.lock();
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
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
