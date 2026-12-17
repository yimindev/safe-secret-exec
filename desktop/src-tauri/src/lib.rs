mod app_store;
mod commands;
mod config_editor;
mod fnox_cli;
mod models;

use app_store::AppStore;
use commands::AppState;
use fnox_cli::FnoxRunner;
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Cannot resolve app data dir: {e}"))?;
            let store = AppStore::load_or_default(&app_data_dir)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            app.manage(AppState {
                store: Mutex::new(store),
                runner: FnoxRunner::default(),
            });
            if let Some(win) = app.get_webview_window("main") {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    if !win.is_visible().unwrap_or(true) {
                        let _ = win.show();
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_system_status,
            commands::install_bundled_cli,
            commands::get_preferences,
            commands::update_preferences,
            commands::add_project,
            commands::remove_project,
            commands::quick_setup_global,
            commands::enable_builtin_provider,
            commands::set_default_provider,
            commands::load_scope_bundle,
            commands::get_scope_overview,
            commands::run_check,
            commands::list_secrets_metadata,
            commands::set_secret,
            commands::update_secret_meta,
            commands::remove_secret,
            commands::rename_secret,
            commands::reveal_secret,
            commands::preview_dotenv,
            commands::import_dotenv,
            commands::list_providers,
            commands::delete_provider,
            commands::test_provider,
            commands::get_audit_config,
            commands::save_audit_config,
            commands::query_audit_logs,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
