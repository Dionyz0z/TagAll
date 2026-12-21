use crate::db::{
    count_missing_embeddings, list_smart_views, search_images, SearchParams, SearchResponse,
    SmartView,
};
use crate::state::SharedState;
use rusqlite::params;
use std::sync::Arc;
use tauri::State;

fn build_semantic_query_text(raw: &str) -> String {
    raw.split_whitespace()
        .filter(|tok| !tok.starts_with('-') && !tok.starts_with("ocr:"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[tauri::command]
pub async fn query_images(
    state: State<'_, Arc<SharedState>>,
    params: SearchParams,
) -> Result<SearchResponse, String> {
    let mut semantic_hits: Option<Vec<(i64, f32)>> = None;
    let mut semantic_active = false;
    let mut semantic_error: Option<String> = None;

    let clean_sem_query = build_semantic_query_text(&params.query);
    if params.semantic && !clean_sem_query.is_empty() {
        let state_clone = Arc::clone(&state);
        let q_for_thread = clean_sem_query.clone();
        let encoded = tokio::task::spawn_blocking(move || {
            let mut ai = state_clone.ai.lock();
            ai.encode_search_query(&q_for_thread)
        })
        .await
        .map_err(|e| e.to_string())?;

        match encoded {
            Ok(Some(q_vec)) => {
                let raw_hits = state.vector_index.read().search(&q_vec, 300, f32::MIN);
                if let Some(&(_, best_score)) = raw_hits.first() {
                    let cutoff = best_score - 0.12;
                    let filtered: Vec<(i64, f32)> = raw_hits
                        .into_iter()
                        .filter(|&(_, s)| s >= cutoff)
                        .collect();
                    semantic_hits = Some(filtered);
                } else {
                    semantic_hits = Some(Vec::new());
                }
                semantic_active = true;
            }
            Ok(None) => {
                semantic_error = Some(
                    "SigLIP 2 Base model is not installed. Configure it in Settings → AI Models."
                        .to_string(),
                );
            }
            Err(err) => {
                semantic_error = Some(format!("Semantic search failed: {err}"));
            }
        }
    }

    let conn = state.db.lock();
    let images =
        search_images(&conn, &params, semantic_hits.as_deref()).map_err(|e| e.to_string())?;
    let missing_embeddings = if params.semantic {
        count_missing_embeddings(&conn, &params).unwrap_or(0)
    } else {
        0
    };

    Ok(SearchResponse {
        images,
        semantic_active,
        semantic_error,
        missing_embeddings,
    })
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
        return Err("Smart View name cannot be empty".to_string());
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
