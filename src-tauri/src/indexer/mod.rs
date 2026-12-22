pub mod media;
pub mod watcher;

use crate::db::{prune_orphan_tags, resolve_thumbnail_path, sync_image_fts, vector_index::VectorIndex};
use crate::indexer::media::{inspect_and_prepare_media, is_supported_image};
use anyhow::Result;
use parking_lot::{Mutex, RwLock};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use walkdir::WalkDir;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub added: usize,
    pub relocated: usize,
    pub skipped: usize,
    pub removed: usize,
    pub new_image_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderScanProgressEvent {
    pub folder_id: i64,
    pub folder_name: String,
    pub processed: usize,
    pub total: usize,
    pub added: usize,
    pub current_file: String,
    pub done: bool,
}

pub fn index_single_file(
    db: &Mutex<Connection>,
    folder_id: i64,
    auto_tag: bool,
    file_path: &Path,
    thumb_dir: &Path,
) -> Result<Option<(i64, bool)>> {
    if !file_path.is_file() || !is_supported_image(file_path) {
        return Ok(None);
    }

    let path_str = file_path.to_string_lossy().to_string();
    let file_name = file_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let disk_size = std::fs::metadata(file_path)?.len() as i64;

    // Fast path: check if file_path already exists with identical size AND valid .webp thumbnail on disk
    {
        let conn = db.lock();
        let existing: Option<(i64, i64, String)> = conn
            .query_row(
                "SELECT id, file_size, thumbnail_path FROM images WHERE file_path = ?1",
                params![path_str],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((id, existing_size, thumb_p)) = existing {
            let resolved_tp = resolve_thumbnail_path(&thumb_p, thumb_dir);
            if existing_size == disk_size
                && resolved_tp.ends_with(".webp")
                && Path::new(&resolved_tp).is_file()
            {
                if resolved_tp != thumb_p {
                    let _ = conn.execute(
                        "UPDATE images SET thumbnail_path = ?1 WHERE id = ?2",
                        params![resolved_tp, id],
                    );
                }
                return Ok(Some((id, false)));
            }
        }
    }

    let meta = inspect_and_prepare_media(file_path, thumb_dir)?;
    let colors_json = serde_json::to_string(&meta.dominant_colors)?;
    let thumb_str = meta.thumbnail_path.to_string_lossy().to_string();

    let conn = db.lock();

    // Check if this exact SHA-256 already belonged to an image whose old path disappeared (relocated/externally renamed)
    let relocated_candidate: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, file_path FROM images WHERE sha256 = ?1 LIMIT 1",
            params![meta.sha256],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    if let Some((existing_id, old_path)) = relocated_candidate {
        if old_path != path_str && !Path::new(&old_path).exists() {
            conn.execute(
                "UPDATE images
                 SET folder_id = ?1, file_path = ?2, file_name = ?3, file_size = ?4,
                     width = ?5, height = ?6, thumbnail_path = ?7, dominant_colors = ?8
                 WHERE id = ?9",
                params![
                    folder_id,
                    path_str,
                    file_name,
                    meta.file_size as i64,
                    meta.width as i64,
                    meta.height as i64,
                    thumb_str,
                    colors_json,
                    existing_id
                ],
            )?;
            sync_image_fts(&conn, existing_id)?;
            return Ok(Some((existing_id, false)));
        }
    }

    let initial_status = if auto_tag { "pending" } else { "untagged" };

    conn.execute(
        "INSERT INTO images (
            folder_id, file_path, file_name, original_name, sha256,
            width, height, file_size, thumbnail_path, dominant_colors, tag_status
         ) VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(file_path) DO UPDATE SET
            sha256 = excluded.sha256,
            width = excluded.width,
            height = excluded.height,
            file_size = excluded.file_size,
            thumbnail_path = excluded.thumbnail_path,
            dominant_colors = excluded.dominant_colors",
        params![
            folder_id,
            path_str,
            file_name,
            meta.sha256,
            meta.width as i64,
            meta.height as i64,
            meta.file_size as i64,
            thumb_str,
            colors_json,
            initial_status
        ],
    )?;

    let img_id: i64 = conn.query_row(
        "SELECT id FROM images WHERE file_path = ?1",
        params![path_str],
        |r| r.get(0),
    )?;
    sync_image_fts(&conn, img_id)?;

    Ok(Some((img_id, true)))
}

pub fn scan_folder(
    db: &Mutex<Connection>,
    vec_index: &RwLock<VectorIndex>,
    folder_id: i64,
    folder_path: &Path,
    auto_tag: bool,
    thumb_dir: &Path,
) -> Result<ScanSummary> {
    scan_folder_with_progress(
        db,
        vec_index,
        folder_id,
        folder_path,
        auto_tag,
        thumb_dir,
        |_| {},
    )
}

pub fn scan_folder_with_progress<F>(
    db: &Mutex<Connection>,
    vec_index: &RwLock<VectorIndex>,
    folder_id: i64,
    folder_path: &Path,
    auto_tag: bool,
    thumb_dir: &Path,
    mut on_progress: F,
) -> Result<ScanSummary>
where
    F: FnMut(FolderScanProgressEvent),
{
    let mut summary = ScanSummary::default();
    let mut seen_paths: HashSet<String> = HashSet::new();
    let folder_name = folder_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| folder_path.to_string_lossy().to_string());

    on_progress(FolderScanProgressEvent {
        folder_id,
        folder_name: folder_name.clone(),
        processed: 0,
        total: 0,
        added: 0,
        current_file: String::new(),
        done: false,
    });

    if folder_path.exists() {
        let files: Vec<PathBuf> = WalkDir::new(folder_path)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file() && is_supported_image(e.path()))
            .map(|e| e.into_path())
            .collect();

        let total = files.len();
        on_progress(FolderScanProgressEvent {
            folder_id,
            folder_name: folder_name.clone(),
            processed: 0,
            total,
            added: 0,
            current_file: String::new(),
            done: false,
        });

        let mut last_emit = Instant::now();
        for (idx, p) in files.iter().enumerate() {
            seen_paths.insert(p.to_string_lossy().to_string());
            match index_single_file(db, folder_id, auto_tag, p, thumb_dir) {
                Ok(Some((id, is_new))) => {
                    if is_new {
                        summary.added += 1;
                        if auto_tag {
                            summary.new_image_ids.push(id);
                        }
                    } else {
                        summary.skipped += 1;
                    }
                }
                Ok(None) => {}
                Err(_) => {}
            }

            let processed = idx + 1;
            if idx == 0
                || processed == total
                || last_emit.elapsed() >= Duration::from_millis(75)
            {
                let current_file = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                on_progress(FolderScanProgressEvent {
                    folder_id,
                    folder_name: folder_name.clone(),
                    processed,
                    total,
                    added: summary.added,
                    current_file,
                    done: false,
                });
                last_emit = Instant::now();
            }
        }
    }

    // Prune stale entries whose files no longer exist on disk
    let stale_ids: Vec<i64> = {
        let conn = db.lock();
        let mut stmt =
            conn.prepare("SELECT id, file_path FROM images WHERE folder_id = ?1")?;
        let rows = stmt.query_map(params![folder_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut to_remove = Vec::new();
        for row in rows.flatten() {
            if !seen_paths.contains(&row.1) && !Path::new(&row.1).exists() {
                to_remove.push(row.0);
            }
        }
        for &id in &to_remove {
            let _ = conn.execute("DELETE FROM images_fts WHERE rowid = ?1", params![id]);
            let _ = conn.execute("DELETE FROM image_tags WHERE image_id = ?1", params![id]);
            let _ = conn.execute("DELETE FROM images WHERE id = ?1", params![id]);
        }
        if !to_remove.is_empty() {
            let _ = prune_orphan_tags(&conn);
        }
        to_remove
    };

    if !stale_ids.is_empty() {
        let mut v = vec_index.write();
        for id in stale_ids {
            v.remove(id);
            summary.removed += 1;
        }
    }

    let total_seen = seen_paths.len();
    on_progress(FolderScanProgressEvent {
        folder_id,
        folder_name,
        processed: total_seen,
        total: total_seen,
        added: summary.added,
        current_file: String::new(),
        done: true,
    });

    Ok(summary)
}

pub fn find_matching_folder_for_path(conn: &Connection, file_path: &Path) -> Result<Option<(i64, bool, bool, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, path, auto_tag, auto_rename, rename_template
         FROM folders WHERE enabled = 1",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)? != 0,
            r.get::<_, i64>(3)? != 0,
            r.get::<_, String>(4)?,
        ))
    })?;

    let mut best: Option<(usize, (i64, bool, bool, String))> = None;
    for row in rows.flatten() {
        let fpath = PathBuf::from(&row.1);
        if file_path.starts_with(&fpath) {
            let len = row.1.len();
            if best.as_ref().map(|b| len > b.0).unwrap_or(true) {
                best = Some((len, (row.0, row.2, row.3, row.4)));
            }
        }
    }
    Ok(best.map(|b| b.1))
}
