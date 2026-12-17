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

fn resolve_updater_target() -> Option<String> {
    let base = tauri_plugin_updater::target()?;
    let channel = if fnox_cli::find_bundled_fnox_binary().is_some() {
        "full"
    } else {
        "lite"
    };
    Some(format!("{base}-{channel}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut updater_builder = tauri_plugin_updater::Builder::new();
    if let Some(target) = resolve_updater_target() {
        updater_builder = updater_builder.target(target);
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(updater_builder.build())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_updater_target_defaults_to_lite_without_sidecar() {
        let base = tauri_plugin_updater::target().expect("supported desktop target");
        assert_eq!(resolve_updater_target(), Some(format!("{base}-lite")));
    }
}
