use anyhow::Result;
use rusqlite::Connection;

pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;

        CREATE TABLE IF NOT EXISTS app_settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS folders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL UNIQUE,
            auto_tag INTEGER NOT NULL DEFAULT 0,
            auto_rename INTEGER NOT NULL DEFAULT 0,
            rename_template TEXT NOT NULL DEFAULT '{id}_{tags}',
            enabled INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS images (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
            file_path TEXT NOT NULL UNIQUE,
            file_name TEXT NOT NULL,
            original_name TEXT NOT NULL,
            sha256 TEXT NOT NULL,
            width INTEGER NOT NULL DEFAULT 0,
            height INTEGER NOT NULL DEFAULT 0,
            file_size INTEGER NOT NULL DEFAULT 0,
            thumbnail_path TEXT NOT NULL DEFAULT '',
            dominant_colors TEXT NOT NULL DEFAULT '[]',
            rating TEXT NOT NULL DEFAULT 'general',
            notes TEXT NOT NULL DEFAULT '',
            creator TEXT NOT NULL DEFAULT '',
            source_name TEXT NOT NULL DEFAULT '',
            source_url TEXT NOT NULL DEFAULT '',
            ocr_full_text TEXT NOT NULL DEFAULT '',
            tagger_model_id TEXT NOT NULL DEFAULT '',
            tag_status TEXT NOT NULL DEFAULT 'untagged',
            tag_error TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            tagged_at TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_images_folder ON images(folder_id);
        CREATE INDEX IF NOT EXISTS idx_images_sha256 ON images(sha256);
        CREATE INDEX IF NOT EXISTS idx_images_status ON images(tag_status);
        CREATE INDEX IF NOT EXISTS idx_images_rating ON images(rating);

        CREATE TABLE IF NOT EXISTS tags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            category TEXT NOT NULL DEFAULT 'general'
        );

        CREATE INDEX IF NOT EXISTS idx_tags_name ON tags(name);

        CREATE TABLE IF NOT EXISTS image_tags (
            image_id INTEGER NOT NULL REFERENCES images(id) ON DELETE CASCADE,
            tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
            status TEXT NOT NULL,
            source TEXT NOT NULL,
            confidence REAL NOT NULL DEFAULT 1.0,
            PRIMARY KEY (image_id, tag_id)
        );

        CREATE INDEX IF NOT EXISTS idx_image_tags_tag_status ON image_tags(tag_id, status);
        CREATE INDEX IF NOT EXISTS idx_image_tags_image_status ON image_tags(image_id, status);

        CREATE TABLE IF NOT EXISTS ocr_blocks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            image_id INTEGER NOT NULL REFERENCES images(id) ON DELETE CASCADE,
            text TEXT NOT NULL,
            confidence REAL NOT NULL,
            bbox_json TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_ocr_blocks_image ON ocr_blocks(image_id);

        CREATE TABLE IF NOT EXISTS image_embeddings (
            image_id INTEGER NOT NULL REFERENCES images(id) ON DELETE CASCADE,
            model_id TEXT NOT NULL DEFAULT 'siglip2_base',
            dim INTEGER NOT NULL,
            vector BLOB NOT NULL,
            PRIMARY KEY (image_id, model_id)
        );

        CREATE TABLE IF NOT EXISTS rename_history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            batch_id TEXT NOT NULL,
            image_id INTEGER NOT NULL REFERENCES images(id) ON DELETE CASCADE,
            old_path TEXT NOT NULL,
            new_path TEXT NOT NULL,
            undone INTEGER NOT NULL DEFAULT 0,
            renamed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );

        CREATE INDEX IF NOT EXISTS idx_rename_history_batch ON rename_history(batch_id);
        CREATE INDEX IF NOT EXISTS idx_rename_history_image ON rename_history(image_id);

        CREATE TABLE IF NOT EXISTS smart_views (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            icon TEXT NOT NULL DEFAULT 'bookmark',
            query_json TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS images_fts USING fts5(
            file_name,
            notes,
            ocr_full_text,
            confirmed_tags,
            searchable_tags,
            tokenize = 'unicode61 remove_diacritics 2'
        );
        "#,
    )?;

    // Seed default smart views on first initialization
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM smart_views", [], |r| r.get(0))?;
    if count == 0 {
        let defaults = [
            (
                "Memes & Text (OCR)",
                "file-text",
                r#"{"query":"","semantic":false,"hasOcr":true}"#,
                1,
            ),
            (
                "NSFW / Explicit",
                "flame",
                r#"{"query":"","semantic":false,"rating":"nsfw"}"#,
                2,
            ),
            (
                "Untagged",
                "clock",
                r#"{"query":"","semantic":false,"tagStatus":"untagged"}"#,
                3,
            ),
        ];
        for (name, icon, qjson, order) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO smart_views (name, icon, query_json, sort_order) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![name, icon, qjson, order],
            )?;
        }
    }

    // One-time migration: turn off auto_tag on existing folders & stop unrequested pending queue items
    let migrated: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'manual_tagging_default_v2'",
            [],
            |r| r.get(0),
        )
        .ok();
    if migrated.is_none() {
        conn.execute("UPDATE folders SET auto_tag = 0", [])?;
        conn.execute(
            "UPDATE images SET tag_status = 'untagged' WHERE tag_status IN ('pending', 'processing') AND tagged_at IS NULL",
            [],
        )?;
        conn.execute(
            "UPDATE smart_views SET name = 'Ungetaggt', query_json = '{\"query\":\"\",\"semantic\":false,\"tagStatus\":\"untagged\"}' WHERE name = 'Warteschlange (Ungetaggt)'",
            [],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('manual_tagging_default_v2', '1')",
            [],
        )?;
    }

    // One-time migration: rename built-in German smart views to English
    let sv_migrated: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'smart_views_en_v1'",
            [],
            |r| r.get(0),
        )
        .ok();
    if sv_migrated.is_none() {
        conn.execute(
            "UPDATE smart_views SET name = 'Untagged', query_json = '{\"query\":\"\",\"semantic\":false,\"tagStatus\":\"untagged\"}' WHERE name IN ('Ungetaggt', 'Warteschlange (Ungetaggt)')",
            [],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('smart_views_en_v1', '1')",
            [],
        )?;
    }

    // One-time migration: upgrade single-model image_embeddings(image_id PK) to multi-model (image_id, model_id) PK
    let has_model_col: bool = {
        let mut stmt = conn.prepare("PRAGMA table_info(image_embeddings)")?;
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .flatten()
            .collect();
        cols.iter().any(|c| c == "model_id")
    };
    if !has_model_col {
        conn.execute_batch(
            r#"
            DROP TABLE IF EXISTS image_embeddings_legacy;
            ALTER TABLE image_embeddings RENAME TO image_embeddings_legacy;
            CREATE TABLE image_embeddings (
                image_id INTEGER NOT NULL REFERENCES images(id) ON DELETE CASCADE,
                model_id TEXT NOT NULL DEFAULT 'siglip2_base',
                dim INTEGER NOT NULL,
                vector BLOB NOT NULL,
                PRIMARY KEY (image_id, model_id)
            );
            INSERT INTO image_embeddings (image_id, model_id, dim, vector)
            SELECT image_id, 'siglip2_base', dim, vector FROM image_embeddings_legacy;
            DROP TABLE image_embeddings_legacy;
            "#,
        )?;
    }

    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_image_embeddings_model ON image_embeddings(model_id);",
    )?;

    // One-time migration: track which Booru/Art Tagger model produced each image's active tagger tags
    let has_tagger_model_col: bool = {
        let mut stmt = conn.prepare("PRAGMA table_info(images)")?;
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .flatten()
            .collect();
        cols.iter().any(|c| c == "tagger_model_id")
    };
    if !has_tagger_model_col {
        conn.execute_batch(
            r#"
            ALTER TABLE images ADD COLUMN tagger_model_id TEXT NOT NULL DEFAULT '';
            UPDATE images
            SET tagger_model_id = 'caformer_b36'
            WHERE tagger_model_id = ''
              AND EXISTS (
                  SELECT 1 FROM image_tags it
                  WHERE it.image_id = images.id AND it.source = 'caformer'
              );
            "#,
        )?;
    }

    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_images_tagger_model ON images(tagger_model_id);",
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legacy_v012_image_embeddings_migration() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        // Simulate existing v0.1.2 database where image_embeddings had NO model_id column
        conn.execute_batch(
            r#"
            CREATE TABLE folders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                auto_tag INTEGER NOT NULL DEFAULT 0,
                auto_rename INTEGER NOT NULL DEFAULT 0,
                rename_template TEXT NOT NULL DEFAULT '{id}_{tags}',
                enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE images (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                file_path TEXT NOT NULL UNIQUE,
                file_name TEXT NOT NULL,
                original_name TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                rating TEXT NOT NULL DEFAULT 'general',
                tag_status TEXT NOT NULL DEFAULT 'untagged',
                tagged_at TEXT
            );
            CREATE TABLE image_embeddings (
                image_id INTEGER PRIMARY KEY REFERENCES images(id) ON DELETE CASCADE,
                dim INTEGER NOT NULL,
                vector BLOB NOT NULL
            );
            INSERT INTO folders (id, path) VALUES (1, 'C:\Existing');
            INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
            VALUES (42, 1, 'C:\Existing\meme.png', 'meme.png', 'meme.png', 'abc');
            INSERT INTO image_embeddings (image_id, dim, vector) VALUES (42, 768, X'0000003F');
            "#,
        )?;

        // Must upgrade cleanly without "no such column: model_id" and remain idempotent
        init_schema(&conn)?;
        init_schema(&conn)?;

        let (mid, dim): (String, i64) = conn.query_row(
            "SELECT model_id, dim FROM image_embeddings WHERE image_id = 42",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!(mid, "siglip2_base");
        assert_eq!(dim, 768);

        let tagger_mid: String = conn.query_row(
            "SELECT tagger_model_id FROM images WHERE id = 42",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(tagger_mid, "");
        Ok(())
    }

    #[test]
    fn test_legacy_caformer_tagger_model_id_backfill() -> Result<()> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(
            r#"
            CREATE TABLE folders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                auto_tag INTEGER NOT NULL DEFAULT 0,
                auto_rename INTEGER NOT NULL DEFAULT 0,
                rename_template TEXT NOT NULL DEFAULT '{id}_{tags}',
                enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE images (
                id INTEGER PRIMARY KEY,
                folder_id INTEGER NOT NULL,
                file_path TEXT NOT NULL UNIQUE,
                file_name TEXT NOT NULL,
                original_name TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                rating TEXT NOT NULL DEFAULT 'general',
                tag_status TEXT NOT NULL DEFAULT 'done',
                tagged_at TEXT
            );
            CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, category TEXT NOT NULL DEFAULT 'general');
            CREATE TABLE image_tags (
                image_id INTEGER NOT NULL,
                tag_id INTEGER NOT NULL,
                status TEXT NOT NULL,
                source TEXT NOT NULL,
                confidence REAL NOT NULL DEFAULT 1.0,
                PRIMARY KEY (image_id, tag_id)
            );
            INSERT INTO folders (id, path) VALUES (1, 'C:\Art');
            INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256, tagged_at)
            VALUES (7, 1, 'C:\Art\a.png', 'a.png', 'a.png', 'h1', '2026-01-01');
            INSERT INTO tags (id, name, category) VALUES (1, '1girl', 'general');
            INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
            VALUES (7, 1, 'searchable_suggestion', 'caformer', 0.95);
            "#,
        )?;

        init_schema(&conn)?;
        let tagger_mid: String = conn.query_row(
            "SELECT tagger_model_id FROM images WHERE id = 7",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(tagger_mid, "caformer_b36");
        Ok(())
    }
}
