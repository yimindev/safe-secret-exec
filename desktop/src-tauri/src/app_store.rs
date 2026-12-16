use crate::models::{AppPreferences, DesktopAuditEvent, RegisteredProject};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_DESKTOP_AUDIT_EVENTS: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DesktopAuditStore {
    tracking_since_ms: i64,
    #[serde(default)]
    events: Vec<DesktopAuditEvent>,
}

pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub struct AppStore {
    prefs_path: PathBuf,
    prefs: AppPreferences,
    desktop_audit_path: PathBuf,
    desktop_audit: DesktopAuditStore,
}

fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

impl AppStore {
    pub fn load_or_default(app_data_dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(app_data_dir)
            .map_err(|e| format!("Failed to create app data dir: {e}"))?;
        let prefs_path = app_data_dir.join("preferences.json");
        let prefs = if prefs_path.exists() {
            let raw = fs::read_to_string(&prefs_path)
                .map_err(|e| format!("Failed to read preferences.json: {e}"))?;
            serde_json::from_str::<AppPreferences>(&raw).unwrap_or_default()
        } else {
            AppPreferences::default()
        };

        let desktop_audit_path = app_data_dir.join("desktop_audit.json");
        let desktop_audit = if desktop_audit_path.exists() {
            fs::read_to_string(&desktop_audit_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<DesktopAuditStore>(&raw).ok())
                .unwrap_or_else(|| DesktopAuditStore {
                    tracking_since_ms: now_unix_ms(),
                    events: Vec::new(),
                })
        } else {
            DesktopAuditStore {
                tracking_since_ms: now_unix_ms(),
                events: Vec::new(),
            }
        };

        let store = Self {
            prefs_path,
            prefs,
            desktop_audit_path,
            desktop_audit,
        };
        if !store.desktop_audit_path.exists() {
            let _ = store.persist_desktop_audit();
        }
        Ok(store)
    }

    pub fn preferences(&self) -> AppPreferences {
        self.prefs.clone()
    }

    pub fn update_preferences(&mut self, next: AppPreferences) -> Result<AppPreferences, String> {
        let mut sanitized = next;
        sanitized.custom_fnox_path = sanitized
            .custom_fnox_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        if let Some(ref p) = sanitized.custom_fnox_path {
            if !Path::new(p).is_file() {
                return Err(format!("指定的 fnox 路径不存在或不是可执行文件：{p}"));
            }
        }
        self.prefs = sanitized;
        self.persist()?;
        Ok(self.prefs.clone())
    }

    pub fn add_project(&mut self, raw_path: &str) -> Result<AppPreferences, String> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return Err("Project path cannot be empty.".into());
        }
        let path_buf = PathBuf::from(trimmed);
        if !path_buf.exists() || !path_buf.is_dir() {
            return Err(format!("Directory does not exist: {trimmed}"));
        }
        let canonical = strip_windows_verbatim_prefix(fs::canonicalize(&path_buf).unwrap_or(path_buf));
        let canonical_str = canonical.to_string_lossy().to_string();

        if !self.prefs.projects.iter().any(|p| p.path == canonical_str) {
            let name = canonical
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| canonical_str.clone());
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs().to_string())
                .unwrap_or_else(|_| "0".into());
            self.prefs.projects.push(RegisteredProject {
                path: canonical_str,
                name,
                added_at: ts,
            });
            self.persist()?;
        }
        Ok(self.prefs.clone())
    }

    pub fn remove_project(&mut self, path: &str) -> Result<AppPreferences, String> {
        let before = self.prefs.projects.len();
        self.prefs.projects.retain(|p| p.path != path);
        if self.prefs.projects.len() != before {
            self.persist()?;
        }
        Ok(self.prefs.clone())
    }

    pub fn record_desktop_reveal(
        &mut self,
        start_ms: i64,
        end_ms: i64,
        secret: &str,
        action: &str,
    ) -> Result<(), String> {
        let normalized_action = if action == "copy" { "copy" } else { "reveal" };
        self.desktop_audit.events.push(DesktopAuditEvent {
            start_ms,
            end_ms: end_ms.max(start_ms),
            secret: secret.to_string(),
            action: normalized_action.to_string(),
        });
        if self.desktop_audit.events.len() > MAX_DESKTOP_AUDIT_EVENTS {
            let drain_count = self.desktop_audit.events.len() - MAX_DESKTOP_AUDIT_EVENTS;
            self.desktop_audit.events.drain(..drain_count);
        }
        self.persist_desktop_audit()
    }

    pub fn desktop_audit_snapshot(&self) -> (i64, Vec<DesktopAuditEvent>) {
        (
            self.desktop_audit.tracking_since_ms,
            self.desktop_audit.events.clone(),
        )
    }

    fn persist(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.prefs)
            .map_err(|e| format!("Failed to serialize preferences: {e}"))?;
        atomic_write_json(&self.prefs_path, ".preferences", &json)
    }

    fn persist_desktop_audit(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.desktop_audit)
            .map_err(|e| format!("Failed to serialize desktop audit log: {e}"))?;
        atomic_write_json(&self.desktop_audit_path, ".desktop_audit", &json)
    }
}

fn atomic_write_json(target: &Path, tmp_prefix: &str, json: &str) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "Invalid storage path".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to create storage parent dir: {e}"))?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!("{tmp_prefix}.tmp.{nanos}"));
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("Failed to create temp storage file: {e}"))?;
        f.write_all(json.as_bytes())
            .map_err(|e| format!("Failed to write temp storage file: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("Failed to sync temp storage file: {e}"))?;
    }
    fs::rename(&tmp, target)
        .map_err(|e| format!("Failed to save {}: {e}", target.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_preferences_validates_custom_fnox_path() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("safe_secret_exec_store_{nanos}"));
        let mut store = AppStore::load_or_default(&dir).unwrap();

        let missing = dir.join("does_not_exist_fnox");
        let err = store.update_preferences(AppPreferences {
            projects: Vec::new(),
            custom_fnox_path: Some(missing.to_string_lossy().to_string()),
        });
        assert!(err.is_err());

        // Empty string / whitespace normalizes to None and succeeds
        let ok_empty = store
            .update_preferences(AppPreferences {
                projects: Vec::new(),
                custom_fnox_path: Some("   ".into()),
            })
            .unwrap();
        assert_eq!(ok_empty.custom_fnox_path, None);

        let ok_none = store
            .update_preferences(AppPreferences {
                projects: Vec::new(),
                custom_fnox_path: None,
            })
            .unwrap();
        assert_eq!(ok_none.custom_fnox_path, None);

        let _ = fs::remove_dir_all(&dir);
    }
}
