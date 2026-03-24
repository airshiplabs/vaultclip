# VaultClip: Tauri-Based Encrypted Clipboard Manager

**Date**: 2026-03-24
**Status**: Approved

## Overview

VaultClip is an encrypted clipboard history manager built with **Tauri v2** (Rust backend + WebView frontend). It monitors the system clipboard, stores text entries in a SQLCipher-encrypted database, and provides a hotkey-triggered popup for searching and re-pasting previous clips. Encryption keys are stored in the OS credential store (macOS Keychain initially), making encryption transparent to the user.

## Scope

**In scope:**
- Clipboard history for text content only
- AES-256 encryption at rest via SQLCipher
- Encryption key management via macOS Keychain
- Global hotkey popup with search, list, and click-to-paste
- Deduplication, pinning, and configurable history limit
- macOS as the initial target platform

**Out of scope:**
- Image/file clipboard support
- Data classification or differential retention
- Memory protection / memory zeroing
- Screen recording protection
- Biometric authentication
- Master password
- Network features / sync
- Windows and Linux support (deferred to future work)

## Architecture

```
+-----------------------------------------------+
|              Tauri Frontend (WebView)          |
|  +----------+  +---------+  +----------+     |
|  | Clip List|  | Search  |  | Settings |     |
|  +----+-----+  +----+----+  +-----+----+     |
|       +--------------+--------------+         |
|                      | Tauri IPC (invoke)      |
+----------------------+------------------------+
|              Rust Backend                      |
|  +----------------+  +---------------------+  |
|  | Clipboard      |  | Storage             |  |
|  | Monitor        |  | (SQLCipher via      |  |
|  | (polls every   |  |  rusqlite)          |  |
|  |  500ms)        |  |                     |  |
|  +-------+--------+  +----------+----------+  |
|          |                       |             |
|  +-------+-----------------------+----------+  |
|  | Keychain Manager                         |  |
|  | (security-framework crate)               |  |
|  +------------------------------------------+  |
+------------------------------------------------+
```

Three Rust modules:

1. **Clipboard Monitor** -- Polls the system clipboard on an interval. When content changes, writes the new text to SQLCipher.
2. **Storage** -- SQLCipher database with full-text search. Handles CRUD, deduplication, pruning, and FTS queries.
3. **Keychain Manager** -- Generates and retrieves the database encryption key from the macOS Keychain.

## Data Model

### Schema

```sql
CREATE TABLE clips (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    content      TEXT NOT NULL,
    content_hash TEXT NOT NULL,  -- SHA-256, for deduplication
    created_at   INTEGER NOT NULL, -- Unix timestamp
    pinned       INTEGER DEFAULT 0 -- User can pin favorites
);

CREATE VIRTUAL TABLE clips_fts USING fts5(
    content,
    content='clips',
    content_rowid='id'
);

-- FTS sync triggers (required for external-content FTS5 tables)
CREATE TRIGGER clips_ai AFTER INSERT ON clips BEGIN
    INSERT INTO clips_fts(rowid, content) VALUES (new.id, new.content);
END;

CREATE TRIGGER clips_ad AFTER DELETE ON clips BEGIN
    INSERT INTO clips_fts(clips_fts, rowid, content) VALUES ('delete', old.id, old.content);
END;

CREATE TRIGGER clips_au AFTER UPDATE ON clips BEGIN
    INSERT INTO clips_fts(clips_fts, rowid, content) VALUES ('delete', old.id, old.content);
    INSERT INTO clips_fts(rowid, content) VALUES (new.id, new.content);
END;
```

### Behaviors

- **Deduplication**: Before inserting, check `content_hash`. If it exists, update `created_at` to now (bumps it to the top) instead of creating a duplicate. The `clips_au` trigger keeps the FTS index consistent on update.
- **History limit**: Default 500 items. Oldest unpinned items are pruned via `DELETE` when the limit is reached. The `clips_ad` trigger handles FTS cleanup automatically. Configurable in settings.
- **Pinning**: Users can pin clips to prevent them from being pruned. Pinned items appear in a separate section at the top.
- **No content transformation**: Store text exactly as copied. No trimming, no encoding changes.

### SQLCipher Configuration

```rust
// Key must be passed as raw hex with x'' prefix to avoid PBKDF2 passphrase derivation
let pragma_key = format!("x'{}'", hex::encode(&raw_key));
conn.pragma_update(None, "key", &pragma_key)?;
// SQLCipher 4.x defaults: AES-256-CBC with HMAC-SHA512 page-level authentication,
// 256k PBKDF2 iterations. This provides authenticated encryption at the page level --
// every page is encrypted and integrity-verified via HMAC before use.
```

**Note on encryption mode**: SQLCipher defaults to AES-256-CBC with per-page HMAC-SHA512 authentication. This differs from AES-256-GCM (which the original VaultClip CLAUDE.md mandates for application-level crypto), but SQLCipher's CBC+HMAC provides equivalent authenticated encryption guarantees at the storage layer. We accept SQLCipher's defaults rather than fighting the library's well-tested configuration. The CLAUDE.md GCM requirement applies to any custom encryption code we write, not to the internals of a vetted third-party encrypted database.

The entire `.db` file is opaque bytes without the key.

### Error Handling: Corrupted Database

If SQLCipher fails to open or decrypt the database (integrity check failure, partial write corruption):

1. Show an error dialog explaining the database may be corrupted
2. Offer two options: **Quit** or **Reset** (delete the database and start fresh)
3. If Reset: delete the `.db` file, generate a new encryption key, create a new empty database
4. Never silently ignore corruption -- the user must acknowledge data loss

## Clipboard Monitoring

Polling-based approach using the `arboard` crate:

```
Loop (every 500ms):
  1. Read current clipboard text
  2. Hash it (SHA-256)
  3. Compare hash to last-seen hash (in-memory)
  4. If different:
     a. Check DB for existing content_hash
     b. If exists -> update created_at (bump to top)
     c. If new -> insert row, update FTS index
     d. Emit event to frontend (tauri::Emitter)
  5. Update last-seen hash
```

**Why polling?** There is no cross-platform clipboard change notification. macOS has `NSPasteboard.changeCount` but since the goal is eventual cross-platform support, polling is the portable approach. 500ms is responsive enough -- Clipy uses the same strategy.

**Skip rules** (hardcoded):
- Skip empty strings / whitespace-only content
- Skip content over 1MB
- Skip if content matches the last item we wrote to clipboard (avoids recording our own pastes)

## Keychain Integration

### First Launch Flow

```
1. Try to retrieve "com.vaultclip.db-key" from macOS Keychain
2. If not found:
   a. Generate 256-bit random key (OsRng)
   b. Store in Keychain with:
      - Service: "com.vaultclip"
      - Account: "db-key"
      - Access: kSecAttrAccessibleWhenUnlockedThisDeviceOnly
   c. Use key to create new SQLCipher database
3. If found:
   a. Use key to open existing SQLCipher database
4. If Keychain access denied:
   a. Show error explaining the app needs Keychain access
   b. Exit gracefully
```

**Crate**: `security-framework` for macOS. When expanding cross-platform later, swap in `keyring` crate which abstracts macOS Keychain / Windows Credential Manager / Linux Secret Service behind a unified API.

**Key properties:**
- Key never leaves the Keychain except into process memory to open SQLCipher
- Key is device-bound (`ThisDeviceOnly`) -- not synced via iCloud Keychain
- If the user deletes the Keychain entry, the database is unrecoverable (cryptographic erasure by design)
- No key derivation or password involved -- the key is the raw 256-bit secret
- Key is hex-encoded when passed to SQLCipher via `x'<64 hex chars>'` format to avoid PBKDF2 passphrase derivation

## Frontend

### Popup Window

Triggered by global hotkey (default: `Cmd+Shift+V`).

**Note**: `Cmd+Shift+V` conflicts with "Paste and Match Style" in some apps (Google Docs, Slack). This is acceptable for the initial build since it matches Clipy's default. Configurable hotkey is listed as future work.

Registered via `tauri-plugin-global-shortcut` (Tauri v2 plugin).

```
+------------------------------+
| Search clips...              |
+------------------------------+
| Pinned                       |
|  "ssh-ed25519 AAAAC3..."    |
|  "export DATABASE_URL=..."  |
+------------------------------+
| Recent                       |
|  "func handleRequest(..."   |  <- selected
|  "https://example.com/..."  |
|  "Meeting notes from..."    |
|  "npm install --save-dev"   |
+------------------------------+
```

### Interaction Model

- **Open**: Global hotkey -> popup appears centered on active screen
- **Navigate**: Arrow keys up/down through list
- **Search**: Start typing to filter (FTS query)
- **Paste**: Enter or click -> copies item to clipboard and closes popup. The user pastes manually with `Cmd+V`. (Auto-paste via keystroke simulation requires macOS Accessibility permission (`AXIsProcessTrusted`) and adds complexity. Deferred to future work -- copy-to-clipboard-and-dismiss is sufficient for v1.)
- **Pin/unpin**: Right-click or `Cmd+P` on a selected item
- **Delete**: `Backspace` or `Delete` key on a selected item
- **Dismiss**: `Escape` or click outside

### Tech Stack

- Vanilla HTML/CSS/JS (no framework). The UI is a single list with a search input.
- Tauri IPC commands: `get_clips`, `search_clips`, `pin_clip`, `delete_clip`, `paste_clip`
- Frontend listens for `clip-added` event from Rust to live-update the list
- Each list item shows first ~80 characters, single line, monospace font

## Project Structure

```
vaultclip/
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   └── src/
│       ├── main.rs              # Tauri setup, register commands
│       ├── clipboard.rs         # Clipboard polling loop
│       ├── storage.rs           # SQLCipher operations (CRUD, FTS, pruning)
│       ├── keychain.rs          # OS credential store (macOS Keychain)
│       └── commands.rs          # Tauri IPC command handlers
├── src/
│   ├── index.html               # Single page
│   ├── style.css                # Minimal styling
│   └── main.js                  # List rendering, search, keyboard nav
├── docs/
│   └── plans/                   # Existing design docs (preserved)
├── .beads/                      # Issue tracking (preserved)
└── CLAUDE.md
```

### Rust Dependencies

| Crate | Purpose |
|-------|---------|
| `tauri` (v2) | App framework |
| `tauri-plugin-global-shortcut` | Global hotkey registration |
| `rusqlite` (with `bundled-sqlcipher`) | Encrypted SQLite |
| `security-framework` | macOS Keychain access |
| `arboard` | Cross-platform clipboard access |
| `sha2` | Content hashing for deduplication |
| `hex` | Hex-encoding key for SQLCipher |
| `serde` / `serde_json` | Serialization for IPC |

Eight crates total. The frontend has zero npm dependencies.

## Future Work (Not in This Build)

- Windows and Linux support (swap `security-framework` for `keyring` crate)
- Image and file clipboard support
- Data classification and differential retention
- Configurable hotkey
- System tray icon and preferences UI
- Auto-start on login
