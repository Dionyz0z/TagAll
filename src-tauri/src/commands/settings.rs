use crate::db::{load_tag_thresholds, reclassify_auto_tags, save_tag_thresholds, TagThresholds};
use crate::state::SharedState;
use serde::Serialize;
use std::sync::{atomic::Ordering, Arc};
use std::time::Duration;
use tauri::{AppHandle, State};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRuntimeInfo {
    pub version: String,
    pub portable: bool,
}

#[tauri::command]
pub fn get_app_runtime_info(app: AppHandle) -> AppRuntimeInfo {
    AppRuntimeInfo {
        version: app.package_info().version.to_string(),
        portable: crate::detect_portable_data_dir().is_some(),
    }
}

#[tauri::command]
pub fn get_tag_thresholds(state: State<'_, Arc<SharedState>>) -> Result<TagThresholds, String> {
    let conn = state.db.lock();
    Ok(load_tag_thresholds(&conn))
}

#[tauri::command]
pub fn set_tag_thresholds(
    state: State<'_, Arc<SharedState>>,
    thresholds: TagThresholds,
) -> Result<TagThresholds, String> {
    let conn = state.db.lock();
    let saved = save_tag_thresholds(&conn, &thresholds).map_err(|e| e.to_string())?;
    reclassify_auto_tags(&conn, &saved).map_err(|e| e.to_string())?;
    Ok(saved)
}

#[tauri::command]
pub async fn clear_library_database(state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    // 1. Pause background worker & stop filesystem watcher
    state.worker_paused.store(true, Ordering::SeqCst);
    state.watcher.unwatch_all();

    // 2. Wait briefly if an inference job is currently mid-flight
    for _ in 0..200 {
        if !state.worker_busy.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // 3. Reset SQLite library tables, thumbnail cache, and in-memory vector index (leaving models/ untouched!)
    let state_clone = Arc::clone(&state);
    let res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        {
            let conn = state_clone.db.lock();
            conn.execute_batch(
                r#"
                BEGIN;
                DELETE FROM images_fts;
                DELETE FROM rename_history;
                DELETE FROM image_embeddings;
                DELETE FROM ocr_blocks;
                DELETE FROM image_tags;
                DELETE FROM tags;
                DELETE FROM images;
                DELETE FROM folders;
                DELETE FROM smart_views WHERE sort_order >= 10;
                COMMIT;
                VACUUM;
                "#,
            )
            .map_err(|e| format!("Failed to clear SQLite tables: {e}"))?;
        }

        state_clone.vector_index.write().clear();

        if state_clone.thumb_dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&state_clone.thumb_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;

    // 4. Resume worker loop readiness
    state.worker_paused.store(false, Ordering::SeqCst);
    res
}
