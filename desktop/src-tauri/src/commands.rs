use crate::app_store::{self, AppStore};
use crate::config_editor;
use crate::fnox_cli::FnoxRunner;
use crate::models::{
    AppPreferences, AuditConfig, AuditEntry, AuditQueryRequest, CheckReport, DotenvPreviewItem,
    ImportDotenvRequest, ImportResult, InstallCliResult, ProviderInfo, ProviderTestResult,
    RenameSecretRequest, ScopeBundle, ScopeOverview, ScopeTarget, SecretMetadata, SetSecretRequest,
    SystemStatus, TargetConfigFile, UpdateSecretMetaRequest,
};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

pub struct AppState {
    pub store: Mutex<AppStore>,
    pub runner: FnoxRunner,
}

fn custom_fnox(state: &State<'_, AppState>) -> Result<Option<String>, String> {
    let guard = state
        .store
        .lock()
        .map_err(|_| "Internal state lock poisoned".to_string())?;
    Ok(guard.preferences().custom_fnox_path)
}

#[tauri::command(async)]
pub fn get_system_status(state: State<'_, AppState>) -> Result<SystemStatus, String> {
    let custom = custom_fnox(&state)?;
    Ok(state.runner.system_status(custom.as_deref()))
}

#[tauri::command(async)]
pub fn install_bundled_cli(state: State<'_, AppState>) -> Result<InstallCliResult, String> {
    let message = state.runner.install_bundled_fnox_to_cli()?;
    state.runner.invalidate_cache();
    let custom = custom_fnox(&state)?;
    let status = state.runner.system_status(custom.as_deref());
    Ok(InstallCliResult { message, status })
}

#[tauri::command]
pub fn get_preferences(state: State<'_, AppState>) -> Result<AppPreferences, String> {
    let guard = state
        .store
        .lock()
        .map_err(|_| "Internal state lock poisoned".to_string())?;
    Ok(guard.preferences())
}

#[tauri::command]
pub fn update_preferences(
    state: State<'_, AppState>,
    preferences: AppPreferences,
) -> Result<AppPreferences, String> {
    let updated = {
        let mut guard = state
            .store
            .lock()
            .map_err(|_| "Internal state lock poisoned".to_string())?;
        guard.update_preferences(preferences)?
    };
    state.runner.invalidate_cache();
    Ok(updated)
}

#[tauri::command]
pub fn add_project(state: State<'_, AppState>, path: String) -> Result<AppPreferences, String> {
    let mut guard = state
        .store
        .lock()
        .map_err(|_| "Internal state lock poisoned".to_string())?;
    guard.add_project(&path)
}

#[tauri::command]
pub fn remove_project(state: State<'_, AppState>, path: String) -> Result<AppPreferences, String> {
    let mut guard = state
        .store
        .lock()
        .map_err(|_| "Internal state lock poisoned".to_string())?;
    guard.remove_project(&path)
}

#[tauri::command(async)]
pub fn quick_setup_global(
    state: State<'_, AppState>,
    storage_mode: String,
    touch_id: bool,
) -> Result<String, String> {
    config_editor::quick_setup_global(&state.runner.global_config_dir(), &storage_mode, touch_id)
}

#[tauri::command(async)]
pub fn enable_builtin_provider(
    state: State<'_, AppState>,
    storage_mode: String,
    touch_id: bool,
    set_default: bool,
) -> Result<SystemStatus, String> {
    config_editor::configure_builtin_provider(
        &state.runner.global_config_dir(),
        &storage_mode,
        touch_id,
        set_default,
    )?;
    let custom = custom_fnox(&state)?;
    Ok(state.runner.system_status(custom.as_deref()))
}

#[tauri::command(async)]
pub fn set_default_provider(
    state: State<'_, AppState>,
    source_path: Option<String>,
    profile: String,
    name: String,
) -> Result<SystemStatus, String> {
    let target = source_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.runner.global_config_file());
    config_editor::set_default_provider(&target, &profile, &name)?;
    let custom = custom_fnox(&state)?;
    Ok(state.runner.system_status(custom.as_deref()))
}

#[tauri::command(async)]
pub fn load_scope_bundle(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
) -> Result<ScopeBundle, String> {
    let custom = custom_fnox(&state)?;
    state
        .runner
        .load_scope_bundle(custom.as_deref(), &scope, &profile)
}

#[tauri::command(async)]
pub fn get_scope_overview(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
) -> Result<ScopeOverview, String> {
    let custom = custom_fnox(&state)?;
    state
        .runner
        .scope_overview(custom.as_deref(), &scope, &profile)
}

#[tauri::command(async)]
pub fn run_check(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
) -> Result<CheckReport, String> {
    let custom = custom_fnox(&state)?;
    state.runner.check_scope(custom.as_deref(), &scope, &profile)
}

#[tauri::command(async)]
pub fn list_secrets_metadata(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
) -> Result<Vec<SecretMetadata>, String> {
    let custom = custom_fnox(&state)?;
    state
        .runner
        .list_secrets_metadata(custom.as_deref(), &scope, &profile)
}

#[tauri::command(async)]
pub fn set_secret(state: State<'_, AppState>, request: SetSecretRequest) -> Result<(), String> {
    let custom = custom_fnox(&state)?;
    state.runner.set_secret(custom.as_deref(), &request)
}

#[tauri::command(async)]
pub fn update_secret_meta(request: UpdateSecretMetaRequest) -> Result<(), String> {
    config_editor::update_secret_metadata(
        &PathBuf::from(&request.source_path),
        &request.profile,
        &request.key,
        request.description,
        &request.attributes,
        request.if_missing,
        request.url,
    )
}

#[tauri::command(async)]
pub fn remove_secret(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    target_file: TargetConfigFile,
    profile: String,
    key: String,
) -> Result<(), String> {
    let custom = custom_fnox(&state)?;
    state
        .runner
        .remove_secret(custom.as_deref(), &scope, target_file, &profile, &key)
}

#[tauri::command(async)]
pub fn rename_secret(
    state: State<'_, AppState>,
    request: RenameSecretRequest,
) -> Result<(), String> {
    let custom = custom_fnox(&state)?;
    state.runner.rename_secret(custom.as_deref(), &request)
}

#[tauri::command(async)]
pub fn reveal_secret(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
    key: String,
    action: Option<String>,
) -> Result<String, String> {
    let custom = custom_fnox(&state)?;
    let start_ms = app_store::now_unix_ms();
    let val = state
        .runner
        .reveal_secret_single(custom.as_deref(), &scope, &profile, &key)?;
    let end_ms = app_store::now_unix_ms();
    if let Ok(mut guard) = state.store.lock() {
        let _ = guard.record_desktop_reveal(
            start_ms,
            end_ms,
            &key,
            action.as_deref().unwrap_or("reveal"),
        );
    }
    Ok(val)
}

#[tauri::command(async)]
pub fn preview_dotenv(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
    dotenv_content: String,
) -> Result<Vec<DotenvPreviewItem>, String> {
    let custom = custom_fnox(&state)?;
    state
        .runner
        .preview_dotenv_keys(custom.as_deref(), &scope, &profile, &dotenv_content)
}

#[tauri::command(async)]
pub fn import_dotenv(
    state: State<'_, AppState>,
    request: ImportDotenvRequest,
) -> Result<ImportResult, String> {
    let custom = custom_fnox(&state)?;
    state.runner.import_dotenv(custom.as_deref(), &request)
}

#[tauri::command(async)]
pub fn list_providers(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
) -> Result<Vec<ProviderInfo>, String> {
    let custom = custom_fnox(&state)?;
    state
        .runner
        .list_providers(custom.as_deref(), &scope, &profile)
}

#[tauri::command(async)]
pub fn delete_provider(
    source_path: String,
    profile: String,
    name: String,
) -> Result<(), String> {
    config_editor::remove_provider(&PathBuf::from(source_path), &profile, &name)
}

#[tauri::command(async)]
pub fn test_provider(
    state: State<'_, AppState>,
    scope: ScopeTarget,
    profile: String,
    name: String,
) -> Result<ProviderTestResult, String> {
    let custom = custom_fnox(&state)?;
    state
        .runner
        .test_provider(custom.as_deref(), &scope, &profile, &name)
}

#[tauri::command(async)]
pub fn get_audit_config(state: State<'_, AppState>) -> Result<AuditConfig, String> {
    let custom = custom_fnox(&state)?;
    state.runner.get_audit_config(custom.as_deref())
}

#[tauri::command(async)]
pub fn save_audit_config(
    state: State<'_, AppState>,
    enabled: bool,
    custom_path: Option<String>,
) -> Result<AuditConfig, String> {
    let global_path = state.runner.global_config_file();
    config_editor::save_audit_config(&global_path, enabled, custom_path)?;
    let custom = custom_fnox(&state)?;
    state.runner.get_audit_config(custom.as_deref())
}

#[tauri::command(async)]
pub fn query_audit_logs(
    state: State<'_, AppState>,
    request: AuditQueryRequest,
) -> Result<Vec<AuditEntry>, String> {
    let (custom, tracking_since_ms, desktop_events) = {
        let guard = state
            .store
            .lock()
            .map_err(|_| "Internal state lock poisoned".to_string())?;
        let (since, events) = guard.desktop_audit_snapshot();
        (guard.preferences().custom_fnox_path, since, events)
    };
    state.runner.query_audit_logs_enriched(
        custom.as_deref(),
        &request,
        tracking_since_ms,
        &desktop_events,
    )
}
