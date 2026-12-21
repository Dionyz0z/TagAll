use crate::db::{list_smart_views, search_images, ImageSummary, SearchParams, SmartView};
use crate::state::SharedState;
use rusqlite::params;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn query_images(
    state: State<'_, Arc<SharedState>>,
    params: SearchParams,
) -> Result<Vec<ImageSummary>, String> {
    let mut semantic_hits: Option<Vec<(i64, f32)>> = None;

    if params.semantic && !params.query.trim().is_empty() {
        let query_text = params.query.clone();
        let state_clone = Arc::clone(&state);
        let encoded = tokio::task::spawn_blocking(move || {
            let mut ai = state_clone.ai.lock();
            ai.encode_search_query(&query_text)
        })
        .await
        .map_err(|e| e.to_string())?;

        if let Ok(Some(q_vec)) = encoded {
            let hits = state.vector_index.read().search(&q_vec, 400, 0.06);
            semantic_hits = Some(hits);
        }
    }

    let conn = state.db.lock();
    search_images(&conn, &params, semantic_hits.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_smart_views(state: State<'_, Arc<SharedState>>) -> Result<Vec<SmartView>, String> {
    let conn = state.db.lock();
    list_smart_views(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_smart_view(
    state: State<'_, Arc<SharedState>>,
    name: String,
    icon: Option<String>,
    query_json: String,
) -> Result<Vec<SmartView>, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Name für Smart View darf nicht leer sein".to_string());
    }
    let ic = icon.unwrap_or_else(|| "bookmark".to_string());
    let conn = state.db.lock();
    conn.execute(
        "INSERT INTO smart_views (name, icon, query_json, sort_order)
         VALUES (?1, ?2, ?3, 10)
         ON CONFLICT(name) DO UPDATE SET
            icon = excluded.icon,
            query_json = excluded.query_json",
        params![trimmed, ic, query_json],
    )
    .map_err(|e| e.to_string())?;
    list_smart_views(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_smart_view(
    state: State<'_, Arc<SharedState>>,
    view_id: i64,
) -> Result<Vec<SmartView>, String> {
    let conn = state.db.lock();
    conn.execute("DELETE FROM smart_views WHERE id = ?1", params![view_id])
        .map_err(|e| e.to_string())?;
    list_smart_views(&conn).map_err(|e| e.to_string())
}
