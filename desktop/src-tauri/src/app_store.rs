use crate::models::{AppPreferences, RegisteredProject};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct AppStore {
    prefs_path: PathBuf,
    prefs: AppPreferences,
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
        Ok(Self { prefs_path, prefs })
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

    fn persist(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.prefs)
            .map_err(|e| format!("Failed to serialize preferences: {e}"))?;
        let parent = self
            .prefs_path
            .parent()
            .ok_or_else(|| "Invalid preferences path".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create preferences parent dir: {e}"))?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = parent.join(format!(".preferences.tmp.{nanos}"));
        {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
                .map_err(|e| format!("Failed to create temp preferences file: {e}"))?;
            f.write_all(json.as_bytes())
                .map_err(|e| format!("Failed to write temp preferences file: {e}"))?;
            f.sync_all()
                .map_err(|e| format!("Failed to sync temp preferences file: {e}"))?;
        }
        fs::rename(&tmp, &self.prefs_path)
            .map_err(|e| format!("Failed to save preferences.json: {e}"))?;
        Ok(())
    }
}
