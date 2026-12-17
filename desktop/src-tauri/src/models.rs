use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScopeTarget {
    Global,
    Project { path: String },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TargetConfigFile {
    Global,
    ProjectMain,
    ProjectLocal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredProject {
    pub path: String,
    pub name: String,
    pub added_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    #[serde(default)]
    pub projects: Vec<RegisteredProject>,
    #[serde(default)]
    pub custom_fnox_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub app_version: String,
    pub fnox_found: bool,
    pub fnox_path: Option<String>,
    pub fnox_version: Option<String>,
    pub bundled_fnox_path: Option<String>,
    pub cli_in_path: bool,
    pub global_config_dir: String,
    pub global_config_file: String,
    pub global_config_exists: bool,
    pub default_storage_mode: Option<String>, // "age" | "keychain" | custom
    pub keychain_touch_id: bool,
    pub platform: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallCliResult {
    pub message: String,
    pub status: SystemStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub name: String,
    pub secret_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeOverview {
    pub initialized: bool,
    pub active_profile: String,
    pub default_provider: Option<String>,
    pub profiles: Vec<ProfileSummary>,
    pub secret_count: usize,
    pub provider_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeBundle {
    pub overview: ScopeOverview,
    pub secrets: Vec<SecretMetadata>,
    pub providers: Vec<ProviderInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SecretAttribute {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretMetadata {
    pub key: String,
    pub provider: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub attributes: Vec<SecretAttribute>,
    pub if_missing: Option<String>,
    pub default_value: Option<String>,
    pub url: Option<String>,
    pub as_file: bool,
    pub env_injectable: bool,
    pub source_path: String,
    pub source_kind: String, // "global" | "project" | "local" | "inherited"
    pub is_plain: bool,
    pub plain_value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSecretRequest {
    pub scope: ScopeTarget,
    pub target_file: TargetConfigFile,
    pub profile: String,
    pub key: String,
    pub value: String,
    pub provider: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub attributes: Vec<SecretAttribute>,
    pub if_missing: Option<String>,
    pub url: Option<String>,
    pub default_value: Option<String>,
    #[serde(default)]
    pub as_plain: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSecretMetaRequest {
    pub source_path: String,
    pub profile: String,
    pub key: String,
    pub description: Option<String>,
    #[serde(default)]
    pub attributes: Vec<SecretAttribute>,
    pub if_missing: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameSecretRequest {
    pub scope: ScopeTarget,
    pub target_file: TargetConfigFile,
    pub profile: String,
    pub old_key: String,
    pub new_key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub healthy: bool,
    pub summary: String,
    pub details: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub name: String,
    pub provider_type: String,
    pub is_default: bool,
    pub source_path: String,
    pub source_kind: String,
    pub fields: BTreeMap<String, String>,
    pub touch_id: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub name: String,
    pub success: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedAgeIdentity {
    pub key_file: String,
    pub public_recipient: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditConfig {
    pub enabled: bool,
    pub custom_path: Option<String>,
    pub resolved_path: Option<String>,
    pub global_config_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopAuditEvent {
    pub start_ms: i64,
    pub end_ms: i64,
    pub secret: String,
    pub action: String, // "reveal" | "copy"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub ts: String,
    pub command: String,
    #[serde(default)]
    pub profile: Vec<String>,
    #[serde(default)]
    pub config: String,
    pub secret: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub cached: bool,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub desktop_action: Option<String>,
    #[serde(default)]
    pub scope_label: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditQueryRequest {
    pub scope: ScopeTarget,
    pub secret: Option<String>,
    pub command: Option<String>,
    pub provider: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DotenvPreviewItem {
    pub key: String,
    pub already_exists: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDotenvRequest {
    pub scope: ScopeTarget,
    pub target_file: TargetConfigFile,
    pub profile: String,
    pub provider: Option<String>,
    pub dotenv_content: String,
    #[serde(default)]
    pub plain_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported_count: usize,
    pub message: String,
}
