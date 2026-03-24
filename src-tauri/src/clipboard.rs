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
