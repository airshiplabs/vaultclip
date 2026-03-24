use crate::clipboard;
use crate::storage::{Clip, Storage};
use core_graphics::event::{CGEvent, CGEventFlags, CGKeyCode};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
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

    // Simulate Cmd+V after a short delay to let the previous app regain focus.
    // This runs in a background thread so it doesn't block the IPC response.
    std::thread::spawn(|| {
        // Wait for the window to hide and the previous app to regain focus
        std::thread::sleep(std::time::Duration::from_millis(50));
        let _ = simulate_cmd_v();
    });

    Ok(content)
}

/// Simulate Cmd+V keystroke using macOS CGEvent API.
/// Requires Accessibility permission (System Settings > Privacy > Accessibility).
fn simulate_cmd_v() -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "Failed to create CGEvent source".to_string())?;

    // Key code 9 = 'V' on macOS
    const V_KEY: CGKeyCode = 9;

    let key_down = CGEvent::new_keyboard_event(source.clone(), V_KEY, true)
        .map_err(|_| "Failed to create key down event".to_string())?;
    key_down.set_flags(CGEventFlags::CGEventFlagCommand);

    let key_up = CGEvent::new_keyboard_event(source, V_KEY, false)
        .map_err(|_| "Failed to create key up event".to_string())?;
    key_up.set_flags(CGEventFlags::CGEventFlagCommand);

    key_down.post(core_graphics::event::CGEventTapLocation::HID);
    key_up.post(core_graphics::event::CGEventTapLocation::HID);

    Ok(())
}
