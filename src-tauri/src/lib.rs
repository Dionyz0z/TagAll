pub mod ai;
pub mod commands;
pub mod db;
pub mod indexer;
pub mod renamer;
pub mod state;

use crate::ai::worker::spawn_background_worker;
use crate::db::{get_setting, normalize_tag_name, set_setting};
use crate::indexer::{
    find_matching_folder_for_path, index_single_file_with_vec, media::regenerate_media_extras,
};
use crate::renamer::{execute_batch_rename, RenameOptions};
use crate::state::SharedState;
use rusqlite::params;
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering, Arc};
use tauri::{Emitter, Manager};
use tokio::sync::mpsc::unbounded_channel;

pub fn detect_portable_data_dir_from(exe_dir: &Path) -> Option<PathBuf> {
    let has_marker =
        exe_dir.join("portable.txt").is_file() || exe_dir.join(".portable").is_file();
    if has_marker {
        Some(exe_dir.join("data"))
    } else {
        None
    }
}

pub fn detect_portable_data_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    detect_portable_data_dir_from(exe_dir)
}

pub fn run() {
    let portable_data_dir = detect_portable_data_dir();
    if let Some(ref data_dir) = portable_data_dir {
        let webview_dir = data_dir.join("webview");
        let _ = std::fs::create_dir_all(&webview_dir);
        if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
            // SAFETY: executed on the main thread before any background threads or WebView2 start.
            unsafe {
                std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &webview_dir);
            }
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let app_data_dir = portable_data_dir.clone().unwrap_or_else(|| {
                app.path()
                    .app_data_dir()
                    .unwrap_or_else(|_| PathBuf::from("./tagall_data"))
            });

            let (watch_tx, mut watch_rx) = unbounded_channel::<PathBuf>();
            let shared_state = SharedState::initialize(app_data_dir, watch_tx)?;

            // Clean up any historical images whose tag_error came from the old OCR box sort total-order panic
            // and apply default tag alias/blacklist rules once on existing databases
            {
                let mut conn = shared_state.db.lock();
                let _ = conn.execute(
                    "UPDATE images
                     SET tag_status = CASE WHEN tagged_at IS NULL THEN 'untagged' ELSE 'done' END,
                         tag_error = ''
                     WHERE tag_status = 'error' AND tag_error LIKE '%total order%'",
                    [],
                );
                let rules_applied = get_setting(&conn, "tag_rules_migrated_v1")
                    .ok()
                    .flatten()
                    .is_some();
                if !rules_applied {
                    let rules = crate::db::load_tag_rules(&conn);
                    let _ = crate::db::apply_tag_rules_to_db(&mut conn, &rules);
                    let _ = set_setting(&conn, "tag_rules_migrated_v1", "1");
                }

                // Clean up any existing unconfirmed text-gated UI/screenshot tags on already-OCR'd images with little/no text
                let ocr_gate_cleaned = get_setting(&conn, "siglip_ocr_text_gate_v1")
                    .ok()
                    .flatten()
                    .is_some();
                if !ocr_gate_cleaned {
                    let rows: Vec<(i64, String)> = conn
                        .prepare("SELECT id, ocr_full_text FROM images WHERE tag_status = 'done'")
                        .and_then(|mut s| {
                            let v: Vec<(i64, String)> = s
                                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                                .flatten()
                                .collect();
                            Ok(v)
                        })
                        .unwrap_or_default();
                    for (img_id, ocr_txt) in rows {
                        let alnum = crate::ai::concepts::count_ocr_alnum_chars(&ocr_txt);
                        if crate::ai::concepts::prune_text_gated_siglip_tags_for_image(&conn, img_id, alnum)
                            .unwrap_or(0)
                            > 0
                        {
                            let _ = crate::db::sync_image_fts(&conn, img_id);
                        }
                    }
                    let _ = crate::db::prune_orphan_tags(&conn);
                    let _ = set_setting(&conn, "siglip_ocr_text_gate_v1", "1");
                }

                // Repair any historical auto-tags whose stored status drifted from their confidence
                // (e.g. legacy pre-v0.1.3 rows where SigLIP2 overwrote status='uncertain_idea' onto a 98% CAFormer tag)
                let thresholds = crate::db::load_tag_thresholds(&conn);
                let _ = crate::db::reclassify_auto_tags(&conn, &thresholds);

                // One-time FTS5 resync so existing databases gain appended digit-split tokens (`1girl` -> `1girl girl`)
                // while preserving short identifiers (`2b`, `a2`, `3d`) intact
                let fts_digit_split_done = get_setting(&conn, "fts_digit_split_v1")
                    .ok()
                    .flatten()
                    .is_some();
                if !fts_digit_split_done {
                    let all_ids: Vec<i64> = conn
                        .prepare("SELECT id FROM images")
                        .and_then(|mut s| {
                            let v: Vec<i64> = s.query_map([], |r| r.get(0))?.flatten().collect();
                            Ok(v)
                        })
                        .unwrap_or_default();
                    if let Ok(tx) = conn.transaction() {
                        for img_id in all_ids {
                            let _ = crate::db::sync_image_fts(&tx, img_id);
                        }
                        let _ = set_setting(&tx, "fts_digit_split_v1", "1");
                        let _ = tx.commit();
                    }
                }
            }

            // Background listener for live file-system watcher events (batched & deduplicated over 350ms)
            let state_for_watch = Arc::clone(&shared_state);
            let app_for_watch = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some(first_path) = watch_rx.recv().await {
                    // Coalesce burst events (e.g. copying or batch-renaming hundreds of files) in one 350ms window
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    let mut batch_paths = std::collections::HashSet::new();
                    batch_paths.insert(first_path);
                    while let Ok(more) = watch_rx.try_recv() {
                        batch_paths.insert(more);
                    }

                    if state_for_watch.worker_paused.load(Ordering::SeqCst) {
                        continue;
                    }

                    let st = Arc::clone(&state_for_watch);
                    let app_h = app_for_watch.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let mut last_new_id: Option<i64> = None;
                        let mut wake_worker = false;

                        for changed_path in batch_paths {
                            let folder_match = {
                                let conn = st.db.lock();
                                find_matching_folder_for_path(&conn, &changed_path).unwrap_or(None)
                            };
                            if let Some((folder_id, auto_tag, auto_rename, tpl)) = folder_match {
                                if let Ok(Some((img_id, is_new))) = index_single_file_with_vec(
                                    &st.db,
                                    Some(&st.vector_index),
                                    folder_id,
                                    auto_tag,
                                    &changed_path,
                                    &st.thumb_dir,
                                ) {
                                    if is_new {
                                        last_new_id = Some(img_id);
                                        if auto_tag {
                                            wake_worker = true;
                                        } else if auto_rename {
                                            let opts = RenameOptions {
                                                template: tpl,
                                                ..RenameOptions::default()
                                            };
                                            let conn = st.db.lock();
                                            let _ = execute_batch_rename(&conn, &[img_id], &opts);
                                        }
                                    }
                                }
                            }
                        }

                        if let Some(img_id) = last_new_id {
                            let _ = app_h.emit("library://image-added", img_id);
                        }
                        if wake_worker {
                            st.worker_wake.notify_one();
                        }
                    })
                    .await;
                }
            });

            // Background ONNX DirectML Auto-Tagging worker
            spawn_background_worker(app.handle().clone(), Arc::clone(&shared_state));

            // One-time cleanup of mutilated 0/1-char emoticon tags (;d -> d, ^_^ -> "") & category sync from selected_tags.csv
            {
                let state_for_tag_fix = Arc::clone(&shared_state);
                tauri::async_runtime::spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        let already_done = {
                            let conn = state_for_tag_fix.db.lock();
                            get_setting(&conn, "tag_vocab_repair_v1")
                                .ok()
                                .flatten()
                                .is_some()
                        };
                        if already_done {
                            return;
                        }
                        {
                            let conn = state_for_tag_fix.db.lock();
                            // Remove empty or single-char mutilated tags (;d -> d, ;p -> p, <3 -> 3, ^_^ -> "") not confirmed manually
                            let _ = conn.execute(
                                "DELETE FROM image_tags
                                 WHERE source = 'caformer'
                                   AND status != 'confirmed'
                                   AND tag_id IN (
                                       SELECT id FROM tags WHERE name = '' OR name IN ('d', 'p', 'o', '3', 'c', 'q')
                                   )",
                                [],
                            );
                            let _ = crate::db::prune_orphan_tags(&conn);
                        }

                        // If CAFormer selected_tags.csv is present, repair any existing tag categories in SQLite
                        let csv_path = state_for_tag_fix
                            .current_models_dir()
                            .join("caformer_b36")
                            .join("selected_tags.csv");
                        if csv_path.is_file() {
                            if let Ok(mut rdr) = csv::Reader::from_path(&csv_path) {
                                let mut updates: Vec<(String, String)> = Vec::new();
                                for rec in rdr.records().flatten() {
                                    let raw_name = normalize_tag_name(rec.get(1).unwrap_or(""));
                                    let raw_cat = match rec.get(2).unwrap_or("0").trim() {
                                        "1" | "artist" => "artist",
                                        "3" | "copyright" => "copyright",
                                        "4" | "character" => "character",
                                        "5" | "meta" => "meta",
                                        "9" | "rating" => "rating",
                                        _ => continue,
                                    };
                                    if !raw_name.is_empty() {
                                        updates.push((raw_name, raw_cat.to_string()));
                                    }
                                }
                                if !updates.is_empty() {
                                    let mut conn = state_for_tag_fix.db.lock();
                                    if let Ok(tx) = conn.transaction() {
                                        for (tname, tcat) in updates {
                                            let _ = tx.execute(
                                                "UPDATE tags SET category = ?1 WHERE name = ?2 AND category != ?1",
                                                params![tcat, tname],
                                            );
                                        }
                                        let _ = tx.commit();
                                    }
                                }
                            }
                        }

                        let conn = state_for_tag_fix.db.lock();
                        let _ = set_setting(&conn, "tag_vocab_repair_v1", "1");
                    })
                    .await;
                });
            }

            // One-time background migration to upgrade already-indexed image palettes and 640px WebP thumbnails
            let state_for_colors = Arc::clone(&shared_state);
            let app_for_colors = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    let needs_upgrade = {
                        let conn = state_for_colors.db.lock();
                        get_setting(&conn, "media_extras_v4_webp")
                            .ok()
                            .flatten()
                            .is_none()
                    };
                    if !needs_upgrade {
                        return;
                    }
                    let rows: Vec<(i64, String)> = {
                        let conn = state_for_colors.db.lock();
                        let Ok(mut stmt) = conn.prepare("SELECT id, file_path FROM images") else {
                            return;
                        };
                        let mapped = stmt
                            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                            .ok()
                            .map(|it| it.flatten().collect())
                            .unwrap_or_default();
                        mapped
                    };
                    for (img_id, fpath) in rows {
                        if state_for_colors.worker_paused.load(Ordering::SeqCst) {
                            return;
                        }
                        let p = Path::new(&fpath);
                        if p.is_file() {
                            if let Ok((colors, thumb_path)) =
                                regenerate_media_extras(p, &state_for_colors.thumb_dir)
                            {
                                if let Ok(cjson) = serde_json::to_string(&colors) {
                                    let thumb_str = thumb_path.to_string_lossy().to_string();
                                    let conn = state_for_colors.db.lock();
                                    let _ = conn.execute(
                                        "UPDATE images SET dominant_colors = ?1, thumbnail_path = ?2 WHERE id = ?3",
                                        params![cjson, thumb_str, img_id],
                                    );
                                }
                            }
                        }
                    }
                    {
                        let conn = state_for_colors.db.lock();
                        let _ = set_setting(&conn, "media_extras_v4_webp", "1");
                    }
                    let _ = app_for_colors.emit("library://media-recomputed", 0i64);
                })
                .await;
            });

            app.manage(shared_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::folders::list_watched_folders,
            commands::folders::add_watched_folder,
            commands::folders::update_folder_settings,
            commands::folders::remove_watched_folder,
            commands::folders::rescan_watched_folder,
            commands::images::get_image_details,
            commands::images::update_image_metadata,
            commands::images::requeue_images_for_tagging,
            commands::images::queue_all_untagged,
            commands::images::cancel_tagging_queue,
            commands::images::clear_auto_tags,
            commands::images::clear_image_ocr,
            commands::images::delete_ocr_block,
            commands::images::clear_batch_ocr,
            commands::images::get_tagging_queue_stats,
            commands::images::recompute_media_extras,
            commands::images::reveal_in_explorer,
            commands::images::copy_image_to_clipboard,
            commands::images::trash_images,
            commands::tags::add_manual_tag,
            commands::tags::remove_image_tag,
            commands::tags::promote_suggestion_tag,
            commands::tags::dismiss_suggestion_tag,
            commands::tags::promote_all_searchable_suggestions,
            commands::tags::autocomplete_tags,
            commands::tags::rename_or_merge_library_tag,
            commands::tags::blacklist_library_tag,
            commands::search::preload_semantic_model,
            commands::search::query_images,
            commands::search::find_similar_images,
            commands::search::get_smart_views,
            commands::search::save_smart_view,
            commands::search::delete_smart_view,
            commands::settings::get_app_runtime_info,
            commands::settings::get_tag_thresholds,
            commands::settings::set_tag_thresholds,
            commands::settings::get_tag_rules,
            commands::settings::set_tag_rules,
            commands::settings::get_custom_concepts,
            commands::settings::set_custom_concepts,
            commands::settings::clear_library_database,
            commands::renamer::preview_batch_rename,
            commands::renamer::apply_batch_rename,
            commands::renamer::undo_batch_rename,
            commands::renamer::undo_single_image_rename,
            commands::models::get_models_overview,
            commands::models::set_active_tagger_model,
            commands::models::set_active_semantic_model,
            commands::models::set_custom_models_dir,
            commands::models::download_ai_model,
            commands::models::reindex_tagger_tags,
            commands::models::reindex_semantic_embeddings,
            commands::models::unload_vram_models,
        ])
        .run(tauri::generate_context!())
        .expect("Failed to start TagAll");
}
