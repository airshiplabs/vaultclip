# VaultClip Tauri Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a Tauri v2 encrypted clipboard history manager with SQLCipher storage, macOS Keychain key management, and a minimal hotkey-triggered popup UI.

**Architecture:** Rust backend with three modules (keychain, storage, clipboard monitor) communicating through Tauri IPC to a vanilla HTML/CSS/JS frontend. SQLCipher encrypts all data at rest using a 256-bit key stored in macOS Keychain.

**Tech Stack:** Tauri v2, Rust, SQLCipher (via rusqlite), security-framework, arboard, vanilla HTML/CSS/JS

**Spec:** `docs/superpowers/specs/2026-03-24-tauri-clipboard-manager-design.md`

---

## File Map

```
vaultclip/
├── src-tauri/
│   ├── Cargo.toml                 # Rust dependencies and Tauri config
│   ├── build.rs                   # Tauri build script (generated)
│   ├── tauri.conf.json            # Tauri app config (window, permissions, plugins)
│   ├── capabilities/
│   │   └── default.json           # Tauri v2 capability permissions
│   └── src/
│       ├── main.rs                # App entry: init Tauri, register commands, start monitor
│       ├── keychain.rs            # Get/create 256-bit key from macOS Keychain
│       ├── storage.rs             # SQLCipher: schema, insert, query, dedup, prune, FTS
│       ├── clipboard.rs           # Poll system clipboard, detect changes, write to storage
│       └── commands.rs            # Tauri IPC command handlers (get, search, pin, delete, paste)
├── src/
│   ├── index.html                 # Single-page popup shell
│   ├── style.css                  # Minimal dark theme
│   └── main.js                    # List rendering, search, keyboard nav, IPC calls
├── docs/                          # Existing docs (preserved)
├── .beads/                        # Issue tracking (preserved)
└── CLAUDE.md                      # Existing (preserved)
```

---

## Task 1: Scaffold Tauri v2 Project

**Files:**
- Create: `src-tauri/Cargo.toml`
- Create: `src-tauri/build.rs`
- Create: `src-tauri/tauri.conf.json`
- Create: `src-tauri/capabilities/default.json`
- Create: `src-tauri/src/main.rs`
- Create: `src/index.html`

**Prerequisites:** Tauri CLI installed (`cargo install tauri-cli@^2`). Rust toolchain installed.

- [ ] **Step 1: Install Tauri CLI**

Run:
```bash
cargo install tauri-cli@^2
```

- [ ] **Step 2: Create `src-tauri/Cargo.toml`**

```toml
[package]
name = "vaultclip"
version = "0.1.0"
edition = "2021"

[dependencies]
tauri = { version = "2", features = ["tray-icon"] }
tauri-plugin-global-shortcut = "2"
rusqlite = { version = "0.32", features = ["bundled-sqlcipher"] }
security-framework = "3"
arboard = "3"
sha2 = "0.10"
hex = "0.4"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
getrandom = "0.2"
dirs = "5"

[build-dependencies]
tauri-build = { version = "2", features = [] }
```

- [ ] **Step 3: Create `src-tauri/build.rs`**

```rust
fn main() {
    tauri_build::build()
}
```

- [ ] **Step 4: Create `src-tauri/tauri.conf.json`**

```json
{
  "$schema": "https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-config-schema/schema.json",
  "productName": "VaultClip",
  "version": "0.1.0",
  "identifier": "com.vaultclip.app",
  "build": {
    "frontendDist": "../src",
    "withGlobalTauri": true
  },
  "app": {
    "windows": [
      {
        "label": "main",
        "title": "VaultClip",
        "width": 400,
        "height": 500,
        "resizable": false,
        "decorations": false,
        "visible": false,
        "center": true,
        "alwaysOnTop": true
      }
    ]
  },
  "plugins": {
    "global-shortcut": {}
  }
}
```

- [ ] **Step 5: Create `src-tauri/capabilities/default.json`**

```json
{
  "identifier": "default",
  "description": "Default capability for VaultClip",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "core:window:allow-show",
    "core:window:allow-hide",
    "core:window:allow-set-focus",
    "core:window:allow-center",
    "global-shortcut:default"
  ]
}
```

- [ ] **Step 6: Create `src-tauri/src/main.rs` (minimal shell)**

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .run(tauri::generate_context!())
        .expect("error while running VaultClip");
}
```

- [ ] **Step 7: Create `src/index.html` (minimal shell)**

```html
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>VaultClip</title>
</head>
<body>
  <h1>VaultClip</h1>
  <p>Shell loaded.</p>
</body>
</html>
```

- [ ] **Step 8: Verify the app builds and launches**

Run:
```bash
cargo tauri dev
```

Expected: A small borderless window appears showing "VaultClip / Shell loaded." Close it manually.

- [ ] **Step 9: Commit**

```bash
git add src-tauri/ src/
git commit -m "feat: scaffold Tauri v2 project with SQLCipher and global-shortcut deps"
```

---

## Task 2: Keychain Module

**Files:**
- Create: `src-tauri/src/keychain.rs`
- Modify: `src-tauri/src/main.rs` (add `mod keychain;`)

This module handles retrieving or generating the 256-bit encryption key from macOS Keychain.

- [ ] **Step 1: Write tests for keychain module**

Create `src-tauri/src/keychain.rs` with tests at the bottom:

```rust
use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

const SERVICE: &str = "com.vaultclip";
const ACCOUNT: &str = "db-key";

#[derive(Debug)]
pub enum KeychainError {
    AccessDenied(String),
    StoreFailed(String),
}

impl std::fmt::Display for KeychainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KeychainError::AccessDenied(msg) => write!(f, "Keychain access denied: {}", msg),
            KeychainError::StoreFailed(msg) => write!(f, "Keychain store failed: {}", msg),
        }
    }
}

impl std::error::Error for KeychainError {}

/// Internal helper that accepts custom service/account for testing.
pub fn get_or_create_key_with(service: &str, account: &str) -> Result<Vec<u8>, KeychainError> {
    todo!()
}

fn generate_and_store_key(service: &str, account: &str) -> Result<Vec<u8>, KeychainError> {
    todo!()
}

/// Retrieve the existing DB encryption key from Keychain, or generate and store a new one.
/// Returns the raw 32-byte key.
pub fn get_or_create_key() -> Result<Vec<u8>, KeychainError> {
    get_or_create_key_with(SERVICE, ACCOUNT)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use a test-specific service name to avoid polluting the real keychain entry
    const TEST_SERVICE: &str = "com.vaultclip.test";
    const TEST_ACCOUNT: &str = "db-key-test";

    fn cleanup_test_key() {
        let _ = delete_generic_password(TEST_SERVICE, TEST_ACCOUNT);
    }

    #[test]
    fn test_generates_32_byte_key_when_none_exists() {
        cleanup_test_key();
        let key = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        assert_eq!(key.len(), 32, "Key must be 256 bits (32 bytes)");
        cleanup_test_key();
    }

    #[test]
    fn test_returns_same_key_on_subsequent_calls() {
        cleanup_test_key();
        let key1 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        let key2 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        assert_eq!(key1, key2, "Must return the same key on repeated calls");
        cleanup_test_key();
    }

    #[test]
    fn test_generated_keys_are_random() {
        cleanup_test_key();
        let key1 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        cleanup_test_key();
        let key2 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        assert_ne!(key1, key2, "Separately generated keys must differ");
        cleanup_test_key();
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run:
```bash
cd src-tauri && cargo test --lib keychain -- --test-threads=1
```

Expected: FAIL with `todo!()` panics.

- [ ] **Step 3: Implement keychain module**

Replace the `todo!()` bodies:

```rust
pub fn get_or_create_key_with(service: &str, account: &str) -> Result<Vec<u8>, KeychainError> {
    match get_generic_password(service, account) {
        Ok(key_bytes) => {
            if key_bytes.len() == 32 {
                Ok(key_bytes.to_vec())
            } else {
                let _ = delete_generic_password(service, account);
                generate_and_store_key(service, account)
            }
        }
        Err(e) => {
            let err_str = e.to_string();
            if err_str.contains("item not found") || err_str.contains("errSecItemNotFound") {
                generate_and_store_key(service, account)
            } else {
                Err(KeychainError::AccessDenied(err_str))
            }
        }
    }
}

fn generate_and_store_key(service: &str, account: &str) -> Result<Vec<u8>, KeychainError> {
    let mut key = [0u8; 32];
    getrandom::getrandom(&mut key).map_err(|e| KeychainError::StoreFailed(e.to_string()))?;

    set_generic_password(service, account, &key)
        .map_err(|e| KeychainError::StoreFailed(e.to_string()))?;

    Ok(key.to_vec())
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run:
```bash
cd src-tauri && cargo test --lib keychain -- --test-threads=1
```

Expected: All 3 tests PASS. (`--test-threads=1` because tests share the Keychain.)

- [ ] **Step 5: Wire module into main.rs**

Add to the top of `src-tauri/src/main.rs`:

```rust
mod keychain;
```

- [ ] **Step 6: Verify full build**

Run:
```bash
cd src-tauri && cargo build
```

Expected: Compiles without errors.

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/keychain.rs src-tauri/src/main.rs
git commit -m "feat: add keychain module for encryption key management"
```

---

## Task 3: Storage Module

**Files:**
- Create: `src-tauri/src/storage.rs`
- Modify: `src-tauri/src/main.rs` (add `mod storage;`)

This module manages the SQLCipher database: schema creation, insert with dedup, query, search, pin, delete, and prune.

- [ ] **Step 1: Create storage module with Clip struct and tests**

Create `src-tauri/src/storage.rs`:

```rust
use rusqlite::{Connection, params, OptionalExtension};
use sha2::{Sha256, Digest};
use serde::Serialize;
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

impl Storage {
    pub fn open(path: &str, raw_key: &[u8]) -> Result<Self, rusqlite::Error> {
        todo!()
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        todo!()
    }

    fn create_schema(conn: &Connection) -> Result<(), rusqlite::Error> {
        todo!()
    }

    pub fn insert(&self, content: &str) -> Result<i64, rusqlite::Error> {
        todo!()
    }

    pub fn get_recent(&self, limit: usize) -> Result<Vec<Clip>, rusqlite::Error> {
        todo!()
    }

    pub fn search(&self, query: &str) -> Result<Vec<Clip>, rusqlite::Error> {
        todo!()
    }

    pub fn toggle_pin(&self, id: i64) -> Result<bool, rusqlite::Error> {
        todo!()
    }

    pub fn delete(&self, id: i64) -> Result<(), rusqlite::Error> {
        todo!()
    }

    pub fn prune(&self, max_items: usize) -> Result<usize, rusqlite::Error> {
        todo!()
    }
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
        db.insert("duplicate").unwrap(); // should bump, not duplicate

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
```

- [ ] **Step 2: Run tests to verify they fail**

Run:
```bash
cd src-tauri && cargo test --lib storage
```

Expected: FAIL with `todo!()` panics.

- [ ] **Step 3: Implement `open_in_memory`, `open`, and `create_schema`**

```rust
#[cfg(test)]
pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
    let conn = Connection::open_in_memory()?;
    Self::create_schema(&conn)?;
    Ok(Storage { conn })
}

pub fn open(path: &str, raw_key: &[u8]) -> Result<Self, rusqlite::Error> {
    let conn = Connection::open(path)?;
    let pragma_key = format!("x'{}'", hex::encode(raw_key));
    conn.pragma_update(None, "key", &pragma_key)?;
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
```

- [ ] **Step 4: Implement `insert` with deduplication**

```rust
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
```

- [ ] **Step 5: Implement `get_recent`**

```rust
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
```

- [ ] **Step 6: Implement `search`**

```rust
pub fn search(&self, query: &str) -> Result<Vec<Clip>, rusqlite::Error> {
    let mut stmt = self.conn.prepare(
        "SELECT c.id, c.content, c.content_hash, c.created_at, c.pinned
         FROM clips_fts f
         JOIN clips c ON c.id = f.rowid
         WHERE clips_fts MATCH ?1
         ORDER BY c.pinned DESC, c.created_at DESC
         LIMIT 100"
    )?;

    let clips = stmt.query_map(params![query], |row| {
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
```

- [ ] **Step 7: Implement `toggle_pin`, `delete`, `prune`**

```rust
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
```

- [ ] **Step 8: Run all storage tests**

Run:
```bash
cd src-tauri && cargo test --lib storage
```

Expected: All 8 tests PASS.

- [ ] **Step 9: Wire module into main.rs**

Add to `src-tauri/src/main.rs`:

```rust
mod storage;
```

- [ ] **Step 10: Commit**

```bash
git add src-tauri/src/storage.rs src-tauri/src/main.rs
git commit -m "feat: add storage module with SQLCipher, FTS5, dedup, and pruning"
```

---

## Task 4: Clipboard Monitor Module

**Files:**
- Create: `src-tauri/src/clipboard.rs`
- Modify: `src-tauri/src/main.rs` (add `mod clipboard;`)

This module polls the system clipboard every 500ms and writes new text content to storage.

- [ ] **Step 1: Create clipboard module with core logic and tests**

Create `src-tauri/src/clipboard.rs`:

```rust
use crate::storage::Storage;
use arboard::Clipboard;
use sha2::{Sha256, Digest};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::Emitter;

const POLL_INTERVAL_MS: u64 = 500;
const MAX_CONTENT_BYTES: usize = 1_000_000; // 1MB

/// Determine if clipboard content should be stored.
/// Returns None if skipped, Some(content) if it should be stored.
pub fn should_store(content: &str, last_hash: &str, self_paste_hash: &str) -> Option<String> {
    if content.trim().is_empty() {
        return None;
    }

    if content.len() > MAX_CONTENT_BYTES {
        return None;
    }

    let hash = hash_content(content);

    if hash == last_hash {
        return None;
    }

    if hash == self_paste_hash {
        return None;
    }

    Some(content.to_string())
}

pub fn hash_content(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

/// Start the clipboard polling loop. Runs in a background thread.
pub fn start_monitor(
    storage: Arc<Mutex<Storage>>,
    self_paste_hash: Arc<Mutex<String>>,
    app_handle: tauri::AppHandle,
) {
    std::thread::spawn(move || {
        let mut clipboard = match Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("Failed to access clipboard: {}", e);
                return;
            }
        };

        let mut last_hash = String::new();

        loop {
            if let Ok(text) = clipboard.get_text() {
                let current_self_hash = self_paste_hash.lock().unwrap().clone();
                if let Some(content) = should_store(&text, &last_hash, &current_self_hash) {
                    last_hash = hash_content(&content);
                    if let Ok(storage) = storage.lock() {
                        if let Ok(_id) = storage.insert(&content) {
                            let _ = storage.prune(500);
                            let _ = app_handle.emit("clip-added", ());
                        }
                    }
                } else {
                    // Update last_hash for non-empty non-oversized content we chose to skip
                    if !text.trim().is_empty() && text.len() <= MAX_CONTENT_BYTES {
                        last_hash = hash_content(&text);
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_store_normal_content() {
        let result = should_store("hello world", "", "");
        assert!(result.is_some());
        assert_eq!(result.unwrap(), "hello world");
    }

    #[test]
    fn test_skip_empty_content() {
        assert!(should_store("", "", "").is_none());
        assert!(should_store("   ", "", "").is_none());
        assert!(should_store("\n\t", "", "").is_none());
    }

    #[test]
    fn test_skip_oversized_content() {
        let big = "a".repeat(MAX_CONTENT_BYTES + 1);
        assert!(should_store(&big, "", "").is_none());
    }

    #[test]
    fn test_skip_duplicate_hash() {
        let content = "hello";
        let hash = hash_content(content);
        assert!(should_store(content, &hash, "").is_none());
    }

    #[test]
    fn test_skip_self_paste() {
        let content = "pasted by us";
        let hash = hash_content(content);
        assert!(should_store(content, "", &hash).is_none());
    }

    #[test]
    fn test_content_at_exact_limit_is_accepted() {
        let content = "a".repeat(MAX_CONTENT_BYTES);
        assert!(should_store(&content, "", "").is_some());
    }
}
```

- [ ] **Step 2: Run tests to verify they pass**

Run:
```bash
cd src-tauri && cargo test --lib clipboard
```

Expected: All 6 tests PASS.

- [ ] **Step 3: Wire module into main.rs**

Add to `src-tauri/src/main.rs`:

```rust
mod clipboard;
```

- [ ] **Step 4: Verify full build**

Run:
```bash
cd src-tauri && cargo build
```

Expected: Compiles without errors.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/clipboard.rs src-tauri/src/main.rs
git commit -m "feat: add clipboard monitor with polling, skip rules, and self-paste detection"
```

---

## Task 5: Tauri IPC Commands

**Files:**
- Create: `src-tauri/src/commands.rs`
- Modify: `src-tauri/src/main.rs` (register commands, wire up state)

This module defines the Tauri command handlers that the frontend calls via `invoke()`.

- [ ] **Step 1: Create commands module**

Create `src-tauri/src/commands.rs`:

```rust
use crate::clipboard;
use crate::storage::{Clip, Storage};
use std::sync::{Arc, Mutex};
use tauri::State;

pub struct AppState {
    pub storage: Arc<Mutex<Storage>>,
    pub self_paste_hash: Arc<Mutex<String>>,
}

#[tauri::command]
pub fn get_clips(state: State<'_, AppState>) -> Result<Vec<Clip>, String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    storage.get_recent(500).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn search_clips(state: State<'_, AppState>, query: String) -> Result<Vec<Clip>, String> {
    if query.trim().is_empty() {
        return get_clips(state);
    }
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    storage.search(&query).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn pin_clip(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    storage.toggle_pin(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_clip(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    storage.delete(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn paste_clip(state: State<'_, AppState>, id: i64) -> Result<String, String> {
    let storage = state.storage.lock().map_err(|e| e.to_string())?;
    let clips = storage.get_recent(500).map_err(|e| e.to_string())?;
    let clip = clips.iter().find(|c| c.id == id)
        .ok_or_else(|| "Clip not found".to_string())?;

    let content = clip.content.clone();

    // Write to system clipboard
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(&content).map_err(|e| e.to_string())?;

    // Update self-paste hash so the monitor skips this content
    let hash = clipboard::hash_content(&content);
    *state.self_paste_hash.lock().map_err(|e| e.to_string())? = hash;

    Ok(content)
}
```

- [ ] **Step 2: Wire everything together in main.rs**

Replace `src-tauri/src/main.rs` entirely:

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod commands;
mod keychain;
mod storage;

use commands::AppState;
use std::sync::{Arc, Mutex};
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

fn main() {
    let raw_key = keychain::get_or_create_key().unwrap_or_else(|e| {
        eprintln!("Keychain error: {}", e);
        panic!("Cannot access keychain: {}", e);
    });

    let app_data_dir = dirs::data_dir()
        .expect("Could not find app data directory")
        .join("com.vaultclip");

    std::fs::create_dir_all(&app_data_dir).expect("Failed to create data directory");

    let db_path = app_data_dir.join("clips.db");
    let db_path_str = db_path.to_str().expect("Invalid path");

    let db = storage::Storage::open(db_path_str, &raw_key).unwrap_or_else(|e| {
        eprintln!("Database error: {}", e);
        panic!("Cannot open database: {}", e);
    });

    let storage = Arc::new(Mutex::new(db));
    let self_paste_hash = Arc::new(Mutex::new(String::new()));

    let state = AppState {
        storage: Arc::clone(&storage),
        self_paste_hash: Arc::clone(&self_paste_hash),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_clips,
            commands::search_clips,
            commands::pin_clip,
            commands::delete_clip,
            commands::paste_clip,
        ])
        .setup(move |app| {
            let app_handle = app.handle().clone();

            // Start clipboard monitor
            clipboard::start_monitor(
                Arc::clone(&storage),
                Arc::clone(&self_paste_hash),
                app_handle.clone(),
            );

            // Register global shortcut: Cmd+Shift+V
            let shortcut: Shortcut = "CommandOrControl+Shift+V".parse().unwrap();
            app.global_shortcut().on_shortcut(shortcut, move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    if let Some(window) = _app.get_webview_window("main") {
                        if window.is_visible().unwrap_or(false) {
                            let _ = window.hide();
                        } else {
                            let _ = window.center();
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                }
            })?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running VaultClip");
}
```

- [ ] **Step 3: Verify full build**

Run:
```bash
cd src-tauri && cargo build
```

Expected: Compiles without errors.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/main.rs
git commit -m "feat: add Tauri IPC commands and wire up app state, hotkey, and clipboard monitor"
```

---

## Task 6: Frontend

**Files:**
- Modify: `src/index.html`
- Create: `src/style.css`
- Create: `src/main.js`

This task builds the minimal popup UI: clip list, search, keyboard navigation. All DOM manipulation uses safe methods (textContent, createElement) — no innerHTML.

- [ ] **Step 1: Create `src/style.css`**

```css
* {
    margin: 0;
    padding: 0;
    box-sizing: border-box;
}

body {
    font-family: -apple-system, BlinkMacSystemFont, "SF Mono", "Menlo", monospace;
    font-size: 13px;
    background: #1e1e1e;
    color: #d4d4d4;
    overflow: hidden;
    user-select: none;
    -webkit-user-select: none;
}

#search {
    width: 100%;
    padding: 10px 12px;
    border: none;
    border-bottom: 1px solid #333;
    background: #252526;
    color: #d4d4d4;
    font-family: inherit;
    font-size: 13px;
    outline: none;
}

#search::placeholder {
    color: #666;
}

#clip-list {
    list-style: none;
    overflow-y: auto;
    max-height: calc(100vh - 38px);
}

.section-header {
    padding: 6px 12px;
    font-size: 11px;
    color: #888;
    text-transform: uppercase;
    letter-spacing: 0.5px;
    background: #1e1e1e;
    border-bottom: 1px solid #2a2a2a;
}

.clip-item {
    padding: 8px 12px;
    border-bottom: 1px solid #2a2a2a;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}

.clip-item:hover {
    background: #2a2d2e;
}

.clip-item.selected {
    background: #094771;
    color: #fff;
}

.pin-indicator {
    color: #e8a317;
    margin-right: 4px;
}

#empty-state {
    padding: 40px 12px;
    text-align: center;
    color: #666;
}
```

- [ ] **Step 2: Create `src/main.js`**

All DOM manipulation uses safe methods — `textContent` and `createElement`. No `innerHTML`.

```javascript
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

let clips = [];
let selectedIndex = 0;

const searchInput = document.getElementById("search");
const clipList = document.getElementById("clip-list");
const emptyState = document.getElementById("empty-state");

async function loadClips() {
    const query = searchInput.value.trim();
    try {
        if (query) {
            clips = await invoke("search_clips", { query });
        } else {
            clips = await invoke("get_clips");
        }
    } catch (e) {
        console.error("Failed to load clips:", e);
        clips = [];
    }
    selectedIndex = 0;
    render();
}

function render() {
    // Clear list using safe DOM method
    while (clipList.firstChild) {
        clipList.removeChild(clipList.firstChild);
    }

    if (clips.length === 0) {
        emptyState.style.display = "block";
        emptyState.textContent = searchInput.value.trim()
            ? "No matches found."
            : "No clips yet. Copy something!";
        return;
    }

    emptyState.style.display = "none";

    const pinned = clips.filter(c => c.pinned);
    const recent = clips.filter(c => !c.pinned);

    let globalIndex = 0;

    if (pinned.length > 0) {
        clipList.appendChild(createSectionHeader("Pinned"));
        pinned.forEach(clip => {
            clipList.appendChild(createClipItem(clip, globalIndex));
            globalIndex++;
        });
    }

    if (recent.length > 0) {
        clipList.appendChild(createSectionHeader("Recent"));
        recent.forEach(clip => {
            clipList.appendChild(createClipItem(clip, globalIndex));
            globalIndex++;
        });
    }
}

function createSectionHeader(text) {
    const header = document.createElement("li");
    header.className = "section-header";
    header.textContent = text;
    return header;
}

function createClipItem(clip, index) {
    const li = document.createElement("li");
    li.className = "clip-item" + (index === selectedIndex ? " selected" : "");
    li.dataset.id = clip.id;
    li.dataset.index = index;

    if (clip.pinned) {
        const pinSpan = document.createElement("span");
        pinSpan.className = "pin-indicator";
        pinSpan.textContent = "*";
        li.appendChild(pinSpan);
    }

    const preview = clip.content.substring(0, 80).replace(/\n/g, " ");
    const textNode = document.createTextNode(preview);
    li.appendChild(textNode);

    li.addEventListener("click", () => pasteClip(clip.id));
    li.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        togglePin(clip.id);
    });

    return li;
}

async function pasteClip(id) {
    try {
        await invoke("paste_clip", { id });
        await getCurrentWindow().hide();
    } catch (e) {
        console.error("Failed to paste clip:", e);
    }
}

async function togglePin(id) {
    try {
        await invoke("pin_clip", { id });
        await loadClips();
    } catch (e) {
        console.error("Failed to toggle pin:", e);
    }
}

async function deleteClip(id) {
    try {
        await invoke("delete_clip", { id });
        await loadClips();
    } catch (e) {
        console.error("Failed to delete clip:", e);
    }
}

function getOrderedClips() {
    const pinned = clips.filter(c => c.pinned);
    const recent = clips.filter(c => !c.pinned);
    return [...pinned, ...recent];
}

// Keyboard navigation
document.addEventListener("keydown", (e) => {
    const ordered = getOrderedClips();

    if (e.key === "ArrowDown") {
        e.preventDefault();
        selectedIndex = Math.min(selectedIndex + 1, ordered.length - 1);
        render();
        scrollToSelected();
    } else if (e.key === "ArrowUp") {
        e.preventDefault();
        selectedIndex = Math.max(selectedIndex - 1, 0);
        render();
        scrollToSelected();
    } else if (e.key === "Enter") {
        e.preventDefault();
        if (ordered[selectedIndex]) {
            pasteClip(ordered[selectedIndex].id);
        }
    } else if (e.key === "Escape") {
        getCurrentWindow().hide();
    } else if (e.key === "Backspace" && !searchInput.value && ordered[selectedIndex]) {
        e.preventDefault();
        deleteClip(ordered[selectedIndex].id);
    } else if (e.key === "p" && e.metaKey) {
        e.preventDefault();
        if (ordered[selectedIndex]) {
            togglePin(ordered[selectedIndex].id);
        }
    }
});

function scrollToSelected() {
    const selected = document.querySelector(".clip-item.selected");
    if (selected) {
        selected.scrollIntoView({ block: "nearest" });
    }
}

// Search with debounce
let searchTimeout;
searchInput.addEventListener("input", () => {
    clearTimeout(searchTimeout);
    searchTimeout = setTimeout(loadClips, 150);
});

// Re-focus search when window becomes visible
getCurrentWindow().onFocusChanged(({ payload: focused }) => {
    if (focused) {
        searchInput.value = "";
        searchInput.focus();
        loadClips();
    }
});

// Listen for new clips from the monitor
listen("clip-added", () => {
    if (!searchInput.value.trim()) {
        loadClips();
    }
});

// Initial load
loadClips();
```

- [ ] **Step 3: Update `src/index.html`**

```html
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>VaultClip</title>
  <link rel="stylesheet" href="style.css">
</head>
<body>
  <input type="text" id="search" placeholder="Search clips..." autofocus>
  <ul id="clip-list"></ul>
  <div id="empty-state">No clips yet. Copy something!</div>
  <script src="main.js" type="module"></script>
</body>
</html>
```

- [ ] **Step 4: Test the full app**

Run:
```bash
cargo tauri dev
```

Manual verification:
1. Window appears when pressing `Cmd+Shift+V`
2. Copy some text in another app — it appears in the list
3. Click a clip — it copies to clipboard and window hides
4. Right-click a clip — it gets pinned (asterisk appears)
5. Type in search — list filters
6. Arrow keys navigate, Enter pastes
7. Delete key removes selected clip
8. Escape hides window

- [ ] **Step 5: Commit**

```bash
git add src/
git commit -m "feat: add frontend with clip list, search, keyboard nav, and pin/delete"
```

---

## Task 7: Integration Smoke Test and Cleanup

**Files:**
- Modify: `src-tauri/tauri.conf.json` (if adjustments needed)
- Modify: `src-tauri/capabilities/default.json` (if adjustments needed)

- [ ] **Step 1: Run all Rust tests**

Run:
```bash
cd src-tauri && cargo test -- --test-threads=1
```

Expected: All tests pass (keychain: 3, storage: 8, clipboard: 6 = 17 total).

- [ ] **Step 2: Run the full app and verify end-to-end**

Run:
```bash
cargo tauri dev
```

Verify:
1. App starts without errors in terminal
2. `Cmd+Shift+V` toggles the popup
3. Copying text in any app appears in VaultClip within ~1 second
4. Search works (type a query, results filter)
5. Paste works (click or Enter copies to clipboard, window hides)
6. Pin/unpin works (right-click or `Cmd+P`)
7. Delete works (Backspace on selected item)
8. Quit and relaunch — clipboard history is preserved (encrypted on disk)
9. Check that `~/Library/Application Support/com.vaultclip/clips.db` exists and is not readable as plain text

- [ ] **Step 3: Fix any issues found during smoke test**

Address any bugs found during step 2. Common issues:
- Window focus behavior on macOS
- Tauri permission errors (update `capabilities/default.json`)
- FTS search syntax errors (FTS5 expects specific query syntax)

- [ ] **Step 4: Final commit**

```bash
git add -A
git commit -m "chore: integration fixes from smoke testing"
```

(Skip this commit if no changes were needed.)

---

## Summary

| Task | Module | Tests | Description |
|------|--------|-------|-------------|
| 1 | Scaffold | 0 | Tauri v2 project skeleton with all deps |
| 2 | Keychain | 3 | macOS Keychain key generation/retrieval |
| 3 | Storage | 8 | SQLCipher CRUD, FTS, dedup, prune |
| 4 | Clipboard | 6 | Polling logic, skip rules |
| 5 | Commands | 0 | Tauri IPC handlers + main.rs wiring |
| 6 | Frontend | 0 | HTML/CSS/JS popup UI |
| 7 | Integration | 0 | End-to-end smoke test |
| **Total** | | **17** | |
