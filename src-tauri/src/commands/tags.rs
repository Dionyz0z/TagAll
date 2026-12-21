use crate::db::{
    ensure_tag, get_image_detail, list_top_tags, normalize_tag_name, sync_image_fts, ImageDetail,
    TagCount,
};
use crate::state::SharedState;
use rusqlite::params;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn add_manual_tag(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
    tag_name: String,
    category: Option<String>,
) -> Result<Option<ImageDetail>, String> {
    let clean = normalize_tag_name(&tag_name);
    if clean.is_empty() {
        return Err("Tag-Name darf nicht leer sein".to_string());
    }
    let cat = category.unwrap_or_else(|| "general".to_string());
    let conn = state.db.lock();
    let tag_id = ensure_tag(&conn, &clean, &cat).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
         VALUES (?1, ?2, 'confirmed', 'manual', 1.0)
         ON CONFLICT(image_id, tag_id) DO UPDATE SET
            status = 'confirmed',
            confidence = 1.0",
        params![image_id, tag_id],
    )
    .map_err(|e| e.to_string())?;

    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_image_tag(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
    tag_id: i64,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    let src: Option<String> = conn
        .query_row(
            "SELECT source FROM image_tags WHERE image_id = ?1 AND tag_id = ?2",
            params![image_id, tag_id],
            |r| r.get(0),
        )
        .ok();

    if src.as_deref() == Some("manual") {
        conn.execute(
            "DELETE FROM image_tags WHERE image_id = ?1 AND tag_id = ?2",
            params![image_id, tag_id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE image_tags SET status = 'dismissed' WHERE image_id = ?1 AND tag_id = ?2",
            params![image_id, tag_id],
        )
        .map_err(|e| e.to_string())?;
    }

    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn promote_suggestion_tag(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
    tag_id: i64,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    conn.execute(
        "UPDATE image_tags SET status = 'confirmed' WHERE image_id = ?1 AND tag_id = ?2",
        params![image_id, tag_id],
    )
    .map_err(|e| e.to_string())?;
    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dismiss_suggestion_tag(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
    tag_id: i64,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    conn.execute(
        "UPDATE image_tags SET status = 'dismissed' WHERE image_id = ?1 AND tag_id = ?2",
        params![image_id, tag_id],
    )
    .map_err(|e| e.to_string())?;
    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn promote_all_searchable_suggestions(
    state: State<'_, Arc<SharedState>>,
    image_id: i64,
) -> Result<Option<ImageDetail>, String> {
    let conn = state.db.lock();
    conn.execute(
        "UPDATE image_tags SET status = 'confirmed'
         WHERE image_id = ?1 AND status = 'searchable_suggestion'",
        params![image_id],
    )
    .map_err(|e| e.to_string())?;
    sync_image_fts(&conn, image_id).map_err(|e| e.to_string())?;
    get_image_detail(&conn, image_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn autocomplete_tags(
    state: State<'_, Arc<SharedState>>,
    prefix: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<TagCount>, String> {
    let conn = state.db.lock();
    list_top_tags(&conn, prefix.as_deref(), limit.unwrap_or(60)).map_err(|e| e.to_string())
}
