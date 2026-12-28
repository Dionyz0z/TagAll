use crate::renamer::{
    execute_batch_rename, preview_rename, undo_last_rename_for_image, undo_rename_batch,
    BatchRenameResult, RenameOptions, RenamePreviewItem,
};
use crate::state::SharedState;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn preview_batch_rename(
    state: State<'_, Arc<SharedState>>,
    image_ids: Vec<i64>,
    options: RenameOptions,
) -> Result<Vec<RenamePreviewItem>, String> {
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let conn = st.db.lock();
        preview_rename(&conn, &image_ids, &options).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn apply_batch_rename(
    state: State<'_, Arc<SharedState>>,
    image_ids: Vec<i64>,
    options: RenameOptions,
) -> Result<BatchRenameResult, String> {
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let conn = st.db.lock();
        execute_batch_rename(&conn, &image_ids, &options).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn undo_batch_rename(
    state: State<'_, Arc<SharedState>>,
    batch_id: String,
) -> Result<usize, String> {
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let conn = st.db.lock();
        undo_rename_batch(&conn, &batch_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn undo_single_image_rename(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
) -> Result<Option<String>, String> {
    let st = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let conn = st.db.lock();
        undo_last_rename_for_image(&conn, image_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
