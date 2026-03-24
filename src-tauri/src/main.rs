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
