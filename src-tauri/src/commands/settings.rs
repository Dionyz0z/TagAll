use crate::db::{load_tag_thresholds, reclassify_auto_tags, save_tag_thresholds, TagThresholds};
use crate::state::SharedState;
use std::sync::Arc;
use tauri::State;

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
