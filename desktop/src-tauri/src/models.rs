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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    #[serde(default)]
    pub projects: Vec<RegisteredProject>,
    #[serde(default)]
    pub custom_fnox_path: Option<String>,
    #[serde(default = "default_reveal_timeout")]
    pub reveal_timeout_secs: u64,
    #[serde(default = "default_clipboard_clear")]
    pub clipboard_clear_secs: u64,
}

fn default_reveal_timeout() -> u64 {
    15
}

fn default_clipboard_clear() -> u64 {
    30
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            projects: Vec::new(),
            custom_fnox_path: None,
            reveal_timeout_secs: default_reveal_timeout(),
            clipboard_clear_secs: default_clipboard_clear(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub fnox_found: bool,
    pub fnox_path: Option<String>,
    pub fnox_version: Option<String>,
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
pub struct SecretMetadata {
    pub key: String,
    pub provider: Option<String>,
    pub description: Option<String>,
    pub if_missing: Option<String>,
    pub default_value: Option<String>,
    pub url: Option<String>,
    pub as_file: bool,
    pub env_injectable: bool,
    pub source_path: String,
    pub source_kind: String, // "global" | "project" | "local" | "inherited"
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
    pub if_missing: Option<String>,
    pub url: Option<String>,
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSecretMetaRequest {
    pub source_path: String,
    pub profile: String,
    pub key: String,
    pub description: Option<String>,
    pub if_missing: Option<String>,
    pub url: Option<String>,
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
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported_count: usize,
    pub message: String,
}
