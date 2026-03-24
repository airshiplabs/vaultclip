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
