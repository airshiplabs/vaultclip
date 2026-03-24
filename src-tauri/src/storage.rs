use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
pub struct Clip {
    pub id: i64,
    pub content: String,
    pub content_hash: String,
    pub created_at: i64,
    pub pinned: bool,
}

pub struct Storage {
    conn: Connection,
}

fn hash_content(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

impl Storage {
    pub fn open(path: &str, raw_key: &[u8]) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(path)?;
        let pragma_key = format!("x'{}'", hex::encode(raw_key));
        conn.pragma_update(None, "key", &pragma_key)?;
        Self::create_schema(&conn)?;
        Ok(Storage { conn })
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        Self::create_schema(&conn)?;
        Ok(Storage { conn })
    }

    fn create_schema(conn: &Connection) -> Result<(), rusqlite::Error> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS clips (
                id           INTEGER PRIMARY KEY AUTOINCREMENT,
                content      TEXT NOT NULL,
                content_hash TEXT NOT NULL,
                created_at   INTEGER NOT NULL,
                pinned       INTEGER DEFAULT 0
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS clips_fts USING fts5(
                content,
                content='clips',
                content_rowid='id'
            );

            CREATE TRIGGER IF NOT EXISTS clips_ai AFTER INSERT ON clips BEGIN
                INSERT INTO clips_fts(rowid, content) VALUES (new.id, new.content);
            END;

            CREATE TRIGGER IF NOT EXISTS clips_ad AFTER DELETE ON clips BEGIN
                INSERT INTO clips_fts(clips_fts, rowid, content) VALUES ('delete', old.id, old.content);
            END;

            CREATE TRIGGER IF NOT EXISTS clips_au AFTER UPDATE ON clips BEGIN
                INSERT INTO clips_fts(clips_fts, rowid, content) VALUES ('delete', old.id, old.content);
                INSERT INTO clips_fts(rowid, content) VALUES (new.id, new.content);
            END;"
        )?;
        Ok(())
    }

    pub fn insert(&self, content: &str) -> Result<i64, rusqlite::Error> {
        let hash = hash_content(content);
        let now = now_unix_ms();

        let existing_id: Option<i64> = self.conn
            .query_row(
                "SELECT id FROM clips WHERE content_hash = ?1",
                params![hash],
                |row| row.get(0),
            )
            .optional()?;

        match existing_id {
            Some(id) => {
                self.conn.execute(
                    "UPDATE clips SET created_at = ?1 WHERE id = ?2",
                    params![now, id],
                )?;
                Ok(id)
            }
            None => {
                self.conn.execute(
                    "INSERT INTO clips (content, content_hash, created_at) VALUES (?1, ?2, ?3)",
                    params![content, hash, now],
                )?;
                Ok(self.conn.last_insert_rowid())
            }
        }
    }

    pub fn get_recent(&self, limit: usize) -> Result<Vec<Clip>, rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, content, content_hash, created_at, pinned FROM clips
             ORDER BY pinned DESC, created_at DESC
             LIMIT ?1"
        )?;

        let clips = stmt.query_map(params![limit as i64], |row| {
            Ok(Clip {
                id: row.get(0)?,
                content: row.get(1)?,
                content_hash: row.get(2)?,
                created_at: row.get(3)?,
                pinned: row.get::<_, i64>(4)? != 0,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

        Ok(clips)
    }

    pub fn search(&self, query: &str) -> Result<Vec<Clip>, rusqlite::Error> {
        // Add prefix wildcard so "fox" matches "foxes", etc.
        let fts_query: String = query
            .split_whitespace()
            .map(|term| format!("{}*", term))
            .collect::<Vec<_>>()
            .join(" ");

        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.content, c.content_hash, c.created_at, c.pinned
             FROM clips_fts f
             JOIN clips c ON c.id = f.rowid
             WHERE clips_fts MATCH ?1
             ORDER BY c.pinned DESC, c.created_at DESC
             LIMIT 100"
        )?;

        let clips = stmt.query_map(params![fts_query], |row| {
            Ok(Clip {
                id: row.get(0)?,
                content: row.get(1)?,
                content_hash: row.get(2)?,
                created_at: row.get(3)?,
                pinned: row.get::<_, i64>(4)? != 0,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

        Ok(clips)
    }

    pub fn toggle_pin(&self, id: i64) -> Result<bool, rusqlite::Error> {
        self.conn.execute(
            "UPDATE clips SET pinned = CASE WHEN pinned = 0 THEN 1 ELSE 0 END WHERE id = ?1",
            params![id],
        )?;

        let pinned: bool = self.conn.query_row(
            "SELECT pinned FROM clips WHERE id = ?1",
            params![id],
            |row| Ok(row.get::<_, i64>(0)? != 0),
        )?;

        Ok(pinned)
    }

    pub fn delete(&self, id: i64) -> Result<(), rusqlite::Error> {
        self.conn.execute("DELETE FROM clips WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn prune(&self, max_items: usize) -> Result<usize, rusqlite::Error> {
        let total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM clips",
            [],
            |row| row.get(0),
        )?;

        if total as usize <= max_items {
            return Ok(0);
        }

        let to_remove = total as usize - max_items;

        let removed = self.conn.execute(
            "DELETE FROM clips WHERE id IN (
                SELECT id FROM clips WHERE pinned = 0
                ORDER BY created_at ASC
                LIMIT ?1
            )",
            params![to_remove as i64],
        )?;

        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Storage {
        Storage::open_in_memory().unwrap()
    }

    #[test]
    fn test_insert_and_get_recent() {
        let db = setup();
        db.insert("hello world").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        db.insert("second clip").unwrap();

        let clips = db.get_recent(10).unwrap();
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].content, "second clip");
        assert_eq!(clips[1].content, "hello world");
    }

    #[test]
    fn test_deduplication_bumps_timestamp() {
        let db = setup();
        db.insert("duplicate").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        db.insert("other").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        db.insert("duplicate").unwrap();

        let clips = db.get_recent(10).unwrap();
        assert_eq!(clips.len(), 2, "duplicate should not create a new row");
        assert_eq!(clips[0].content, "duplicate", "bumped item should be first");
    }

    #[test]
    fn test_search_returns_matches() {
        let db = setup();
        db.insert("the quick brown fox").unwrap();
        db.insert("hello world").unwrap();
        db.insert("foxes are quick").unwrap();

        let results = db.search("fox").unwrap();
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn test_search_no_matches() {
        let db = setup();
        db.insert("hello world").unwrap();

        let results = db.search("zebra").unwrap();
        assert_eq!(results.len(), 0);
    }

    #[test]
    fn test_toggle_pin() {
        let db = setup();
        let id = db.insert("pin me").unwrap();

        let pinned = db.toggle_pin(id).unwrap();
        assert!(pinned, "first toggle should pin");

        let pinned = db.toggle_pin(id).unwrap();
        assert!(!pinned, "second toggle should unpin");
    }

    #[test]
    fn test_pinned_clips_appear_first() {
        let db = setup();
        db.insert("first").unwrap();
        let id = db.insert("second").unwrap();
        db.insert("third").unwrap();

        db.toggle_pin(id).unwrap();

        let clips = db.get_recent(10).unwrap();
        assert_eq!(clips[0].content, "second", "pinned clip must be first");
        assert!(clips[0].pinned);
    }

    #[test]
    fn test_delete() {
        let db = setup();
        let id = db.insert("delete me").unwrap();
        db.insert("keep me").unwrap();

        db.delete(id).unwrap();

        let clips = db.get_recent(10).unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].content, "keep me");
    }

    #[test]
    fn test_prune_removes_oldest_unpinned() {
        let db = setup();
        let id1 = db.insert("old").unwrap();
        db.insert("mid").unwrap();
        db.insert("new").unwrap();

        db.toggle_pin(id1).unwrap();

        let removed = db.prune(2).unwrap();
        assert_eq!(removed, 1, "should remove 1 item (3 total, max 2, but 1 is pinned)");

        let clips = db.get_recent(10).unwrap();
        assert_eq!(clips.len(), 2);
        let contents: Vec<&str> = clips.iter().map(|c| c.content.as_str()).collect();
        assert!(contents.contains(&"old"));
        assert!(contents.contains(&"new"));
    }

    #[test]
    fn test_prune_no_op_when_under_limit() {
        let db = setup();
        db.insert("one").unwrap();
        db.insert("two").unwrap();

        let removed = db.prune(500).unwrap();
        assert_eq!(removed, 0);
    }
}
