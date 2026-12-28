use crate::db::{list_folders, prune_orphan_tags, resolve_thumbnail_path, FolderRecord};
use crate::indexer::{normalize_folder_path_str, scan_folder_with_progress, ScanSummary};
use crate::renamer::{execute_batch_rename, RenameOptions};
use crate::state::SharedState;
use rusqlite::params;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddFolderResponse {
    pub folder: FolderRecord,
    pub scan: ScanSummary,
}

#[tauri::command]
pub fn list_watched_folders(state: State<'_, Arc<SharedState>>) -> Result<Vec<FolderRecord>, String> {
    let conn = state.db.lock();
    list_folders(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_watched_folder(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    path: String,
    auto_tag: Option<bool>,
    auto_rename: Option<bool>,
    rename_template: Option<String>,
) -> Result<AddFolderResponse, String> {
    let clean_path = normalize_folder_path_str(&path);
    let folder_path = PathBuf::from(&clean_path);
    if !folder_path.is_dir() {
        return Err(format!("Folder does not exist: {clean_path}"));
    }

    let auto_tag = auto_tag.unwrap_or(false);
    let auto_rename = auto_rename.unwrap_or(false);
    let tpl = rename_template.unwrap_or_else(|| "{id}_{tags}".to_string());

    let folder_id: i64 = {
        let conn = state.db.lock();
        let existing_ci: Option<i64> = if cfg!(windows) {
            conn.query_row(
                "SELECT id FROM folders WHERE LOWER(REPLACE(path, '/', '\\')) = LOWER(?1) LIMIT 1",
                params![clean_path],
                |r| r.get(0),
            )
            .ok()
        } else {
            None
        };

        if let Some(fid) = existing_ci {
            conn.execute(
                "UPDATE folders
                 SET path = ?1, auto_tag = ?2, auto_rename = ?3, rename_template = ?4, enabled = 1
                 WHERE id = ?5",
                params![clean_path, auto_tag as i64, auto_rename as i64, tpl, fid],
            )
            .map_err(|e| e.to_string())?;
            fid
        } else {
            conn.execute(
                "INSERT INTO folders (path, auto_tag, auto_rename, rename_template, enabled)
                 VALUES (?1, ?2, ?3, ?4, 1)
                 ON CONFLICT(path) DO UPDATE SET
                    auto_tag = excluded.auto_tag,
                    auto_rename = excluded.auto_rename,
                    rename_template = excluded.rename_template,
                    enabled = 1",
                params![clean_path, auto_tag as i64, auto_rename as i64, tpl],
            )
            .map_err(|e| e.to_string())?;

            conn.query_row(
                "SELECT id FROM folders WHERE path = ?1",
                params![clean_path],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?
        }
    };

    let _ = state.watcher.watch_folder(&folder_path);

    let state_clone = Arc::clone(&state);
    let scan_path = folder_path.clone();
    let app_clone = app.clone();
    let scan = tokio::task::spawn_blocking(move || {
        scan_folder_with_progress(
            &state_clone.db,
            &state_clone.vector_index,
            folder_id,
            &scan_path,
            auto_tag,
            &state_clone.thumb_dir,
            |ev| {
                let _ = app_clone.emit("library://scan-progress", &ev);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    if !scan.new_image_ids.is_empty() {
        if auto_tag {
            state.worker_wake.notify_one();
        } else if auto_rename {
            let state_for_rename = Arc::clone(&state);
            let ids_to_rename = scan.new_image_ids.clone();
            let tpl_for_rename = tpl.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let opts = RenameOptions {
                    template: tpl_for_rename,
                    ..RenameOptions::default()
                };
                let conn = state_for_rename.db.lock();
                let _ = execute_batch_rename(&conn, &ids_to_rename, &opts);
            })
            .await;
        }
    }

    let folder = {
        let conn = state.db.lock();
        list_folders(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|f| f.id == folder_id)
            .ok_or_else(|| "Folder not found after creation".to_string())?
    };

    Ok(AddFolderResponse { folder, scan })
}

#[tauri::command]
pub fn update_folder_settings(
    state: State<'_, Arc<SharedState>>,
    folder_id: i64,
    auto_tag: bool,
    auto_rename: bool,
    rename_template: String,
) -> Result<Vec<FolderRecord>, String> {
    let conn = state.db.lock();
    conn.execute(
        "UPDATE folders SET auto_tag = ?1, auto_rename = ?2, rename_template = ?3 WHERE id = ?4",
        params![auto_tag as i64, auto_rename as i64, rename_template, folder_id],
    )
    .map_err(|e| e.to_string())?;
    list_folders(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_watched_folder(
    state: State<'_, Arc<SharedState>>,
    folder_id: i64,
) -> Result<Vec<FolderRecord>, String> {
    let (folder_path, removed_ids, candidate_thumbs): (Option<String>, Vec<i64>, Vec<String>) = {
        let conn = state.db.lock();
        let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
        let fpath: Option<String> = conn
            .query_row(
                "SELECT path FROM folders WHERE id = ?1",
                params![folder_id],
                |r| r.get(0),
            )
            .ok();

        let mut stmt = conn
            .prepare("SELECT id, thumbnail_path FROM images WHERE folder_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows: Vec<(i64, String)> = stmt
            .query_map(params![folder_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        let mut ids = Vec::with_capacity(rows.len());
        let mut thumbs = Vec::with_capacity(rows.len());
        for (id, tp) in rows {
            ids.push(id);
            if !tp.is_empty() {
                thumbs.push(tp);
            }
        }

        conn.execute_batch("SAVEPOINT sp_remove_watched_folder")
            .map_err(|e| e.to_string())?;
        let del_res = (|| -> Result<(), String> {
            for &id in &ids {
                let _ = conn.execute("DELETE FROM images_fts WHERE rowid = ?1", params![id]);
                let _ = conn.execute("DELETE FROM image_tags WHERE image_id = ?1", params![id]);
            }
            conn.execute("DELETE FROM images WHERE folder_id = ?1", params![folder_id])
                .map_err(|e| e.to_string())?;
            conn.execute("DELETE FROM folders WHERE id = ?1", params![folder_id])
                .map_err(|e| e.to_string())?;
            let _ = prune_orphan_tags(&conn);
            Ok(())
        })();
        match del_res {
            Ok(()) => {
                conn.execute_batch("RELEASE SAVEPOINT sp_remove_watched_folder")
                    .map_err(|e| e.to_string())?;
            }
            Err(e) => {
                let _ = conn.execute_batch(
                    "ROLLBACK TO SAVEPOINT sp_remove_watched_folder; RELEASE SAVEPOINT sp_remove_watched_folder;",
                );
                return Err(e);
            }
        }

        // Only delete thumbnail files not referenced by any remaining folder's duplicate image (resolved & case-insensitive)
        let surviving_thumbs: std::collections::HashSet<String> = conn
            .prepare("SELECT DISTINCT thumbnail_path FROM images WHERE thumbnail_path != ''")
            .ok()
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, String>(0))
                    .ok()
                    .map(|rows| {
                        rows.flatten()
                            .map(|tp| {
                                let res = resolve_thumbnail_path(&tp, &state.thumb_dir);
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

        let mut unreferenced_thumbs = Vec::new();
        for tp in thumbs {
            let resolved = resolve_thumbnail_path(&tp, &state.thumb_dir);
            let key = if cfg!(windows) {
                resolved.replace('/', "\\").to_lowercase()
            } else {
                resolved.clone()
            };
            if !surviving_thumbs.contains(&key) {
                unreferenced_thumbs.push(resolved);
            }
        }

        (fpath, ids, unreferenced_thumbs)
    };

    for resolved_tp in candidate_thumbs {
        let _ = std::fs::remove_file(resolved_tp);
    }
    if let Some(p) = folder_path {
        state.watcher.unwatch_folder(std::path::Path::new(&p));
    }
    if !removed_ids.is_empty() {
        let mut v = state.vector_index.write();
        for id in removed_ids {
            v.remove(id);
        }
    }

    let conn = state.db.lock();
    list_folders(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn rescan_watched_folder(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    folder_id: i64,
) -> Result<ScanSummary, String> {
    let (path_str, auto_tag, auto_rename, rename_template): (String, bool, bool, String) = {
        let conn = state.db.lock();
        conn.query_row(
            "SELECT path, auto_tag, auto_rename, rename_template FROM folders WHERE id = ?1",
            params![folder_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get::<_, i64>(1)? != 0,
                    r.get::<_, i64>(2)? != 0,
                    r.get(3)?,
                ))
            },
        )
        .map_err(|e| e.to_string())?
    };

    let state_clone = Arc::clone(&state);
    let app_clone = app.clone();
    let summary = tokio::task::spawn_blocking(move || {
        scan_folder_with_progress(
            &state_clone.db,
            &state_clone.vector_index,
            folder_id,
            std::path::Path::new(&path_str),
            auto_tag,
            &state_clone.thumb_dir,
            |ev| {
                let _ = app_clone.emit("library://scan-progress", &ev);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    if !summary.new_image_ids.is_empty() && auto_tag {
        state.worker_wake.notify_one();
    } else if auto_rename && !auto_tag {
        let state_for_rename = Arc::clone(&state);
        let _ = tokio::task::spawn_blocking(move || {
            let conn = state_for_rename.db.lock();
            let folder_ids: Vec<i64> = conn
                .prepare("SELECT id FROM images WHERE folder_id = ?1 ORDER BY id ASC")
                .ok()
                .and_then(|mut s| {
                    s.query_map(params![folder_id], |r| r.get::<_, i64>(0))
                        .ok()
                        .map(|rows| rows.flatten().collect())
                })
                .unwrap_or_default();
            if !folder_ids.is_empty() {
                let opts = RenameOptions {
                    template: rename_template,
                    ..RenameOptions::default()
                };
                let _ = execute_batch_rename(&conn, &folder_ids, &opts);
            }
        })
        .await;
    }
    Ok(summary)
}
