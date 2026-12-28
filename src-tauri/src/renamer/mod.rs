use crate::db::sync_image_fts;
use anyhow::{anyhow, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const COUNT_PRIORITY_TAGS: &[&str] = &[
    "1girl",
    "2girls",
    "3girls",
    "4girls",
    "5girls",
    "6+girls",
    "multiple_girls",
    "1boy",
    "2boys",
    "3boys",
    "multiple_boys",
    "1other",
    "solo",
];

const EXCLUDED_META_TAGS: &[&str] = &[
    "highres",
    "absurdres",
    "incredibly_absurdres",
    "lowres",
    "commentary",
    "commentary_request",
    "translated",
    "translation_request",
    "check_translation",
    "general",
    "sensitive",
    "questionable",
    "explicit",
    "nsfw",
    "sfw",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameOptions {
    pub template: String,
    pub max_tags: usize,
    pub keep_existing_numeric_id: bool,
    pub include_suggestions: bool,
    pub exclude_meta_tags: bool,
    #[serde(default)]
    pub ignore_character_tags: bool,
}

impl Default for RenameOptions {
    fn default() -> Self {
        Self {
            template: "{id}_{tags}".to_string(),
            max_tags: 7,
            keep_existing_numeric_id: true,
            include_suggestions: true,
            exclude_meta_tags: true,
            ignore_character_tags: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewItem {
    pub image_id: i64,
    pub old_name: String,
    pub new_name: String,
    pub old_path: String,
    pub new_path: String,
    pub unchanged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchRenameResult {
    pub batch_id: String,
    pub renamed_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
    pub first_error: Option<String>,
    pub items: Vec<RenamePreviewItem>,
}

#[derive(Debug, Clone)]
pub struct CandidateTag {
    pub name: String,
    pub category: String,
    pub confirmed: bool,
    pub confidence: f32,
}

pub fn sanitize_filename_token(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut prev_us = false;
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_us = false;
        } else if !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

pub fn extract_leading_numeric_id(stem: &str) -> Option<String> {
    if stem.chars().all(|c| c.is_ascii_digit()) && !stem.is_empty() {
        return Some(stem.to_string());
    }
    if let Some((prefix, _rest)) = stem.split_once('_') {
        if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit()) {
            return Some(prefix.to_string());
        }
    }
    None
}

fn is_emoticon_or_symbol_tag(name: &str) -> bool {
    if name
        .chars()
        .any(|c| matches!(c, ':' | ';' | '<' | '>' | '^' | '=' | '?' | '!' | '~'))
    {
        return true;
    }
    sanitize_filename_token(name).len() < 2
}
fn is_token_subsequence(needle: &[&str], haystack: &[&str]) -> bool {
    if needle.is_empty() || needle.len() >= haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn filter_redundant_subtags<'a>(sorted: Vec<&'a CandidateTag>) -> Vec<&'a CandidateTag> {
    let token_lists: Vec<String> = sorted
        .iter()
        .map(|t| sanitize_filename_token(&t.name))
        .collect();
    let split_tokens: Vec<Vec<&str>> = token_lists
        .iter()
        .map(|s| s.split('_').filter(|p| !p.is_empty()).collect())
        .collect();

    sorted
        .into_iter()
        .enumerate()
        .filter(|(i, tag)| {
            if COUNT_PRIORITY_TAGS.contains(&tag.name.as_str()) {
                return true;
            }
            let needle = &split_tokens[*i];
            !split_tokens.iter().enumerate().any(|(j, haystack)| {
                i != &j && is_token_subsequence(needle, haystack)
            })
        })
        .map(|(_, tag)| tag)
        .collect()
}

pub fn build_booru_filename(
    image_id: i64,
    current_file_path: &Path,
    candidates: &[CandidateTag],
    opts: &RenameOptions,
) -> String {
    let ext = current_file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "png".to_string());

    let stem = current_file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let id_token = if opts.keep_existing_numeric_id {
        extract_leading_numeric_id(stem).unwrap_or_else(|| image_id.to_string())
    } else {
        image_id.to_string()
    };

    let excluded: HashSet<&str> = if opts.exclude_meta_tags {
        EXCLUDED_META_TAGS.iter().copied().collect()
    } else {
        HashSet::new()
    };

    let mut filtered: Vec<&CandidateTag> = candidates
        .iter()
        .filter(|t| {
            if !opts.include_suggestions && !t.confirmed {
                return false;
            }
            if opts.ignore_character_tags && t.category == "character" {
                return false;
            }
            if opts.exclude_meta_tags
                && (t.category == "meta"
                    || t.category == "rating"
                    || excluded.contains(t.name.as_str()))
            {
                return false;
            }
            if is_emoticon_or_symbol_tag(&t.name) {
                return false;
            }
            !sanitize_filename_token(&t.name).is_empty()
        })
        .collect();

    // Sort: 1. Count tags (1girl, 2girls...), 2. Character tags, 3. Confirmed > Suggestion, 4. Confidence DESC, 5. Alphabetical
    filtered.sort_by(|a, b| {
        let a_count_idx = COUNT_PRIORITY_TAGS.iter().position(|&p| p == a.name);
        let b_count_idx = COUNT_PRIORITY_TAGS.iter().position(|&p| p == b.name);
        match (a_count_idx, b_count_idx) {
            (Some(ia), Some(ib)) => return ia.cmp(&ib),
            (Some(_), None) => return std::cmp::Ordering::Less,
            (None, Some(_)) => return std::cmp::Ordering::Greater,
            (None, None) => {}
        }

        let a_char = a.category == "character";
        let b_char = b.category == "character";
        if a_char != b_char {
            return b_char.cmp(&a_char);
        }

        if a.confirmed != b.confirmed {
            return b.confirmed.cmp(&a.confirmed);
        }

        let conf_cmp = b.confidence.total_cmp(&a.confidence);
        if conf_cmp != std::cmp::Ordering::Equal {
            return conf_cmp;
        }
        a.name.cmp(&b.name)
    });

    // Drop redundant sub-tags (e.g. `teeth` when `sharp_teeth` is present) before capping at max_tags
    let filtered = filter_redundant_subtags(filtered);

    // Deduplicate sanitized tokens and sort the descriptive tail alphabetically if scores are close
    // while keeping count + character tags anchored at the front
    let mut selected_tokens: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut anchored_prefix_count = 0usize;

    for tag in filtered.into_iter().take(opts.max_tags.max(1)) {
        let tok = sanitize_filename_token(&tag.name);
        if !tok.is_empty() && seen.insert(tok.clone()) {
            let is_anchor = COUNT_PRIORITY_TAGS.contains(&tag.name.as_str())
                || tag.category == "character";
            if is_anchor && selected_tokens.len() == anchored_prefix_count {
                anchored_prefix_count += 1;
            }
            selected_tokens.push(tok);
        }
    }

    // Sort general tags after the count/character prefix alphabetically (matches Booru convention: 1girl_animal_ears_bangs_black_hair_blush)
    if selected_tokens.len() > anchored_prefix_count {
        selected_tokens[anchored_prefix_count..].sort();
    }

    let tags_joined = selected_tokens.join("_");
    let tpl = if opts.template.trim().is_empty() {
        "{id}_{tags}"
    } else {
        opts.template.trim()
    };

    let mut raw_base = tpl
        .replace("{id}", &id_token)
        .replace("{tags}", &tags_joined)
        .replace("{orig}", &sanitize_filename_token(stem));

    // Clean up leading/trailing/double underscores when {tags} is empty
    while raw_base.contains("__") {
        raw_base = raw_base.replace("__", "_");
    }
    let mut base = sanitize_filename_stem(&raw_base, &id_token);

    // Respect Windows MAX_PATH safely on valid UTF-8 char boundaries
    let parent_len = current_file_path
        .parent()
        .map(|p| p.to_string_lossy().len())
        .unwrap_or(0);
    let max_stem_len = 238usize.saturating_sub(parent_len + ext.len() + 6).max(24);
    if base.len() > max_stem_len {
        truncate_utf8_boundary(&mut base, max_stem_len);
        if let Some(last_us) = base.rfind('_') {
            if last_us >= 8 {
                base.truncate(last_us);
            }
        }
        base = sanitize_filename_stem(&base, &id_token);
    }

    format!("{base}.{ext}")
}

fn truncate_utf8_boundary(s: &mut String, max_bytes: usize) {
    if s.len() <= max_bytes {
        return;
    }
    let mut cut = max_bytes;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    s.truncate(cut);
}

fn sanitize_filename_stem(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_us = false;
    for ch in raw.chars() {
        if ch.is_control()
            || matches!(
                ch,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            )
        {
            if !prev_us && !out.is_empty() {
                out.push('_');
                prev_us = true;
            }
        } else if ch == '_' || ch.is_whitespace() {
            if !prev_us && !out.is_empty() {
                out.push('_');
                prev_us = true;
            }
        } else {
            out.push(ch);
            prev_us = false;
        }
    }

    // Collapse any `..` runs and strip leading/trailing underscores, dots, and spaces (invalid on Windows NTFS)
    while out.contains("..") {
        out = out.replace("..", "_");
    }
    let trimmed = out.trim_matches(|c: char| c == '_' || c == '.' || c.is_whitespace());
    let mut clean = if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    };

    let upper = clean.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        clean = format!("_{clean}");
    }
    clean
}

fn normalized_path_key(p: &Path) -> String {
    if cfg!(windows) {
        p.to_string_lossy().replace('/', "\\").to_lowercase()
    } else {
        p.to_string_lossy().to_string()
    }
}

fn paths_refer_to_same_entry(a: &Path, b: &Path) -> bool {
    normalized_path_key(a) == normalized_path_key(b)
}

fn resolve_non_colliding_path(
    parent: &Path,
    desired_filename: &str,
    current_path: &Path,
    reserved_in_batch: &HashSet<String>,
) -> PathBuf {
    let safe_name = Path::new(desired_filename)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image.png");
    let initial = parent.join(safe_name);
    let initial_key = normalized_path_key(&initial);

    if !reserved_in_batch.contains(&initial_key)
        && (paths_refer_to_same_entry(&initial, current_path) || !initial.exists())
    {
        return initial;
    }

    let p = Path::new(safe_name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("png");

    for suffix in 2..10000 {
        let candidate = parent.join(format!("{stem}_{suffix}.{ext}"));
        let cand_key = normalized_path_key(&candidate);
        if !reserved_in_batch.contains(&cand_key)
            && (paths_refer_to_same_entry(&candidate, current_path) || !candidate.exists())
        {
            return candidate;
        }
    }

    let unique_tail = &Uuid::new_v4().simple().to_string()[..8];
    parent.join(format!("{stem}_{unique_tail}.{ext}"))
}

fn load_candidates_for_image(conn: &Connection, image_id: i64) -> Result<Vec<CandidateTag>> {
    let mut stmt = conn.prepare(
        "SELECT t.name, t.category, it.status, it.confidence
         FROM image_tags it
         JOIN tags t ON t.id = it.tag_id
         WHERE it.image_id = ?1 AND it.status IN ('confirmed', 'searchable_suggestion')",
    )?;
    let rows = stmt.query_map(params![image_id], |r| {
        let st: String = r.get(2)?;
        Ok(CandidateTag {
            name: r.get(0)?,
            category: r.get(1)?,
            confirmed: st == "confirmed",
            confidence: r.get::<_, f64>(3)? as f32,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
}

pub fn preview_rename(
    conn: &Connection,
    image_ids: &[i64],
    opts: &RenameOptions,
) -> Result<Vec<RenamePreviewItem>> {
    let mut previews = Vec::with_capacity(image_ids.len());
    let mut reserved: HashSet<String> = HashSet::new();

    for &image_id in image_ids {
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT file_path, file_name FROM images WHERE id = ?1",
                params![image_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;

        let Some((old_path_str, old_name)) = row else {
            continue;
        };

        let old_path = PathBuf::from(&old_path_str);
        let parent = old_path
            .parent()
            .ok_or_else(|| anyhow!("No parent directory for {}", old_path_str))?;

        let candidates = load_candidates_for_image(conn, image_id)?;
        let desired_name = build_booru_filename(image_id, &old_path, &candidates, opts);
        let new_path = resolve_non_colliding_path(parent, &desired_name, &old_path, &reserved);
        reserved.insert(normalized_path_key(&new_path));

        let new_name = new_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(desired_name);
        let unchanged = old_path == new_path;

        previews.push(RenamePreviewItem {
            image_id,
            old_name,
            new_name,
            old_path: old_path_str,
            new_path: new_path.to_string_lossy().to_string(),
            unchanged,
        });
    }

    Ok(previews)
}

pub fn execute_batch_rename(
    conn: &Connection,
    image_ids: &[i64],
    opts: &RenameOptions,
) -> Result<BatchRenameResult> {
    let previews = preview_rename(conn, image_ids, opts)?;
    let batch_id = Uuid::new_v4().to_string();
    let mut renamed_count = 0usize;
    let mut skipped_count = 0usize;
    let mut failed_count = 0usize;
    let mut first_error: Option<String> = None;

    for item in &previews {
        if item.unchanged {
            skipped_count += 1;
            continue;
        }
        let old_p = Path::new(&item.old_path);
        let new_p = Path::new(&item.new_path);
        if !old_p.exists() {
            skipped_count += 1;
            continue;
        }

        let is_case_only = paths_refer_to_same_entry(old_p, new_p);
        if !is_case_only && new_p.exists() {
            failed_count += 1;
            if first_error.is_none() {
                first_error = Some(format!(
                    "Refusing to overwrite existing destination file: {}",
                    item.new_path
                ));
            }
            continue;
        }

        if let Err(e) = std::fs::rename(old_p, new_p) {
            failed_count += 1;
            if first_error.is_none() {
                first_error = Some(format!(
                    "Failed to rename file {} -> {}: {e}",
                    item.old_path, item.new_path
                ));
            }
            continue;
        }

        let db_res = (|| -> Result<()> {
            conn.execute_batch("SAVEPOINT sp_batch_rename_item")?;
            let step = (|| -> Result<()> {
                conn.execute(
                    "UPDATE images SET file_path = ?1, file_name = ?2 WHERE id = ?3",
                    params![item.new_path, item.new_name, item.image_id],
                )?;
                conn.execute(
                    "INSERT INTO rename_history (batch_id, image_id, old_path, new_path, undone)
                     VALUES (?1, ?2, ?3, ?4, 0)",
                    params![batch_id, item.image_id, item.old_path, item.new_path],
                )?;
                sync_image_fts(conn, item.image_id)?;
                Ok(())
            })();
            match step {
                Ok(()) => {
                    conn.execute_batch("RELEASE SAVEPOINT sp_batch_rename_item")?;
                    Ok(())
                }
                Err(e) => {
                    let _ = conn.execute_batch(
                        "ROLLBACK TO SAVEPOINT sp_batch_rename_item; RELEASE SAVEPOINT sp_batch_rename_item;",
                    );
                    Err(e)
                }
            }
        })();

        if let Err(db_err) = db_res {
            let _ = std::fs::rename(new_p, old_p);
            failed_count += 1;
            if first_error.is_none() {
                first_error = Some(db_err.to_string());
            }
            continue;
        }
        renamed_count += 1;
    }

    if renamed_count == 0 {
        if let Some(err) = first_error {
            return Err(anyhow!(err));
        }
    }

    Ok(BatchRenameResult {
        batch_id,
        renamed_count,
        skipped_count,
        failed_count,
        first_error,
        items: previews,
    })
}

pub fn undo_rename_batch(conn: &Connection, batch_id: &str) -> Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT id, image_id, old_path, new_path
         FROM rename_history
         WHERE batch_id = ?1 AND undone = 0
         ORDER BY id DESC",
    )?;
    let rows: Vec<(i64, i64, String, String)> = stmt
        .query_map(params![batch_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut restored = 0usize;
    for (hist_id, image_id, old_path, new_path) in rows {
        // Verify this image still currently resides at `new_path` in SQLite before touching disk
        let current_db_path: Option<String> = conn
            .query_row(
                "SELECT file_path FROM images WHERE id = ?1",
                params![image_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(cur_db_str) = current_db_path else {
            continue;
        };
        let cur = Path::new(&new_path);
        if !paths_refer_to_same_entry(Path::new(&cur_db_str), cur) {
            continue;
        }

        let target = Path::new(&old_path);
        let is_case_only = paths_refer_to_same_entry(cur, target);
        if cur.exists() && (is_case_only || !target.exists()) {
            std::fs::rename(cur, target)?;
            let old_name = target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();

            let db_res = (|| -> Result<()> {
                conn.execute_batch("SAVEPOINT sp_undo_rename_item")?;
                let step = (|| -> Result<()> {
                    conn.execute(
                        "UPDATE images SET file_path = ?1, file_name = ?2 WHERE id = ?3",
                        params![old_path, old_name, image_id],
                    )?;
                    conn.execute(
                        "UPDATE rename_history SET undone = 1 WHERE id = ?1",
                        params![hist_id],
                    )?;
                    sync_image_fts(conn, image_id)?;
                    Ok(())
                })();
                match step {
                    Ok(()) => {
                        conn.execute_batch("RELEASE SAVEPOINT sp_undo_rename_item")?;
                        Ok(())
                    }
                    Err(e) => {
                        let _ = conn.execute_batch(
                            "ROLLBACK TO SAVEPOINT sp_undo_rename_item; RELEASE SAVEPOINT sp_undo_rename_item;",
                        );
                        Err(e)
                    }
                }
            })();

            if let Err(db_err) = db_res {
                let _ = std::fs::rename(target, cur);
                return Err(db_err);
            }
            restored += 1;
        }
    }

    Ok(restored)
}

pub fn undo_last_rename_for_image(conn: &Connection, image_id: i64) -> Result<Option<String>> {
    let row: Option<(i64, String, String)> = conn
        .query_row(
            "SELECT id, old_path, new_path
             FROM rename_history
             WHERE image_id = ?1 AND undone = 0
             ORDER BY id DESC LIMIT 1",
            params![image_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let Some((hist_id, old_path, new_path)) = row else {
        return Ok(None);
    };

    let current_db_path: Option<String> = conn
        .query_row(
            "SELECT file_path FROM images WHERE id = ?1",
            params![image_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(cur_db_str) = current_db_path else {
        return Ok(None);
    };

    let cur = Path::new(&new_path);
    if !paths_refer_to_same_entry(Path::new(&cur_db_str), cur) {
        return Err(anyhow!(
            "Image was renamed externally or in a newer operation (expected {}, current {})",
            new_path,
            cur_db_str
        ));
    }

    let target = Path::new(&old_path);
    if !cur.exists() {
        return Err(anyhow!("Current file no longer exists: {}", new_path));
    }
    let is_case_only = paths_refer_to_same_entry(cur, target);
    if !is_case_only && target.exists() {
        return Err(anyhow!(
            "Target file already exists at the old path: {}",
            old_path
        ));
    }

    std::fs::rename(cur, target)?;
    let old_name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let db_res = (|| -> Result<()> {
        conn.execute_batch("SAVEPOINT sp_undo_single_rename")?;
        let step = (|| -> Result<()> {
            conn.execute(
                "UPDATE images SET file_path = ?1, file_name = ?2 WHERE id = ?3",
                params![old_path, old_name, image_id],
            )?;
            conn.execute(
                "UPDATE rename_history SET undone = 1 WHERE id = ?1",
                params![hist_id],
            )?;
            sync_image_fts(conn, image_id)?;
            Ok(())
        })();
        match step {
            Ok(()) => {
                conn.execute_batch("RELEASE SAVEPOINT sp_undo_single_rename")?;
                Ok(())
            }
            Err(e) => {
                let _ = conn.execute_batch(
                    "ROLLBACK TO SAVEPOINT sp_undo_single_rename; RELEASE SAVEPOINT sp_undo_single_rename;",
                );
                Err(e)
            }
        }
    })();

    if let Err(db_err) = db_res {
        let _ = std::fs::rename(target, cur);
        return Err(db_err);
    }

    Ok(Some(old_name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{ensure_tag, schema};

    #[test]
    fn test_exact_booru_style_filename_generation() {
        let tags = vec![
            CandidateTag {
                name: "blush".into(),
                category: "general".into(),
                confirmed: false,
                confidence: 0.72,
            },
            CandidateTag {
                name: "highres".into(),
                category: "meta".into(),
                confirmed: false,
                confidence: 0.99,
            },
            CandidateTag {
                name: "black_hair".into(),
                category: "general".into(),
                confirmed: false,
                confidence: 0.91,
            },
            CandidateTag {
                name: "1girl".into(),
                category: "general".into(),
                confirmed: true,
                confidence: 0.98,
            },
            CandidateTag {
                name: "bangs".into(),
                category: "general".into(),
                confirmed: false,
                confidence: 0.85,
            },
            CandidateTag {
                name: "animal_ears".into(),
                category: "general".into(),
                confirmed: false,
                confidence: 0.88,
            },
        ];

        let opts = RenameOptions::default();
        let out = build_booru_filename(21009, Path::new("C:\\Pics\\raw_upload.png"), &tags, &opts);
        assert_eq!(out, "21009_1girl_animal_ears_bangs_black_hair_blush.png");
    }

    #[test]
    fn test_batch_rename_and_single_click_batch_undo() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p1 = dir.path().join("imgA.png");
        let p2 = dir.path().join("imgB.png");
        std::fs::write(&p1, b"fake1")?;
        std::fs::write(&p2, b"fake2")?;

        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute(
            "INSERT INTO folders (path) VALUES (?1)",
            params![dir.path().to_string_lossy().to_string()],
        )?;
        let fid = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (101, ?1, ?2, 'imgA.png', 'imgA.png', 'h1')",
            params![fid, p1.to_string_lossy().to_string()],
        )?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (102, ?1, ?2, 'imgB.png', 'imgB.png', 'h2')",
            params![fid, p2.to_string_lossy().to_string()],
        )?;

        let t_meme = ensure_tag(&conn, "meme", "general")?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (101, ?1, 'confirmed', 'manual', 1.0)",
            params![t_meme],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (102, ?1, 'confirmed', 'manual', 1.0)",
            params![t_meme],
        )?;

        let res = execute_batch_rename(&conn, &[101, 102], &RenameOptions::default())?;
        assert_eq!(res.renamed_count, 2);
        assert!(dir.path().join("101_meme.png").exists());
        assert!(dir.path().join("102_meme.png").exists());

        let restored = undo_rename_batch(&conn, &res.batch_id)?;
        assert_eq!(restored, 2);
        assert!(p1.exists());
        assert!(p2.exists());

        Ok(())
    }

    #[test]
    fn test_redundant_subtag_filter_and_ignore_characters() {
        let tags = vec![
            CandidateTag {
                name: "1girl".into(),
                category: "general".into(),
                confirmed: true,
                confidence: 0.99,
            },
            CandidateTag {
                name: "sharp_teeth".into(),
                category: "general".into(),
                confirmed: false,
                confidence: 0.85,
            },
            CandidateTag {
                name: "teeth".into(),
                category: "general".into(),
                confirmed: false,
                confidence: 0.90,
            },
            CandidateTag {
                name: "hatsune_miku".into(),
                category: "character".into(),
                confirmed: false,
                confidence: 0.82,
            },
        ];

        let with_char = build_booru_filename(
            42,
            Path::new("C:\\Pics\\img.png"),
            &tags,
            &RenameOptions::default(),
        );
        assert_eq!(with_char, "42_1girl_hatsune_miku_sharp_teeth.png");

        let no_char_opts = RenameOptions {
            ignore_character_tags: true,
            ..RenameOptions::default()
        };
        let without_char = build_booru_filename(
            42,
            Path::new("C:\\Pics\\img.png"),
            &tags,
            &no_char_opts,
        );
        assert_eq!(without_char, "42_1girl_sharp_teeth.png");
    }

    #[test]
    fn test_case_only_rename_no_spurious_suffix_and_utf8_template_safety() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p1 = dir.path().join("101_Meme.PNG");
        std::fs::write(&p1, b"case_test")?;

        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute(
            "INSERT INTO folders (path) VALUES (?1)",
            params![dir.path().to_string_lossy().to_string()],
        )?;
        let fid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (101, ?1, ?2, '101_Meme.PNG', '101_Meme.PNG', 'h_case')",
            params![fid, p1.to_string_lossy().to_string()],
        )?;
        let t_meme = ensure_tag(&conn, "meme", "general")?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (101, ?1, 'confirmed', 'manual', 1.0)",
            params![t_meme],
        )?;

        let previews = preview_rename(&conn, &[101], &RenameOptions::default())?;
        assert_eq!(previews.len(), 1);
        assert_eq!(previews[0].new_name, "101_meme.png");

        // Multi-byte UTF-8 + traversal characters in template near MAX_PATH must never panic or escape parent
        let evil_opts = RenameOptions {
            template: format!("..\\/../{}_{{id}}_{{tags}}", "äöüß🔥".repeat(60)),
            ..RenameOptions::default()
        };
        let utf8_name = build_booru_filename(101, &p1, &[], &evil_opts);
        assert!(!utf8_name.contains('/') && !utf8_name.contains('\\') && !utf8_name.contains(".."));
        assert!(utf8_name.ends_with(".png"));

        // Verify undo refuses to move an unrelated file if image 101's DB path later changed
        let res = execute_batch_rename(&conn, &[101], &RenameOptions::default())?;
        assert_eq!(res.renamed_count, 1);

        let moved_again = dir.path().join("101_other_location.png");
        std::fs::rename(dir.path().join("101_meme.png"), &moved_again)?;
        conn.execute(
            "UPDATE images SET file_path = ?1, file_name = '101_other_location.png' WHERE id = 101",
            params![moved_again.to_string_lossy().to_string()],
        )?;
        // Unrelated file now occupies 101_meme.png
        let bystander = dir.path().join("101_meme.png");
        std::fs::write(&bystander, b"bystander_data")?;

        let undone = undo_rename_batch(&conn, &res.batch_id)?;
        assert_eq!(undone, 0);
        assert_eq!(std::fs::read(&bystander)?, b"bystander_data");
        Ok(())
    }
}
