pub mod schema;
pub mod vector_index;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderRecord {
    pub id: i64,
    pub path: String,
    pub auto_tag: bool,
    pub auto_rename: bool,
    pub rename_template: String,
    pub enabled: bool,
    pub image_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageSummary {
    pub id: i64,
    pub folder_id: i64,
    pub file_path: String,
    pub file_name: String,
    pub thumbnail_path: String,
    pub width: i64,
    pub height: i64,
    pub file_size: i64,
    pub rating: String,
    pub tag_status: String,
    pub dominant_colors: Vec<String>,
    pub has_ocr: bool,
    pub top_tags: Vec<String>,
    pub score: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagEntry {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub status: String,
    pub source: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagCount {
    pub name: String,
    pub category: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrBlockRecord {
    pub id: i64,
    pub text: String,
    pub confidence: f32,
    pub bbox: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameHistoryItem {
    pub id: i64,
    pub batch_id: String,
    pub image_id: i64,
    pub old_path: String,
    pub new_path: String,
    pub undone: bool,
    pub renamed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageDetail {
    pub id: i64,
    pub folder_id: i64,
    pub file_path: String,
    pub file_name: String,
    pub original_name: String,
    pub sha256: String,
    pub width: i64,
    pub height: i64,
    pub file_size: i64,
    pub thumbnail_path: String,
    pub dominant_colors: Vec<String>,
    pub rating: String,
    pub notes: String,
    pub creator: String,
    pub source_name: String,
    pub source_url: String,
    pub ocr_full_text: String,
    pub tag_status: String,
    pub tag_error: String,
    pub confirmed_tags: Vec<TagEntry>,
    pub searchable_suggestions: Vec<TagEntry>,
    pub uncertain_ideas: Vec<TagEntry>,
    pub ocr_blocks: Vec<OcrBlockRecord>,
    pub last_rename: Option<RenameHistoryItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartView {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub query_json: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchParams {
    pub query: String,
    pub semantic: bool,
    pub folder_id: Option<i64>,
    pub rating: Option<String>,
    pub hide_nsfw: bool,
    pub has_ocr: Option<bool>,
    pub tag_status: Option<String>,
    pub required_tags: Vec<String>,
    pub limit: Option<usize>,
}

pub const TAG_STORE_FLOOR: f32 = 0.15;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TagThresholds {
    pub general_active: f32,
    pub general_uncertain: f32,
    pub character_active: f32,
    pub character_uncertain: f32,
}

impl Default for TagThresholds {
    fn default() -> Self {
        Self {
            general_active: 0.50,
            general_uncertain: 0.25,
            character_active: 0.75,
            character_uncertain: 0.50,
        }
    }
}

impl TagThresholds {
    pub fn sanitized(self) -> Self {
        let general_active = self.general_active.clamp(TAG_STORE_FLOOR, 0.99);
        let general_uncertain = self.general_uncertain.clamp(TAG_STORE_FLOOR, general_active);
        let character_active = self.character_active.clamp(TAG_STORE_FLOOR, 0.99);
        let character_uncertain = self
            .character_uncertain
            .clamp(TAG_STORE_FLOOR, character_active);
        Self {
            general_active,
            general_uncertain,
            character_active,
            character_uncertain,
        }
    }
}

pub const DEFAULT_TAG_ALIASES_TEXT: &str = "fake_screenshot = screenshot";

pub const DEFAULT_TAG_BLACKLIST_TEXT: &str = "\
commentary_request
commentary
english_commentary
symbol_only_commentary
partial_commentary
mixed_language_commentary
translation_request
check_translation
rough_translation
partially_translated
hard_translated
bad_id
bad_pixiv_id
bad_twitter_id
bad_source
md5_mismatch
third_party_edit
sample_watermark
duplicate
pixel_perfect_duplicate
lowres";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TagRules {
    pub aliases_text: String,
    pub blacklist_text: String,
}

impl Default for TagRules {
    fn default() -> Self {
        Self {
            aliases_text: DEFAULT_TAG_ALIASES_TEXT.to_string(),
            blacklist_text: DEFAULT_TAG_BLACKLIST_TEXT.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagRulesApplyStats {
    pub merged_usages: usize,
    pub blacklisted_removed: usize,
}

impl TagRules {
    pub fn parsed_aliases(&self) -> HashMap<String, String> {
        let mut raw_map: HashMap<String, String> = HashMap::new();
        for line in self.aliases_text.lines() {
            let clean_line = line.split('#').next().unwrap_or("").trim();
            if clean_line.is_empty() || clean_line.starts_with("//") {
                continue;
            }
            let parts = if let Some((l, r)) = clean_line.split_once("->") {
                Some((l, r))
            } else {
                clean_line.split_once('=')
            };
            if let Some((src_raw, dst_raw)) = parts {
                let src = normalize_tag_name(src_raw);
                let dst = normalize_tag_name(dst_raw);
                if !src.is_empty() && !dst.is_empty() && src != dst {
                    raw_map.insert(src, dst);
                }
            }
        }

        // Resolve up to 4 hops safely without cycles
        let keys: Vec<String> = raw_map.keys().cloned().collect();
        let mut resolved = HashMap::with_capacity(keys.len());
        for k in keys {
            let mut cur = raw_map.get(&k).cloned().unwrap_or_default();
            for _ in 0..3 {
                if let Some(next) = raw_map.get(&cur) {
                    if next == &k || next == &cur {
                        break;
                    }
                    cur = next.clone();
                } else {
                    break;
                }
            }
            if !cur.is_empty() && cur != k {
                resolved.insert(k, cur);
            }
        }
        resolved
    }

    pub fn parsed_blacklist(&self) -> HashSet<String> {
        let mut set = HashSet::new();
        for line in self.blacklist_text.lines() {
            let clean_line = line.split('#').next().unwrap_or("").trim();
            if clean_line.is_empty() || clean_line.starts_with("//") {
                continue;
            }
            for tok in clean_line.split(',') {
                let clean = normalize_tag_name(tok);
                if !clean.is_empty() {
                    set.insert(clean);
                }
            }
        }
        set
    }

    pub fn transform_prediction(
        raw_name: &str,
        aliases: &HashMap<String, String>,
        blacklist: &HashSet<String>,
    ) -> Option<String> {
        let clean = normalize_tag_name(raw_name);
        if clean.is_empty() || blacklist.contains(&clean) {
            return None;
        }
        let mapped = aliases.get(&clean).cloned().unwrap_or(clean);
        if mapped.is_empty() || blacklist.contains(&mapped) {
            return None;
        }
        Some(mapped)
    }
}

pub fn load_tag_rules(conn: &Connection) -> TagRules {
    match get_setting(conn, "tag_rules") {
        Ok(Some(json)) => serde_json::from_str::<TagRules>(&json).unwrap_or_default(),
        _ => TagRules::default(),
    }
}

pub fn save_tag_rules(conn: &Connection, rules: &TagRules) -> Result<TagRules> {
    let trimmed = TagRules {
        aliases_text: rules.aliases_text.trim().to_string(),
        blacklist_text: rules.blacklist_text.trim().to_string(),
    };
    let json = serde_json::to_string(&trimmed)?;
    set_setting(conn, "tag_rules", &json)?;
    Ok(trimmed)
}

fn tag_status_rank(st: &str) -> u8 {
    match st {
        "confirmed" => 5,
        "dismissed" => 4,
        "searchable_suggestion" => 3,
        "uncertain_idea" => 2,
        "hidden" => 1,
        _ => 0,
    }
}

pub fn rename_or_merge_tag(
    conn: &mut Connection,
    old_name: &str,
    new_name: &str,
) -> Result<usize> {
    let src = normalize_tag_name(old_name);
    let dst = normalize_tag_name(new_name);
    if src.is_empty() || dst.is_empty() {
        anyhow::bail!("Tag names cannot be empty");
    }
    if src == dst {
        return Ok(0);
    }

    let tx = conn.transaction()?;
    let src_row: Option<(i64, String)> = tx
        .query_row(
            "SELECT id, category FROM tags WHERE name = ?1",
            params![src],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    let Some((src_id, src_cat)) = src_row else {
        tx.commit()?;
        return Ok(0);
    };

    let affected: Vec<(i64, String, String, f64)> = {
        let mut stmt = tx.prepare(
            "SELECT image_id, status, source, confidence
             FROM image_tags
             WHERE tag_id = ?1",
        )?;
        let rows = stmt.query_map(params![src_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, f64>(3)?,
            ))
        })?;
        rows.flatten().collect()
    };

    let dst_row: Option<(i64, String)> = tx
        .query_row(
            "SELECT id, category FROM tags WHERE name = ?1",
            params![dst],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    if let Some((dst_id, dst_cat)) = dst_row {
        // Upgrade dst category only for meaningful Booru semantic categories (never overwrite general with meta)
        if dst_cat == "general" && matches!(src_cat.as_str(), "character" | "copyright" | "artist")
        {
            tx.execute(
                "UPDATE tags SET category = ?1 WHERE id = ?2",
                params![src_cat, dst_id],
            )?;
        }

        for (img_id, src_st, src_source, src_conf) in &affected {
            let existing_dst: Option<(String, String, f64)> = tx
                .query_row(
                    "SELECT status, source, confidence
                     FROM image_tags
                     WHERE image_id = ?1 AND tag_id = ?2",
                    params![img_id, dst_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;

            if let Some((dst_st, dst_source, dst_conf)) = existing_dst {
                let merged_conf = dst_conf.max(*src_conf);
                let (merged_st, merged_source) =
                    if tag_status_rank(src_st) > tag_status_rank(&dst_st) {
                        (src_st.as_str(), src_source.as_str())
                    } else {
                        (dst_st.as_str(), dst_source.as_str())
                    };
                tx.execute(
                    "UPDATE image_tags
                     SET status = ?1, source = ?2, confidence = ?3
                     WHERE image_id = ?4 AND tag_id = ?5",
                    params![merged_st, merged_source, merged_conf, img_id, dst_id],
                )?;
                tx.execute(
                    "DELETE FROM image_tags WHERE image_id = ?1 AND tag_id = ?2",
                    params![img_id, src_id],
                )?;
            } else {
                tx.execute(
                    "UPDATE image_tags SET tag_id = ?1 WHERE image_id = ?2 AND tag_id = ?3",
                    params![dst_id, img_id, src_id],
                )?;
            }
        }

        tx.execute("DELETE FROM tags WHERE id = ?1", params![src_id])?;
    } else {
        // Pure rename: if renaming a meta tag like fake_screenshot -> screenshot, reset 'meta' to 'general'
        let next_cat = if src_cat == "meta" { "general" } else { src_cat.as_str() };
        tx.execute(
            "UPDATE tags SET name = ?1, category = ?2 WHERE id = ?3",
            params![dst, next_cat, src_id],
        )?;
    }

    for (img_id, _, _, _) in &affected {
        sync_image_fts(&tx, *img_id)?;
    }

    tx.commit()?;
    Ok(affected.len())
}

pub fn apply_tag_rules_to_db(
    conn: &mut Connection,
    rules: &TagRules,
) -> Result<TagRulesApplyStats> {
    let mut stats = TagRulesApplyStats::default();
    let aliases = rules.parsed_aliases();
    let mut sorted_pairs: Vec<(String, String)> = aliases.into_iter().collect();
    sorted_pairs.sort_by(|a, b| a.0.cmp(&b.0));

    for (src, dst) in sorted_pairs {
        stats.merged_usages += rename_or_merge_tag(conn, &src, &dst)?;
    }

    let blacklist = rules.parsed_blacklist();
    if !blacklist.is_empty() {
        let tx = conn.transaction()?;
        let mut affected_images: HashSet<i64> = HashSet::new();
        for blk in &blacklist {
            let tag_id_opt: Option<i64> = tx
                .query_row("SELECT id FROM tags WHERE name = ?1", params![blk], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(tid) = tag_id_opt {
                let imgs: Vec<i64> = {
                    let mut stmt = tx.prepare(
                        "SELECT image_id FROM image_tags
                         WHERE tag_id = ?1 AND status != 'confirmed'",
                    )?;
                    let rows = stmt.query_map(params![tid], |r| r.get::<_, i64>(0))?;
                    rows.flatten().collect()
                };
                if !imgs.is_empty() {
                    let removed = tx.execute(
                        "DELETE FROM image_tags WHERE tag_id = ?1 AND status != 'confirmed'",
                        params![tid],
                    )?;
                    stats.blacklisted_removed += removed;
                    for id in imgs {
                        affected_images.insert(id);
                    }
                }
            }
        }
        prune_orphan_tags(&tx)?;
        for img_id in affected_images {
            sync_image_fts(&tx, img_id)?;
        }
        tx.commit()?;
    }

    Ok(stats)
}

pub fn load_tag_thresholds(conn: &Connection) -> TagThresholds {
    match get_setting(conn, "tag_thresholds") {
        Ok(Some(json)) => serde_json::from_str::<TagThresholds>(&json)
            .map(TagThresholds::sanitized)
            .unwrap_or_default(),
        _ => TagThresholds::default(),
    }
}

pub fn save_tag_thresholds(conn: &Connection, thresholds: &TagThresholds) -> Result<TagThresholds> {
    let clean = thresholds.sanitized();
    let json = serde_json::to_string(&clean)?;
    set_setting(conn, "tag_thresholds", &json)?;
    Ok(clean)
}

pub fn classify_tag_status(category: &str, conf: f32, t: &TagThresholds) -> &'static str {
    if category == "character" {
        if conf >= t.character_active {
            "searchable_suggestion"
        } else if conf >= t.character_uncertain {
            "uncertain_idea"
        } else {
            "hidden"
        }
    } else if conf >= t.general_active {
        "searchable_suggestion"
    } else if conf >= t.general_uncertain {
        "uncertain_idea"
    } else {
        "hidden"
    }
}

pub fn reclassify_auto_tags_for_image(
    conn: &Connection,
    image_id: i64,
    t: &TagThresholds,
) -> Result<usize> {
    let clean = t.sanitized();
    let round4 = |v: f32| (v as f64 * 10000.0).round() / 10000.0;
    let changed = conn.execute(
        "UPDATE image_tags
         SET status = CASE
            WHEN (SELECT category FROM tags WHERE tags.id = image_tags.tag_id) = 'character' THEN
                CASE
                    WHEN confidence >= ?3 THEN 'searchable_suggestion'
                    WHEN confidence >= ?4 THEN 'uncertain_idea'
                    ELSE 'hidden'
                END
            ELSE
                CASE
                    WHEN confidence >= ?1 THEN 'searchable_suggestion'
                    WHEN confidence >= ?2 THEN 'uncertain_idea'
                    ELSE 'hidden'
                END
         END
         WHERE image_id = ?5
           AND source NOT IN ('manual', 'ocr')
           AND status IN ('searchable_suggestion', 'uncertain_idea', 'hidden')",
        params![
            round4(clean.general_active),
            round4(clean.general_uncertain),
            round4(clean.character_active),
            round4(clean.character_uncertain),
            image_id
        ],
    )?;
    Ok(changed)
}

pub fn reclassify_auto_tags(conn: &Connection, t: &TagThresholds) -> Result<usize> {
    let clean = t.sanitized();
    // Round slider f32 thresholds to 4 decimal places as f64 so e.g. 0.20f32 doesn't become 0.20000000298 in SQLite
    let round4 = |v: f32| (v as f64 * 10000.0).round() / 10000.0;
    let ga = round4(clean.general_active);
    let gu = round4(clean.general_uncertain);
    let ca = round4(clean.character_active);
    let cu = round4(clean.character_uncertain);

    conn.execute_batch("BEGIN")?;
    let res = (|| -> Result<usize> {
        // Find only images that actually have at least one auto-tag whose stored status disagrees with thresholds
        let affected_images: Vec<i64> = {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT it.image_id
                 FROM image_tags it
                 JOIN tags tg ON tg.id = it.tag_id
                 WHERE it.source NOT IN ('manual', 'ocr')
                   AND it.status IN ('searchable_suggestion', 'uncertain_idea', 'hidden')
                   AND it.status != (
                       CASE
                           WHEN tg.category = 'character' THEN
                               CASE
                                   WHEN it.confidence >= ?3 THEN 'searchable_suggestion'
                                   WHEN it.confidence >= ?4 THEN 'uncertain_idea'
                                   ELSE 'hidden'
                               END
                           ELSE
                               CASE
                                   WHEN it.confidence >= ?1 THEN 'searchable_suggestion'
                                   WHEN it.confidence >= ?2 THEN 'uncertain_idea'
                                   ELSE 'hidden'
                               END
                       END
                   )",
            )?;
            let rows = stmt.query_map(params![ga, gu, ca, cu], |r| r.get::<_, i64>(0))?;
            rows.flatten().collect()
        };

        if affected_images.is_empty() {
            return Ok(0);
        }

        let changed = conn.execute(
            "UPDATE image_tags
             SET status = CASE
                WHEN (SELECT category FROM tags WHERE tags.id = image_tags.tag_id) = 'character' THEN
                    CASE
                        WHEN confidence >= ?3 THEN 'searchable_suggestion'
                        WHEN confidence >= ?4 THEN 'uncertain_idea'
                        ELSE 'hidden'
                    END
                ELSE
                    CASE
                        WHEN confidence >= ?1 THEN 'searchable_suggestion'
                        WHEN confidence >= ?2 THEN 'uncertain_idea'
                        ELSE 'hidden'
                    END
             END
             WHERE source NOT IN ('manual', 'ocr')
               AND status IN ('searchable_suggestion', 'uncertain_idea', 'hidden')",
            params![ga, gu, ca, cu],
        )?;

        for img_id in affected_images {
            sync_image_fts(conn, img_id)?;
        }
        Ok(changed)
    })();

    match res {
        Ok(n) => {
            conn.execute_batch("COMMIT")?;
            Ok(n)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub images: Vec<ImageSummary>,
    pub semantic_active: bool,
    pub semantic_error: Option<String>,
    pub missing_embeddings: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueStats {
    pub untagged: i64,
    pub pending: i64,
    pub processing: i64,
    pub done: i64,
    pub error: i64,
}

pub fn open_db(db_path: &Path) -> Result<Connection> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(db_path)
        .with_context(|| format!("Failed to open SQLite database: {}", db_path.display()))?;
    schema::init_schema(&conn)?;
    Ok(conn)
}

pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>> {
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
    .map_err(Into::into)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn normalize_tag_name(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    if trimmed.is_empty() {
        return String::new();
    }

    let alnum_count = trimmed.chars().filter(|c| c.is_alphanumeric()).count();
    let is_word_tag = alnum_count >= 4
        && !trimmed
            .chars()
            .any(|c| matches!(c, ';' | '<' | '>' | '^' | '=' | '~'));

    let mut out = String::with_capacity(trimmed.len());
    let mut prev_underscore = false;

    for ch in trimmed.chars() {
        if ch.is_alphanumeric()
            || matches!(
                ch,
                '(' | ')' | ':' | ';' | '<' | '>' | '^' | '=' | '+' | '/' | '\'' | '!' | '?' | '~' | '@' | '.'
            )
        {
            out.push(ch);
            prev_underscore = false;
        } else if ch == '-' && !is_word_tag {
            out.push('-');
            prev_underscore = false;
        } else if ch == '_' && !is_word_tag {
            out.push('_');
        } else if (ch.is_whitespace() || ch == '_' || ch == '-') && !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }

    if is_word_tag {
        while out.ends_with('_') {
            out.pop();
        }
    }
    out
}

pub fn ensure_tag(conn: &Connection, name: &str, category: &str) -> Result<i64> {
    let clean = normalize_tag_name(name);
    if clean.is_empty() {
        anyhow::bail!("Normalized tag name cannot be empty");
    }
    conn.execute(
        "INSERT INTO tags (name, category) VALUES (?1, ?2)
         ON CONFLICT(name) DO UPDATE SET
            category = CASE
                WHEN tags.category = 'general' AND excluded.category != 'general'
                THEN excluded.category
                ELSE tags.category
            END",
        params![clean, category],
    )?;
    let id: i64 = conn.query_row("SELECT id FROM tags WHERE name = ?1", params![clean], |r| {
        r.get(0)
    })?;
    Ok(id)
}

/// Removes a confirmed manual tag, or unpromotes a confirmed AI/OCR tag back into its
/// natural confidence tier (`searchable_suggestion`, `uncertain_idea`, or `hidden`).
pub fn unpromote_or_remove_image_tag(
    conn: &Connection,
    image_id: i64,
    tag_id: i64,
) -> Result<()> {
    let existing: Option<(String, f64, String)> = conn
        .query_row(
            "SELECT it.source, it.confidence, t.category
             FROM image_tags it
             JOIN tags t ON t.id = it.tag_id
             WHERE it.image_id = ?1 AND it.tag_id = ?2",
            params![image_id, tag_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    if let Some((src, conf, category)) = existing {
        if src == "manual" {
            conn.execute(
                "DELETE FROM image_tags WHERE image_id = ?1 AND tag_id = ?2",
                params![image_id, tag_id],
            )?;
        } else {
            let restored_status = if src == "ocr" {
                "searchable_suggestion"
            } else {
                let thresholds = load_tag_thresholds(conn);
                classify_tag_status(&category, conf as f32, &thresholds)
            };
            conn.execute(
                "UPDATE image_tags SET status = ?3 WHERE image_id = ?1 AND tag_id = ?2",
                params![image_id, tag_id, restored_status],
            )?;
        }
        sync_image_fts(conn, image_id)?;
    }
    Ok(())
}

/// Expands a tag or filename for FTS5 indexing while ALWAYS keeping the original token intact.
/// Appends underscore-separated words and, for mixed digit+letter tokens like `1girl`, `2boys`,
/// or `4chan`, appends alphabetic runs of >= 3 chars (`1girl` -> `1girl girl`) without shattering
/// short identifiers like `2b`, `a2`, `3d`, or `mp5` into 1-2 character noise tokens.
pub fn expand_fts_tokens(raw: &str) -> String {
    let space_sep = raw.replace('_', " ");
    let mut extras: Vec<String> = Vec::new();

    for word in space_sep.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        let has_digit = word.chars().any(|c| c.is_ascii_digit());
        let has_alpha = word.chars().any(|c| c.is_alphabetic());
        if !(has_digit && has_alpha) {
            continue;
        }

        let mut alpha_run = String::new();
        for ch in word.chars() {
            if ch.is_alphabetic() {
                alpha_run.push(ch);
            } else {
                if alpha_run.chars().count() >= 3 && alpha_run != word {
                    extras.push(std::mem::take(&mut alpha_run));
                } else {
                    alpha_run.clear();
                }
            }
        }
        if alpha_run.chars().count() >= 3 && alpha_run != word {
            extras.push(alpha_run);
        }
    }

    if extras.is_empty() {
        if space_sep == raw {
            raw.to_string()
        } else {
            format!("{raw} {space_sep}")
        }
    } else if space_sep == raw {
        format!("{raw} {}", extras.join(" "))
    } else {
        format!("{raw} {space_sep} {}", extras.join(" "))
    }
}

pub fn sync_image_fts(conn: &Connection, image_id: i64) -> Result<()> {
    conn.execute("DELETE FROM images_fts WHERE rowid = ?1", params![image_id])?;

    let row: Option<(String, String, String)> = conn
        .query_row(
            "SELECT file_name, notes, ocr_full_text FROM images WHERE id = ?1",
            params![image_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let Some((file_name, notes, ocr_full_text)) = row else {
        return Ok(());
    };

    let mut confirmed = Vec::new();
    let mut searchable = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT t.name, it.status
             FROM image_tags it
             JOIN tags t ON t.id = it.tag_id
             WHERE it.image_id = ?1 AND it.status IN ('confirmed', 'searchable_suggestion')",
        )?;
        let rows = stmt.query_map(params![image_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for item in rows {
            let (tname, status) = item?;
            // Keep original token + space-separated words + >=3-char digit-split words (e.g. `1girl` -> `1girl girl`, `2b` -> `2b`)
            let expanded = expand_fts_tokens(&tname);
            if status == "confirmed" {
                confirmed.push(expanded);
            } else {
                searchable.push(expanded);
            }
        }
    }

    let file_tokens = expand_fts_tokens(&file_name);
    conn.execute(
        "INSERT INTO images_fts (rowid, file_name, notes, ocr_full_text, confirmed_tags, searchable_tags)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            image_id,
            file_tokens,
            notes,
            ocr_full_text,
            confirmed.join(" "),
            searchable.join(" ")
        ],
    )?;

    Ok(())
}

pub fn resolve_thumbnail_path(stored: &str, thumb_dir: &Path) -> String {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(fname) = trimmed.rsplit(['/', '\\']).next().filter(|s| !s.is_empty()) {
        let candidate = thumb_dir.join(fname);
        if candidate.is_file() || !Path::new(trimmed).is_file() {
            return candidate.to_string_lossy().to_string();
        }
    }
    trimmed.to_string()
}

pub fn list_folders(conn: &Connection) -> Result<Vec<FolderRecord>> {
    let mut stmt = conn.prepare(
        "SELECT f.id, f.path, f.auto_tag, f.auto_rename, f.rename_template, f.enabled,
                (SELECT COUNT(*) FROM images i WHERE i.folder_id = f.id) as cnt
         FROM folders f
         ORDER BY f.id ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(FolderRecord {
            id: r.get(0)?,
            path: r.get(1)?,
            auto_tag: r.get::<_, i64>(2)? != 0,
            auto_rename: r.get::<_, i64>(3)? != 0,
            rename_template: r.get(4)?,
            enabled: r.get::<_, i64>(5)? != 0,
            image_count: r.get(6)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
}

pub fn get_queue_stats(conn: &Connection) -> Result<QueueStats> {
    let mut stats = QueueStats::default();
    let mut stmt = conn.prepare("SELECT tag_status, COUNT(*) FROM images GROUP BY tag_status")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    for row in rows {
        let (st, cnt) = row?;
        match st.as_str() {
            "untagged" => stats.untagged = cnt,
            "pending" => stats.pending = cnt,
            "processing" => stats.processing = cnt,
            "done" => stats.done = cnt,
            "error" => stats.error = cnt,
            _ => {}
        }
    }
    Ok(stats)
}

pub fn get_image_detail(conn: &Connection, image_id: i64) -> Result<Option<ImageDetail>> {
    let base = conn
        .query_row(
            "SELECT id, folder_id, file_path, file_name, original_name, sha256,
                    width, height, file_size, thumbnail_path, dominant_colors,
                    rating, notes, creator, source_name, source_url, ocr_full_text,
                    tag_status, tag_error
             FROM images WHERE id = ?1",
            params![image_id],
            |r| {
                let colors_json: String = r.get(10)?;
                let dominant_colors: Vec<String> =
                    serde_json::from_str(&colors_json).unwrap_or_default();
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                    dominant_colors,
                    r.get::<_, String>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, String>(13)?,
                    r.get::<_, String>(14)?,
                    r.get::<_, String>(15)?,
                    r.get::<_, String>(16)?,
                    r.get::<_, String>(17)?,
                    r.get::<_, String>(18)?,
                ))
            },
        )
        .optional()?;

    let Some(b) = base else {
        return Ok(None);
    };

    let mut confirmed_tags = Vec::new();
    let mut searchable_suggestions = Vec::new();
    let mut uncertain_ideas = Vec::new();

    {
        let mut stmt = conn.prepare(
            "SELECT t.id, t.name, t.category, it.status, it.source, it.confidence
             FROM image_tags it
             JOIN tags t ON t.id = it.tag_id
             WHERE it.image_id = ?1 AND it.status != 'dismissed'
             ORDER BY it.confidence DESC, t.name ASC",
        )?;
        let rows = stmt.query_map(params![image_id], |r| {
            Ok(TagEntry {
                id: r.get(0)?,
                name: r.get(1)?,
                category: r.get(2)?,
                status: r.get(3)?,
                source: r.get(4)?,
                confidence: r.get::<_, f64>(5)? as f32,
            })
        })?;
        for row in rows {
            let entry = row?;
            match entry.status.as_str() {
                "confirmed" => confirmed_tags.push(entry),
                "searchable_suggestion" => searchable_suggestions.push(entry),
                "uncertain_idea" => uncertain_ideas.push(entry),
                _ => {}
            }
        }
    }

    let mut ocr_blocks = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, text, confidence, bbox_json FROM ocr_blocks WHERE image_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![image_id], |r| {
            let bbox_str: String = r.get(3)?;
            let bbox: Vec<[f32; 2]> = serde_json::from_str(&bbox_str).unwrap_or_default();
            Ok(OcrBlockRecord {
                id: r.get(0)?,
                text: r.get(1)?,
                confidence: r.get::<_, f64>(2)? as f32,
                bbox,
            })
        })?;
        for row in rows {
            ocr_blocks.push(row?);
        }
    }

    let last_rename = conn
        .query_row(
            "SELECT id, batch_id, image_id, old_path, new_path, undone, renamed_at
             FROM rename_history
             WHERE image_id = ?1 AND undone = 0
             ORDER BY id DESC LIMIT 1",
            params![image_id],
            |r| {
                Ok(RenameHistoryItem {
                    id: r.get(0)?,
                    batch_id: r.get(1)?,
                    image_id: r.get(2)?,
                    old_path: r.get(3)?,
                    new_path: r.get(4)?,
                    undone: r.get::<_, i64>(5)? != 0,
                    renamed_at: r.get(6)?,
                })
            },
        )
        .optional()?;

    Ok(Some(ImageDetail {
        id: b.0,
        folder_id: b.1,
        file_path: b.2,
        file_name: b.3,
        original_name: b.4,
        sha256: b.5,
        width: b.6,
        height: b.7,
        file_size: b.8,
        thumbnail_path: b.9,
        dominant_colors: b.10,
        rating: b.11,
        notes: b.12,
        creator: b.13,
        source_name: b.14,
        source_url: b.15,
        ocr_full_text: b.16,
        tag_status: b.17,
        tag_error: b.18,
        confirmed_tags,
        searchable_suggestions,
        uncertain_ideas,
        ocr_blocks,
        last_rename,
    }))
}

pub fn prune_orphan_tags(conn: &Connection) -> Result<usize> {
    let deleted = conn.execute(
        "DELETE FROM tags
         WHERE NOT EXISTS (
             SELECT 1 FROM image_tags it
             JOIN images i ON i.id = it.image_id
             WHERE it.tag_id = tags.id
         )",
        [],
    )?;
    Ok(deleted)
}

fn escape_like_literal(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub fn list_top_tags(conn: &Connection, prefix: Option<&str>, limit: usize) -> Result<Vec<TagCount>> {
    let mut out = Vec::new();
    if let Some(p) = prefix.filter(|s| !s.trim().is_empty()) {
        let clean = normalize_tag_name(p);
        let escaped = escape_like_literal(&clean);
        let substr_pattern = format!("%{escaped}%");
        let prefix_pattern = format!("{escaped}%");
        let word_boundary_pattern = format!("%\\_{escaped}%");
        let digit_prefix_glob = format!("[0-9]*{clean}*");
        let mut stmt = conn.prepare(
            "SELECT t.name, t.category, COUNT(it.image_id) as cnt
             FROM tags t
             JOIN image_tags it ON it.tag_id = t.id AND it.status IN ('confirmed', 'searchable_suggestion')
             JOIN images i ON i.id = it.image_id
             WHERE t.name LIKE ?1 ESCAPE '\\'
             GROUP BY t.id
             HAVING cnt > 0
             ORDER BY
                 CASE
                     WHEN t.name = ?2 THEN 0
                     WHEN t.name LIKE ?3 ESCAPE '\\' OR t.name GLOB ?5 THEN 1
                     WHEN t.name LIKE ?4 ESCAPE '\\' THEN 2
                     ELSE 3
                 END ASC,
                 cnt DESC,
                 t.name ASC
             LIMIT ?6",
        )?;
        let rows = stmt.query_map(
            params![
                substr_pattern,
                clean,
                prefix_pattern,
                word_boundary_pattern,
                digit_prefix_glob,
                limit as i64
            ],
            |r| {
                Ok(TagCount {
                    name: r.get(0)?,
                    category: r.get(1)?,
                    count: r.get(2)?,
                })
            },
        )?;
        for r in rows {
            out.push(r?);
        }
    } else {
        let mut stmt = conn.prepare(
            "SELECT t.name, t.category, COUNT(it.image_id) as cnt
             FROM tags t
             JOIN image_tags it ON it.tag_id = t.id AND it.status IN ('confirmed', 'searchable_suggestion')
             JOIN images i ON i.id = it.image_id
             GROUP BY t.id
             HAVING cnt > 0
             ORDER BY cnt DESC, t.name ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(TagCount {
                name: r.get(0)?,
                category: r.get(1)?,
                count: r.get(2)?,
            })
        })?;
        for r in rows {
            out.push(r?);
        }
    }
    Ok(out)
}

pub fn list_smart_views(conn: &Connection) -> Result<Vec<SmartView>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, icon, query_json, sort_order FROM smart_views ORDER BY sort_order ASC, id ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(SmartView {
            id: r.get(0)?,
            name: r.get(1)?,
            icon: r.get(2)?,
            query_json: r.get(3)?,
            sort_order: r.get(4)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
}

fn split_fts_alnum_subtokens(tok: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    for ch in tok.chars() {
        if ch.is_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

fn is_emoticon_or_symbol_query_token(raw_tok: &str, alnum_parts: &[String]) -> bool {
    if alnum_parts.is_empty() {
        return true;
    }
    let alnum_count: usize = alnum_parts.iter().map(|s| s.chars().count()).sum();
    let has_emoticon_punct = raw_tok
        .chars()
        .any(|c| matches!(c, ':' | ';' | '<' | '>' | '^' | '=' | '~' | '?' | '!' | '+'));
    alnum_count <= 2 && has_emoticon_punct
}

#[derive(Default)]
struct ParsedSearchQuery {
    excluded_tags: Vec<String>,
    symbol_tags: Vec<String>,
    ocr_substrings: Vec<String>,
    ocr_phrases: Vec<String>,
    text_phrases: Vec<String>,
    has_unmatchable_token: bool,
}

fn parse_search_query(raw_query: &str) -> ParsedSearchQuery {
    let mut parsed = ParsedSearchQuery::default();

    for raw_tok in raw_query.split_whitespace() {
        if let Some(neg) = raw_tok.strip_prefix('-') {
            if neg.is_empty() {
                continue;
            }
            let clean = normalize_tag_name(neg);
            if !clean.is_empty() {
                parsed.excluded_tags.push(clean);
            }
        } else if let Some(ocr_part) = raw_tok.strip_prefix("ocr:") {
            if ocr_part.is_empty() {
                continue;
            }
            let parts = split_fts_alnum_subtokens(ocr_part);
            if !parts.is_empty() {
                parsed.ocr_phrases.push(parts.join(" "));
            } else {
                parsed.ocr_substrings.push(ocr_part.to_lowercase());
            }
        } else {
            let parts = split_fts_alnum_subtokens(raw_tok);
            if is_emoticon_or_symbol_query_token(raw_tok, &parts) {
                let sym = normalize_tag_name(raw_tok);
                if !sym.is_empty() {
                    parsed.symbol_tags.push(sym);
                } else {
                    parsed.has_unmatchable_token = true;
                }
            } else {
                parsed.text_phrases.push(parts.join(" "));
            }
        }
    }

    parsed
}

fn build_structural_filter_sql(
    params_in: &SearchParams,
    excluded_tags: &[String],
    symbol_tags: &[String],
    ocr_substrings: &[String],
) -> (String, Vec<rusqlite::types::Value>) {
    let mut filter_where = String::from(" WHERE 1=1");
    let mut sql_params: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(fid) = params_in.folder_id {
        filter_where.push_str(" AND folder_id = ?");
        sql_params.push(fid.into());
    }
    if params_in.hide_nsfw {
        filter_where.push_str(" AND rating IN ('general', 'sensitive')");
    } else if let Some(ref rating) = params_in.rating {
        if rating == "nsfw" {
            filter_where.push_str(" AND rating IN ('questionable', 'explicit')");
        } else if !rating.is_empty() && rating != "all" {
            filter_where.push_str(" AND rating = ?");
            sql_params.push(rating.clone().into());
        }
    }
    if let Some(has_ocr) = params_in.has_ocr {
        if has_ocr {
            filter_where.push_str(" AND ocr_full_text != ''");
        } else {
            filter_where.push_str(" AND ocr_full_text = ''");
        }
    }
    if let Some(ref st) = params_in.tag_status {
        if !st.is_empty() && st != "all" {
            filter_where.push_str(" AND tag_status = ?");
            sql_params.push(st.clone().into());
        }
    }
    for req_tag in &params_in.required_tags {
        let clean = normalize_tag_name(req_tag);
        if !clean.is_empty() {
            filter_where.push_str(
                " AND EXISTS (
                    SELECT 1 FROM image_tags it
                    JOIN tags t ON t.id = it.tag_id
                    WHERE it.image_id = images.id
                      AND it.status IN ('confirmed', 'searchable_suggestion')
                      AND t.name = ?
                )",
            );
            sql_params.push(clean.into());
        }
    }
    for ex_tag in excluded_tags {
        filter_where.push_str(
            " AND NOT EXISTS (
                SELECT 1 FROM image_tags it
                JOIN tags t ON t.id = it.tag_id
                WHERE it.image_id = images.id
                  AND it.status IN ('confirmed', 'searchable_suggestion')
                  AND t.name = ?
            )",
        );
        sql_params.push(ex_tag.clone().into());
    }
    for sym_tag in symbol_tags {
        filter_where.push_str(
            " AND (
                EXISTS (
                    SELECT 1 FROM image_tags it
                    JOIN tags t ON t.id = it.tag_id
                    WHERE it.image_id = images.id
                      AND it.status IN ('confirmed', 'searchable_suggestion')
                      AND t.name = ?
                )
                OR INSTR(LOWER(notes), ?) > 0
                OR INSTR(LOWER(ocr_full_text), ?) > 0
            )",
        );
        sql_params.push(sym_tag.clone().into());
        sql_params.push(sym_tag.clone().into());
        sql_params.push(sym_tag.clone().into());
    }
    for ocr_sub in ocr_substrings {
        filter_where.push_str(" AND INSTR(LOWER(ocr_full_text), ?) > 0");
        sql_params.push(ocr_sub.clone().into());
    }

    (filter_where, sql_params)
}

pub fn matching_filter_image_ids(
    conn: &Connection,
    params_in: &SearchParams,
) -> Result<HashSet<i64>> {
    let parsed = parse_search_query(&params_in.query);
    let (filter_where, sql_params) = build_structural_filter_sql(
        params_in,
        &parsed.excluded_tags,
        &parsed.symbol_tags,
        &parsed.ocr_substrings,
    );
    let sql = format!("SELECT id FROM images{filter_where}");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(sql_params.iter()), |r| {
        r.get::<_, i64>(0)
    })?;
    Ok(rows.flatten().collect())
}

fn query_fts_phrase_ids(conn: &Connection, match_expr: &str) -> HashSet<i64> {
    let Ok(mut stmt) = conn.prepare("SELECT rowid FROM images_fts WHERE images_fts MATCH ?1")
    else {
        return HashSet::new();
    };
    let Ok(rows) = stmt.query_map(params![match_expr], |r| r.get::<_, i64>(0)) else {
        return HashSet::new();
    };
    rows.flatten().collect()
}

fn query_compound_substring_ids(conn: &Connection, term_lower: &str) -> Result<HashSet<i64>> {
    let pattern = format!("%{}%", escape_like_literal(term_lower));
    let mut stmt = conn.prepare(
        "SELECT DISTINCT it.image_id
         FROM tags t
         JOIN image_tags it ON it.tag_id = t.id
         WHERE it.status IN ('confirmed', 'searchable_suggestion')
           AND t.name LIKE ?1 ESCAPE '\\'
         UNION
         SELECT id FROM images
         WHERE LOWER(file_name) LIKE ?1 ESCAPE '\\'",
    )?;
    let rows = stmt.query_map(params![pattern], |r| r.get::<_, i64>(0))?;
    Ok(rows.flatten().collect())
}

pub fn search_images(
    conn: &Connection,
    params_in: &SearchParams,
    semantic_scores: Option<&[(i64, f32)]>,
) -> Result<Vec<ImageSummary>> {
    let limit = params_in.limit.unwrap_or(5000).min(25000);
    let use_semantic = semantic_scores.is_some();
    let parsed = parse_search_query(&params_in.query);

    if !use_semantic
        && parsed.has_unmatchable_token
        && parsed.text_phrases.is_empty()
        && parsed.ocr_phrases.is_empty()
        && parsed.symbol_tags.is_empty()
        && parsed.ocr_substrings.is_empty()
    {
        return Ok(Vec::new());
    }

    // 1. Fetch FTS5 BM25 ranked matches + compound tag/filename substring fallback (for >=4-char roots like `girl` -> `1girl`, `catgirl`)
    let mut fts_ranks: HashMap<i64, usize> = HashMap::new();
    let mut compound_fallback_ids: HashSet<i64> = HashSet::new();
    let has_lexical_query = !parsed.text_phrases.is_empty() || !parsed.ocr_phrases.is_empty();

    if has_lexical_query {
        let mut fts_clauses = Vec::new();
        for phrase in &parsed.ocr_phrases {
            fts_clauses.push(format!("ocr_full_text : \"{phrase}\"*"));
        }
        for phrase in &parsed.text_phrases {
            fts_clauses.push(format!("\"{phrase}\"*"));
        }
        let match_expr = fts_clauses.join(" AND ");
        let mut stmt = conn.prepare(
            "SELECT rowid FROM images_fts WHERE images_fts MATCH ?1 ORDER BY bm25(images_fts)",
        )?;
        if let Ok(rows) = stmt.query_map(params![match_expr], |r| r.get::<_, i64>(0)) {
            for (rank, r) in rows.flatten().enumerate() {
                fts_ranks.insert(r, rank);
            }
        }

        let has_compound_candidate = parsed
            .text_phrases
            .iter()
            .any(|p| !p.contains(' ') && p.chars().count() >= 4);

        if has_compound_candidate {
            let mut combined_opt: Option<HashSet<i64>> = None;

            for ocr_p in &parsed.ocr_phrases {
                let expr = format!("ocr_full_text : \"{ocr_p}\"*");
                let hits = query_fts_phrase_ids(conn, &expr);
                combined_opt = Some(match combined_opt {
                    None => hits,
                    Some(prev) => prev.intersection(&hits).copied().collect(),
                });
            }

            for txt_p in &parsed.text_phrases {
                let expr = format!("\"{txt_p}\"*");
                let mut hits = query_fts_phrase_ids(conn, &expr);
                if !txt_p.contains(' ') && txt_p.chars().count() >= 4 {
                    if let Ok(sub_hits) = query_compound_substring_ids(conn, &txt_p.to_lowercase())
                    {
                        hits.extend(sub_hits);
                    }
                }
                combined_opt = Some(match combined_opt {
                    None => hits,
                    Some(prev) => prev.intersection(&hits).copied().collect(),
                });
            }

            if let Some(all_compound_hits) = combined_opt {
                for id in all_compound_hits {
                    if !fts_ranks.contains_key(&id) {
                        compound_fallback_ids.insert(id);
                    }
                }
            }
        }
    }

    // 2. Map semantic scores
    let mut sem_map: HashMap<i64, (usize, f32)> = HashMap::new();
    if let Some(sem_list) = semantic_scores {
        for (rank, &(img_id, score)) in sem_list.iter().enumerate() {
            sem_map.insert(img_id, (rank, score));
        }
    }

    // 3. Load candidate images matching structural filters (+ exact symbol/emoticon constraints)
    let (filter_where, sql_params) = build_structural_filter_sql(
        params_in,
        &parsed.excluded_tags,
        &parsed.symbol_tags,
        &parsed.ocr_substrings,
    );

    let sql = format!(
        "SELECT id, folder_id, file_path, file_name, thumbnail_path, width, height, file_size,
                rating, tag_status, dominant_colors, (ocr_full_text != '') as has_ocr
         FROM images{filter_where} ORDER BY id DESC"
    );

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(sql_params.iter()), |r| {
        let colors_str: String = r.get(10)?;
        let dominant_colors: Vec<String> = serde_json::from_str(&colors_str).unwrap_or_default();
        Ok(ImageSummary {
            id: r.get(0)?,
            folder_id: r.get(1)?,
            file_path: r.get(2)?,
            file_name: r.get(3)?,
            thumbnail_path: r.get(4)?,
            width: r.get(5)?,
            height: r.get(6)?,
            file_size: r.get(7)?,
            rating: r.get(8)?,
            tag_status: r.get(9)?,
            dominant_colors,
            has_ocr: r.get::<_, i64>(11)? != 0,
            top_tags: Vec::new(),
            score: None,
        })
    })?;

    let mut candidates = Vec::new();
    let use_semantic = semantic_scores.is_some();

    for row in rows {
        let mut item = row?;
        if use_semantic {
            let fts_hit = fts_ranks.get(&item.id).copied();
            let sub_hit = compound_fallback_ids.contains(&item.id);
            let sem_hit = sem_map.get(&item.id).copied();

            if fts_hit.is_none() && !sub_hit && sem_hit.is_none() {
                continue;
            }

            let score = match (sem_hit, fts_hit, sub_hit) {
                (Some((_, sim)), Some(_), _) => sim + 0.04,
                (Some((_, sim)), None, true) => sim + 0.025,
                (Some((_, sim)), None, false) => sim,
                (None, Some(r), _) => 0.02 / (1.0 + (r as f32) * 0.05),
                (None, None, true) => 0.008,
                (None, None, false) => continue,
            };
            item.score = Some(score);
        } else if has_lexical_query {
            if let Some(rank) = fts_ranks.get(&item.id).copied() {
                item.score = Some(1.0 / (60.0 + rank as f32));
            } else if compound_fallback_ids.contains(&item.id) {
                item.score = Some(1.0 / 1200.0);
            } else {
                continue;
            }
        }

        candidates.push(item);
    }

    if has_lexical_query || use_semantic {
        candidates.sort_by(|a, b| {
            b.score
                .unwrap_or(0.0)
                .total_cmp(&a.score.unwrap_or(0.0))
        });
    }

    if candidates.len() > limit {
        candidates.truncate(limit);
    }

    Ok(candidates)
}

pub fn count_missing_embeddings(
    conn: &Connection,
    params_in: &SearchParams,
    active_model_id: &str,
) -> Result<i64> {
    let mut filter_where = String::from(
        " WHERE NOT EXISTS (SELECT 1 FROM image_embeddings ie WHERE ie.image_id = images.id AND ie.model_id = ?)",
    );
    let mut sql_params: Vec<rusqlite::types::Value> = vec![active_model_id.to_string().into()];

    if let Some(fid) = params_in.folder_id {
        filter_where.push_str(" AND folder_id = ?");
        sql_params.push(fid.into());
    }
    if params_in.hide_nsfw {
        filter_where.push_str(" AND rating IN ('general', 'sensitive')");
    } else if let Some(ref rating) = params_in.rating {
        if rating == "nsfw" {
            filter_where.push_str(" AND rating IN ('questionable', 'explicit')");
        } else if !rating.is_empty() && rating != "all" {
            filter_where.push_str(" AND rating = ?");
            sql_params.push(rating.clone().into());
        }
    }
    if let Some(has_ocr) = params_in.has_ocr {
        if has_ocr {
            filter_where.push_str(" AND ocr_full_text != ''");
        } else {
            filter_where.push_str(" AND ocr_full_text = ''");
        }
    }
    if let Some(ref st) = params_in.tag_status {
        if !st.is_empty() && st != "all" {
            filter_where.push_str(" AND tag_status = ?");
            sql_params.push(st.clone().into());
        }
    }
    for req_tag in &params_in.required_tags {
        let clean = normalize_tag_name(req_tag);
        if !clean.is_empty() {
            filter_where.push_str(
                " AND EXISTS (
                    SELECT 1 FROM image_tags it
                    JOIN tags t ON t.id = it.tag_id
                    WHERE it.image_id = images.id
                      AND it.status IN ('confirmed', 'searchable_suggestion')
                      AND t.name = ?
                )",
            );
            sql_params.push(clean.into());
        }
    }

    let sql = format!("SELECT COUNT(*) FROM images{filter_where}");
    let count: i64 = conn.query_row(
        &sql,
        rusqlite::params_from_iter(sql_params.iter()),
        |r| r.get(0),
    )?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::vector_index::VectorIndex;

    #[test]
    fn test_fts5_tag_lifecycle_and_diacritics() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;

        conn.execute(
            "INSERT INTO folders (path) VALUES ('C:\\Test')",
            [],
        )?;
        let folder_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO images (folder_id, file_path, file_name, original_name, sha256, notes, ocr_full_text)
             VALUES (?1, 'C:\\Test\\1.png', '1.png', '1.png', 'abc123', 'Süßes Katzenmädchen', 'lustiger meme spruch')",
            params![folder_id],
        )?;
        let img_id = conn.last_insert_rowid();

        let t1 = ensure_tag(&conn, "1girl", "general")?;
        let t2 = ensure_tag(&conn, "animal_ears", "general")?;
        let t3 = ensure_tag(&conn, "uncertain_hat", "general")?;

        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (?1, ?2, 'confirmed', 'manual', 1.0)",
            params![img_id, t1],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (?1, ?2, 'searchable_suggestion', 'caformer', 0.82)",
            params![img_id, t2],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence) VALUES (?1, ?2, 'uncertain_idea', 'caformer', 0.21)",
            params![img_id, t3],
        )?;

        sync_image_fts(&conn, img_id)?;

        // Searchable suggestion IS found
        let res = search_images(
            &conn,
            &SearchParams {
                query: "animal_ears".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(res.len(), 1);

        // Uncertain idea is NOT in search
        let res_uncertain = search_images(
            &conn,
            &SearchParams {
                query: "uncertain_hat".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(res_uncertain.len(), 0);

        // OCR search works
        let res_ocr = search_images(
            &conn,
            &SearchParams {
                query: "ocr:meme".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(res_ocr.len(), 1);

        // Dismissing animal_ears removes it cleanly from regular FTS5 without content='' errors
        conn.execute(
            "UPDATE image_tags SET status = 'dismissed' WHERE image_id = ?1 AND tag_id = ?2",
            params![img_id, t2],
        )?;
        sync_image_fts(&conn, img_id)?;

        let res_after_dismiss = search_images(
            &conn,
            &SearchParams {
                query: "animal_ears".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(res_after_dismiss.len(), 0);

        Ok(())
    }

    #[test]
    fn test_vector_index_cosine_search() {
        let mut idx = VectorIndex::new();
        idx.upsert(10, &[1.0, 0.0, 0.0, 0.0]);
        idx.upsert(20, &[0.7, 0.7, 0.0, 0.0]);
        idx.upsert(30, &[0.0, 0.0, 1.0, 0.0]);

        let hits = idx.search(&[0.95, 0.05, 0.0, 0.0], 2, 0.1);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, 10);
        assert_eq!(hits[1].0, 20);

        idx.remove(10);
        let hits2 = idx.search(&[1.0, 0.0, 0.0, 0.0], 5, 0.1);
        assert_eq!(hits2.len(), 1);
        assert_eq!(hits2[0].0, 20);
    }

    #[test]
    fn test_tag_thresholds_reclassify() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (path) VALUES ('C:\\Test')", [])?;
        let fid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO images (folder_id, file_path, file_name, original_name, sha256)
             VALUES (?1, 'C:\\Test\\1.png', '1.png', '1.png', 's1')",
            params![fid],
        )?;
        let img_id = conn.last_insert_rowid();

        let g_high = ensure_tag(&conn, "g_high", "general")?;
        let g_mid = ensure_tag(&conn, "g_mid", "general")?;
        let g_low = ensure_tag(&conn, "g_low", "general")?;
        let c_high = ensure_tag(&conn, "c_high", "character")?;
        let c_mid = ensure_tag(&conn, "c_mid", "character")?;
        let c_low = ensure_tag(&conn, "c_low", "character")?;
        let confirmed_t = ensure_tag(&conn, "locked_tag", "general")?;

        for (tid, conf, status) in [
            (g_high, 0.60, "uncertain_idea"),
            (g_mid, 0.30, "searchable_suggestion"),
            (g_low, 0.20, "searchable_suggestion"),
            (c_high, 0.80, "uncertain_idea"),
            (c_mid, 0.60, "searchable_suggestion"),
            (c_low, 0.40, "searchable_suggestion"),
            (confirmed_t, 0.18, "confirmed"),
        ] {
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (?1, ?2, ?3, 'caformer', ?4)",
                params![img_id, tid, status, conf],
            )?;
        }

        let defaults = TagThresholds::default();
        reclassify_auto_tags(&conn, &defaults)?;

        let status_of = |tid: i64| -> String {
            conn.query_row(
                "SELECT status FROM image_tags WHERE image_id = ?1 AND tag_id = ?2",
                params![img_id, tid],
                |r| r.get(0),
            )
            .unwrap()
        };

        assert_eq!(status_of(g_high), "searchable_suggestion");
        assert_eq!(status_of(g_mid), "uncertain_idea");
        assert_eq!(status_of(g_low), "hidden");
        assert_eq!(status_of(c_high), "searchable_suggestion");
        assert_eq!(status_of(c_mid), "uncertain_idea");
        assert_eq!(status_of(c_low), "hidden");
        assert_eq!(status_of(confirmed_t), "confirmed");

        let lowered = TagThresholds {
            general_active: 0.25,
            general_uncertain: 0.20,
            character_active: 0.75,
            character_uncertain: 0.50,
        };
        reclassify_auto_tags(&conn, &lowered)?;
        assert_eq!(status_of(g_mid), "searchable_suggestion");
        assert_eq!(status_of(g_low), "uncertain_idea");
        assert_eq!(status_of(confirmed_t), "confirmed");

        Ok(())
    }

    #[test]
    fn test_semantic_search_respects_folder_filter() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (path) VALUES ('C:\\F1')", [])?;
        let f1 = conn.last_insert_rowid();
        conn.execute("INSERT INTO folders (path) VALUES ('C:\\F2')", [])?;
        let f2 = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (1, ?1, 'C:\\F1\\a.png', 'a.png', 'a.png', 'h1')",
            params![f1],
        )?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (2, ?1, 'C:\\F1\\b.png', 'b.png', 'b.png', 'h2')",
            params![f1],
        )?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (3, ?1, 'C:\\F2\\c.png', 'c.png', 'c.png', 'h3')",
            params![f2],
        )?;

        let sem_scores = vec![(3, 0.99f32), (2, 0.85f32), (1, 0.42f32)];
        let res = search_images(
            &conn,
            &SearchParams {
                query: "girl with red scarf".into(),
                semantic: true,
                folder_id: Some(f1),
                ..Default::default()
            },
            Some(&sem_scores),
        )?;

        assert_eq!(res.len(), 2);
        assert_eq!(res[0].id, 2);
        assert_eq!(res[1].id, 1);
        Ok(())
    }

    #[test]
    fn test_removing_folder_clears_top_tags_and_orphans() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (path) VALUES ('C:\\Test')", [])?;
        let fid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256, tag_status)
             VALUES (1, ?1, 'C:\\Test\\1.png', '1.png', '1.png', 'sha1', 'done')",
            params![fid],
        )?;
        let t1 = ensure_tag(&conn, "1girl", "general")?;
        let t2 = ensure_tag(&conn, "solo", "general")?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'searchable_suggestion', 'caformer', 0.9)",
            params![t1],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'confirmed', 'manual', 1.0)",
            params![t2],
        )?;

        assert_eq!(list_top_tags(&conn, None, 80)?.len(), 2);
        assert_eq!(list_top_tags(&conn, Some("1g"), 80)?.len(), 1);

        conn.execute("DELETE FROM images_fts WHERE rowid = 1", [])?;
        conn.execute("DELETE FROM folders WHERE id = ?1", params![fid])?;
        prune_orphan_tags(&conn)?;

        assert!(list_top_tags(&conn, None, 80)?.is_empty());
        assert!(list_top_tags(&conn, Some("1g"), 80)?.is_empty());
        assert_eq!(get_queue_stats(&conn)?.done, 0);
        Ok(())
    }

    #[test]
    fn test_portable_marker_and_relocated_thumbnail_resolution() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(crate::detect_portable_data_dir_from(tmp.path()).is_none());

        std::fs::write(tmp.path().join("portable.txt"), b"").unwrap();
        let data_dir = crate::detect_portable_data_dir_from(tmp.path()).unwrap();
        assert_eq!(data_dir, tmp.path().join("data"));

        let new_thumbs = data_dir.join("thumbnails");
        std::fs::create_dir_all(&new_thumbs).unwrap();
        let expected_thumb = new_thumbs.join("abcdef0123456789abcdef01_640.webp");
        std::fs::write(&expected_thumb, b"RIFF....WEBP").unwrap();

        let old_stored = r"D:\OldPortableDrive\TagAll\data\thumbnails\abcdef0123456789abcdef01_640.webp";
        let resolved = resolve_thumbnail_path(old_stored, &new_thumbs);
        assert_eq!(std::path::PathBuf::from(resolved), expected_thumb);
    }

    #[test]
    fn test_emoticon_tags_preserved_and_category_upgraded() -> Result<()> {
        assert_eq!(normalize_tag_name(":d"), ":d");
        assert_eq!(normalize_tag_name(";d"), ";d");
        assert_eq!(normalize_tag_name("^_^"), "^_^");
        assert_eq!(normalize_tag_name(">_<"), ">_<");
        assert_eq!(normalize_tag_name("o-o"), "o-o");
        assert_eq!(normalize_tag_name("Long-Hair"), "long_hair");
        assert_eq!(
            normalize_tag_name("fern_(sousou_no_frieren)"),
            "fern_(sousou_no_frieren)"
        );

        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        let id1 = ensure_tag(&conn, "beatrix_(granblue_fantasy)", "general")?;
        let id2 = ensure_tag(&conn, "beatrix_(granblue_fantasy)", "character")?;
        assert_eq!(id1, id2);
        let cat: String =
            conn.query_row("SELECT category FROM tags WHERE id = ?1", params![id1], |r| {
                r.get(0)
            })?;
        assert_eq!(cat, "character");
        Ok(())
    }

    #[test]
    fn test_tag_alias_merge_and_blacklist_rules() -> Result<()> {
        let mut conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (path) VALUES ('C:\\Shots')", [])?;
        let fid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256, tag_status)
             VALUES (1, ?1, 'C:\\Shots\\1.png', '1.png', '1.png', 'h1', 'done')",
            params![fid],
        )?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256, tag_status)
             VALUES (2, ?1, 'C:\\Shots\\2.png', '2.png', '2.png', 'h2', 'done')",
            params![fid],
        )?;

        let fake_id = ensure_tag(&conn, "fake_screenshot", "meta")?;
        let real_id = ensure_tag(&conn, "screenshot", "general")?;
        let junk_id = ensure_tag(&conn, "commentary_request", "meta")?;

        // Image 1 has both fake_screenshot (0.88 searchable) and screenshot (0.31 uncertain) + commentary_request
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'searchable_suggestion', 'caformer', 0.88)",
            params![fake_id],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'uncertain_idea', 'siglip2', 0.31)",
            params![real_id],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'searchable_suggestion', 'caformer', 0.92)",
            params![junk_id],
        )?;

        // Image 2 only has fake_screenshot
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (2, ?1, 'searchable_suggestion', 'caformer', 0.79)",
            params![fake_id],
        )?;

        let rules = TagRules::default();
        let stats = apply_tag_rules_to_db(&mut conn, &rules)?;
        assert_eq!(stats.merged_usages, 2);
        assert_eq!(stats.blacklisted_removed, 1);

        let top = list_top_tags(&conn, None, 20)?;
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].name, "screenshot");
        assert_eq!(top[0].count, 2);
        Ok(())
    }

    #[test]
    fn test_multi_model_embeddings_isolation() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (path) VALUES ('C:\\Test')", [])?;
        let fid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (1, ?1, 'C:\\Test\\1.png', '1.png', '1.png', 'h1')",
            params![fid],
        )?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (2, ?1, 'C:\\Test\\2.png', '2.png', '2.png', 'h2')",
            params![fid],
        )?;

        let b_768 = crate::db::vector_index::encode_f32_blob(&vec![0.5f32; 768]);
        let b_1152 = crate::db::vector_index::encode_f32_blob(&vec![0.5f32; 1152]);

        // Image 1 & 2 indexed with siglip2_base, only Image 1 indexed with siglip2_so400m
        conn.execute(
            "INSERT INTO image_embeddings (image_id, model_id, dim, vector) VALUES (1, 'siglip2_base', 768, ?1)",
            params![b_768],
        )?;
        conn.execute(
            "INSERT INTO image_embeddings (image_id, model_id, dim, vector) VALUES (2, 'siglip2_base', 768, ?1)",
            params![b_768],
        )?;
        conn.execute(
            "INSERT INTO image_embeddings (image_id, model_id, dim, vector) VALUES (1, 'siglip2_so400m', 1152, ?1)",
            params![b_1152],
        )?;

        let mut idx = VectorIndex::new();
        assert_eq!(idx.load_from_conn(&conn, "siglip2_base")?, 2);
        assert_eq!(idx.get_vector(1).unwrap().len(), 768);

        assert_eq!(idx.load_from_conn(&conn, "siglip2_so400m")?, 1);
        assert_eq!(idx.get_vector(1).unwrap().len(), 1152);
        assert!(idx.get_vector(2).is_none());

        assert_eq!(
            count_missing_embeddings(&conn, &SearchParams::default(), "siglip2_base")?,
            0
        );
        assert_eq!(
            count_missing_embeddings(&conn, &SearchParams::default(), "siglip2_so400m")?,
            1
        );
        assert_eq!(
            count_missing_embeddings(&conn, &SearchParams::default(), "siglip2_giant")?,
            2
        );
        Ok(())
    }

    #[test]
    fn test_legacy_corrupted_98pct_uncertain_tag_repaired() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (id, path) VALUES (1, 'C:\\Cats')", [])?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (595, 1, 'C:\\Cats\\cat.png', 'cat.png', 'cat.png', 'h595')",
            [],
        )?;

        let cat_id = ensure_tag(&conn, "cat", "general")?;
        // Reproduce exact historical pre-v0.1.3 row where SigLIP2 overwrote status='uncertain_idea' onto 98.2% CAFormer tag
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (595, ?1, 'uncertain_idea', 'caformer', 0.982)",
            params![cat_id],
        )?;

        let thresholds = TagThresholds::default();
        let changed = reclassify_auto_tags(&conn, &thresholds)?;
        assert_eq!(changed, 1);

        let st: String = conn.query_row(
            "SELECT status FROM image_tags WHERE image_id = 595 AND tag_id = ?1",
            params![cat_id],
            |r| r.get(0),
        )?;
        assert_eq!(st, "searchable_suggestion");

        // Second run must be a 0-change no-op
        assert_eq!(reclassify_auto_tags(&conn, &thresholds)?, 0);
        Ok(())
    }

    #[test]
    fn test_search_separators_emoticons_and_unmatchable_symbols() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (id, path) VALUES (1, 'C:\\Test')", [])?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256, ocr_full_text)
             VALUES (1, 1, 'C:\\Test\\spidey.png', 'spidey.png', 'spidey.png', 'h1', '2026-12-28')",
            [],
        )?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (2, 1, 'C:\\Test\\emote.png', 'emote.png', 'emote.png', 'h2')",
            [],
        )?;

        let t_spidey = ensure_tag(&conn, "spider_man", "character")?;
        let t_rezero = ensure_tag(&conn, "re:zero", "copyright")?;
        let t_emote = ensure_tag(&conn, ">_<", "general")?;
        let t_smile = ensure_tag(&conn, ":d", "general")?;

        for tid in [t_spidey, t_rezero] {
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (1, ?1, 'confirmed', 'manual', 1.0)",
                params![tid],
            )?;
        }
        for tid in [t_emote, t_smile] {
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (2, ?1, 'confirmed', 'manual', 1.0)",
                params![tid],
            )?;
        }
        sync_image_fts(&conn, 1)?;
        sync_image_fts(&conn, 2)?;

        // Hyphenated, colon, and dated OCR queries must split cleanly to match FTS5 tokens
        for q in ["spider-man", "re:zero", "ocr:2026-12"] {
            let hits = search_images(
                &conn,
                &SearchParams {
                    query: q.into(),
                    ..Default::default()
                },
                None,
            )?;
            assert_eq!(hits.len(), 1, "expected 1 hit for query {q}");
            assert_eq!(hits[0].id, 1);
        }

        // Emoticon queries must match ONLY tagged image #2, never return the whole library
        for q in [">_<", ":d"] {
            let hits = search_images(
                &conn,
                &SearchParams {
                    query: q.into(),
                    ..Default::default()
                },
                None,
            )?;
            assert_eq!(hits.len(), 1, "expected 1 hit for emoticon query {q}");
            assert_eq!(hits[0].id, 2);
        }

        // Unmatchable pure-symbol query must return 0 results, not all images
        let empty_hits = search_images(
            &conn,
            &SearchParams {
                query: "###".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(empty_hits.len(), 0);
        Ok(())
    }

    #[test]
    fn test_digit_prefixed_and_compound_tags_keep_2b_intact_and_find_1girl_catgirl() -> Result<()> {
        assert_eq!(expand_fts_tokens("1girl"), "1girl girl");
        assert_eq!(expand_fts_tokens("2girls"), "2girls girls");
        assert_eq!(expand_fts_tokens("1boy"), "1boy boy");
        assert_eq!(expand_fts_tokens("2b"), "2b");
        assert_eq!(expand_fts_tokens("a2"), "a2");
        assert_eq!(expand_fts_tokens("3d"), "3d");
        assert_eq!(
            expand_fts_tokens("4chan_screenshot"),
            "4chan_screenshot 4chan screenshot chan"
        );

        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (id, path) VALUES (1, 'C:\\Test')", [])?;

        for (id, fname) in [
            (1, "img1.png"),
            (2, "img2.png"),
            (3, "img3.png"),
            (4, "nier_art.png"),
            (5, "yorha_unit.png"),
        ] {
            conn.execute(
                "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
                 VALUES (?1, 1, ?2, ?3, ?3, ?4)",
                params![id, format!("C:\\Test\\{fname}"), fname, format!("h{id}")],
            )?;
        }

        let t_1girl = ensure_tag(&conn, "1girl", "general")?;
        let t_catgirl = ensure_tag(&conn, "catgirl", "general")?;
        let t_1boy = ensure_tag(&conn, "1boy", "general")?;
        let t_2b = ensure_tag(&conn, "2b", "character")?;
        let t_a2 = ensure_tag(&conn, "a2", "character")?;
        let t_3d = ensure_tag(&conn, "3d", "general")?;
        let t_smile = ensure_tag(&conn, "smile", "general")?;

        for (img_id, tid) in [
            (1, t_1girl),
            (1, t_smile),
            (2, t_catgirl),
            (2, t_smile),
            (3, t_1boy),
            (3, t_smile),
            (4, t_2b),
            (5, t_a2),
            (5, t_3d),
        ] {
            conn.execute(
                "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
                 VALUES (?1, ?2, 'searchable_suggestion', 'caformer', 0.92)",
                params![img_id, tid],
            )?;
        }
        for id in 1..=5 {
            sync_image_fts(&conn, id)?;
        }

        // Searching "girl" must find BOTH `1girl` (img 1) and `catgirl` (img 2)
        let girl_hits = search_images(
            &conn,
            &SearchParams {
                query: "girl".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(girl_hits.len(), 2);

        // Multi-term "girl smile" must find img 1 (`1girl` + `smile`) and img 2 (`catgirl` + `smile`), NOT img 3 (`1boy` + `smile`)
        let girl_smile_hits = search_images(
            &conn,
            &SearchParams {
                query: "girl smile".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(girl_smile_hits.len(), 2);

        // Searching "boy" must find `1boy` (img 3)
        let boy_hits = search_images(
            &conn,
            &SearchParams {
                query: "boy".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(boy_hits.len(), 1);
        assert_eq!(boy_hits[0].id, 3);

        // Searching "2b", "a2", and "3d" must find their exact images, while single-char queries
        // ("b", "2", "d") must NEVER match split trailing fragments of `2b` (`b`), `a2` (`2`), or `3d` (`d`).
        let hits_2b = search_images(
            &conn,
            &SearchParams {
                query: "2b".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(hits_2b.len(), 1);
        assert_eq!(hits_2b[0].id, 4);

        let hits_a2 = search_images(
            &conn,
            &SearchParams {
                query: "a2".into(),
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(hits_a2.len(), 1);
        assert_eq!(hits_a2[0].id, 5);

        let hits_b = search_images(
            &conn,
            &SearchParams {
                query: "b".into(),
                ..Default::default()
            },
            None,
        )?;
        assert!(
            hits_b.iter().all(|h| h.id != 4),
            "query 'b' must not match '2b'"
        );

        let hits_2 = search_images(
            &conn,
            &SearchParams {
                query: "2".into(),
                ..Default::default()
            },
            None,
        )?;
        assert!(
            hits_2.iter().all(|h| h.id != 5),
            "query '2' must not match 'a2'"
        );

        let hits_d = search_images(
            &conn,
            &SearchParams {
                query: "d".into(),
                ..Default::default()
            },
            None,
        )?;
        assert!(
            hits_d.iter().all(|h| h.id != 5),
            "query 'd' must not match '3d'"
        );

        // Autocomplete for "girl" must suggest `1girl` and `catgirl`
        let auto = list_top_tags(&conn, Some("girl"), 10)?;
        let auto_names: Vec<&str> = auto.iter().map(|t| t.name.as_str()).collect();
        assert!(auto_names.contains(&"1girl"));
        assert!(auto_names.contains(&"catgirl"));

        Ok(())
    }

    #[test]
    fn test_unpromote_restores_uncertain_and_suggestion_tags_to_original_columns() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        schema::init_schema(&conn)?;
        conn.execute("INSERT INTO folders (id, path) VALUES (1, 'C:\\Test')", [])?;
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (1, 1, 'C:\\Test\\art.png', 'art.png', 'art.png', 'hash1')",
            [],
        )?;

        let t_uncertain = ensure_tag(&conn, "animal_ears", "general")?;
        let t_suggest = ensure_tag(&conn, "1girl", "general")?;
        let t_manual = ensure_tag(&conn, "favorite", "general")?;

        // Insert AI tags in their original tiers + 1 manual tag
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'uncertain_idea', 'pixai_v1', 0.34)",
            params![t_uncertain],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'searchable_suggestion', 'pixai_v1', 0.82)",
            params![t_suggest],
        )?;
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'confirmed', 'manual', 1.0)",
            params![t_manual],
        )?;
        sync_image_fts(&conn, 1)?;

        // Promote both AI tags to confirmed
        conn.execute(
            "UPDATE image_tags SET status = 'confirmed' WHERE image_id = 1 AND tag_id IN (?1, ?2)",
            params![t_uncertain, t_suggest],
        )?;
        sync_image_fts(&conn, 1)?;

        let promoted = get_image_detail(&conn, 1)?.expect("detail");
        assert_eq!(promoted.confirmed_tags.len(), 3);
        assert!(promoted.uncertain_ideas.is_empty());
        assert!(promoted.searchable_suggestions.is_empty());

        // Unpromote both AI tags and remove the manual tag
        unpromote_or_remove_image_tag(&conn, 1, t_uncertain)?;
        unpromote_or_remove_image_tag(&conn, 1, t_suggest)?;
        unpromote_or_remove_image_tag(&conn, 1, t_manual)?;

        let restored = get_image_detail(&conn, 1)?.expect("detail");
        assert!(
            restored.confirmed_tags.is_empty(),
            "manual tag deleted and AI tags unpromoted"
        );
        assert_eq!(restored.uncertain_ideas.len(), 1);
        assert_eq!(restored.uncertain_ideas[0].name, "animal_ears");
        assert!((restored.uncertain_ideas[0].confidence - 0.34).abs() < 1e-4);

        assert_eq!(restored.searchable_suggestions.len(), 1);
        assert_eq!(restored.searchable_suggestions[0].name, "1girl");
        assert!((restored.searchable_suggestions[0].confidence - 0.82).abs() < 1e-4);

        Ok(())
    }
}
