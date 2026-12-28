use crate::ai::concepts::{builtin_concepts_count, parse_custom_concepts};
use crate::db::{
    apply_tag_rules_to_db, load_tag_rules, load_tag_thresholds, reclassify_auto_tags,
    save_tag_rules, save_tag_thresholds, set_setting, TagRules, TagRulesApplyStats, TagThresholds,
};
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagRulesSaveResponse {
    pub rules: TagRules,
    pub stats: TagRulesApplyStats,
}

#[tauri::command]
pub fn get_tag_rules(state: State<'_, Arc<SharedState>>) -> Result<TagRules, String> {
    let conn = state.db.lock();
    Ok(load_tag_rules(&conn))
}

#[tauri::command]
pub fn set_tag_rules(
    state: State<'_, Arc<SharedState>>,
    rules: TagRules,
) -> Result<TagRulesSaveResponse, String> {
    let mut conn = state.db.lock();
    let saved = save_tag_rules(&conn, &rules).map_err(|e| e.to_string())?;
    let stats = apply_tag_rules_to_db(&mut conn, &saved).map_err(|e| e.to_string())?;
    Ok(TagRulesSaveResponse {
        rules: saved,
        stats,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomConceptsDto {
    pub text: String,
    pub file_path: String,
    pub builtin_count: usize,
    pub custom_count: usize,
}

#[tauri::command]
pub fn get_custom_concepts(state: State<'_, Arc<SharedState>>) -> Result<CustomConceptsDto, String> {
    let text = if state.custom_tags_path.is_file() {
        match std::fs::read_to_string(&state.custom_tags_path) {
            Ok(disk_txt) => {
                let needs_sync = state.ai.lock().custom_concepts_text() != disk_txt;
                if needs_sync {
                    {
                        let conn = state.db.lock();
                        let _ = set_setting(&conn, "custom_concepts_text", &disk_txt);
                    }
                    let _ = state.ai.lock().set_custom_concepts(disk_txt.clone());
                }
                disk_txt
            }
            Err(_) => state.ai.lock().custom_concepts_text().to_string(),
        }
    } else {
        state.ai.lock().custom_concepts_text().to_string()
    };
    let custom_count = parse_custom_concepts(&text).len();
    Ok(CustomConceptsDto {
        text,
        file_path: state.custom_tags_path.to_string_lossy().to_string(),
        builtin_count: builtin_concepts_count(),
        custom_count,
    })
}

#[tauri::command]
pub fn set_custom_concepts(
    state: State<'_, Arc<SharedState>>,
    text: String,
) -> Result<CustomConceptsDto, String> {
    std::fs::write(&state.custom_tags_path, &text).map_err(|e| e.to_string())?;
    {
        let conn = state.db.lock();
        set_setting(&conn, "custom_concepts_text", &text).map_err(|e| e.to_string())?;
    }
    {
        let mut ai = state.ai.lock();
        ai.set_custom_concepts(text.clone())
            .map_err(|e| e.to_string())?;
    }
    let custom_count = parse_custom_concepts(&text).len();
    Ok(CustomConceptsDto {
        text,
        file_path: state.custom_tags_path.to_string_lossy().to_string(),
        builtin_count: builtin_concepts_count(),
        custom_count,
    })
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
