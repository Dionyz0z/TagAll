use crate::db::{
    count_missing_embeddings, list_smart_views, matching_filter_image_ids, resolve_thumbnail_path,
    search_images, vector_index::encode_f32_blob, SearchParams, SearchResponse, SmartView,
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
                let allowed_ids = {
                    let conn = state.db.lock();
                    matching_filter_image_ids(&conn, &params).ok()
                };
                let all_hits = state.vector_index.read().search(&q_vec, usize::MAX, f32::MIN);
                let raw_hits: Vec<(i64, f32)> = match allowed_ids {
                    Some(ref allowed) => all_hits
                        .into_iter()
                        .filter(|(id, _)| allowed.contains(id))
                        .take(300)
                        .collect(),
                    None => all_hits.into_iter().take(300).collect(),
                };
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
                let sem_name = state.active_semantic_model().display_name();
                semantic_error = Some(format!(
                    "{sem_name} is not downloaded yet. Configure or download it in Settings → AI Models."
                ));
            }
            Err(err) => {
                semantic_error = Some(format!("Semantic search failed: {err}"));
            }
        }
    }

    let conn = state.db.lock();
    let mut images =
        search_images(&conn, &params, semantic_hits.as_deref()).map_err(|e| e.to_string())?;
    for img in &mut images {
        img.thumbnail_path = resolve_thumbnail_path(&img.thumbnail_path, &state.thumb_dir);
    }
    let active_mid = state.active_semantic_model().as_str().to_string();
    let missing_embeddings = if params.semantic {
        count_missing_embeddings(&conn, &params, &active_mid).unwrap_or(0)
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

#[tauri::command]
pub async fn find_similar_images(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
    folder_id: Option<i64>,
    hide_nsfw: bool,
) -> Result<SearchResponse, String> {
    // 1. Check in-memory VectorIndex first
    let mut anchor_vec = state.vector_index.read().get_vector(image_id);

    // 2. If missing, try computing it on the fly with SigLIP 2
    if anchor_vec.is_none() {
        let file_path_opt: Option<String> = {
            let conn = state.db.lock();
            conn.query_row(
                "SELECT file_path FROM images WHERE id = ?1",
                params![image_id],
                |r| r.get(0),
            )
            .ok()
        };

        if let Some(fpath) = file_path_opt {
            let state_clone = Arc::clone(&state);
            let computed = tokio::task::spawn_blocking(
                move || -> Result<Option<(String, Vec<f32>)>, String> {
                    let img =
                        crate::indexer::media::decode_image_forgiving(std::path::Path::new(&fpath))
                            .map_err(|e| format!("Failed to decode image: {e}"))?;
                    let mut ai = state_clone.ai.lock();
                    let active_mid = ai.semantic_model().as_str().to_string();
                    let Some(siglip) = ai.ensure_siglip2().map_err(|e| e.to_string())? else {
                        return Ok(None);
                    };
                    let emb = siglip.encode_image(&img).map_err(|e| e.to_string())?;
                    Ok(Some((active_mid, emb)))
                },
            )
            .await
            .map_err(|e| e.to_string())??;

            if let Some((run_mid, emb)) = computed {
                let blob = encode_f32_blob(&emb);
                let saved = {
                    let conn = state.db.lock();
                    conn.execute(
                        "INSERT INTO image_embeddings (image_id, model_id, dim, vector)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(image_id, model_id) DO UPDATE SET dim = excluded.dim, vector = excluded.vector",
                        params![image_id, run_mid, emb.len() as i64, blob],
                    )
                    .is_ok()
                };
                if saved {
                    state
                        .vector_index
                        .write()
                        .upsert_for_model(&run_mid, image_id, &emb);
                    anchor_vec = Some(emb);
                }
            }
        }
    }

    let Some(q_vec) = anchor_vec else {
        let sem_name = state.active_semantic_model().display_name();
        return Ok(SearchResponse {
            images: Vec::new(),
            semantic_active: false,
            semantic_error: Some(format!(
                "{sem_name} is required for Find Similar. Configure or download it in Settings → AI Models."
            )),
            missing_embeddings: 0,
        });
    };

    let search_params = SearchParams {
        query: String::new(),
        semantic: true,
        folder_id,
        hide_nsfw,
        limit: Some(250),
        ..SearchParams::default()
    };

    let allowed_ids = {
        let conn = state.db.lock();
        matching_filter_image_ids(&conn, &search_params).ok()
    };
    let all_hits = state.vector_index.read().search(&q_vec, usize::MAX, f32::MIN);
    let raw_hits: Vec<(i64, f32)> = match allowed_ids {
        Some(ref allowed) => all_hits
            .into_iter()
            .filter(|(id, _)| *id == image_id || allowed.contains(id))
            .take(250)
            .collect(),
        None => all_hits.into_iter().take(250).collect(),
    };
    let second_best = raw_hits
        .iter()
        .find(|&&(id, _)| id != image_id)
        .map(|&(_, s)| s)
        .or_else(|| raw_hits.first().map(|&(_, s)| s))
        .unwrap_or(0.0);
    let cutoff = second_best - 0.14;
    let filtered_hits: Vec<(i64, f32)> = raw_hits
        .into_iter()
        .filter(|&(id, s)| id == image_id || s >= cutoff)
        .collect();

    let conn = state.db.lock();
    let mut images =
        search_images(&conn, &search_params, Some(&filtered_hits)).map_err(|e| e.to_string())?;
    for img in &mut images {
        img.thumbnail_path = resolve_thumbnail_path(&img.thumbnail_path, &state.thumb_dir);
    }
    let active_mid = state.active_semantic_model().as_str().to_string();
    let missing_embeddings =
        count_missing_embeddings(&conn, &search_params, &active_mid).unwrap_or(0);

    Ok(SearchResponse {
        images,
        semantic_active: true,
        semantic_error: None,
        missing_embeddings,
    })
}
