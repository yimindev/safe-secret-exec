use crate::config_editor;
use crate::models::{
    AuditConfig, AuditEntry, AuditQueryRequest, CheckReport, DesktopAuditEvent, DotenvPreviewItem,
    ImportDotenvRequest, ImportResult, ProfileSummary, ProviderInfo, ProviderTestResult,
    RenameSecretRequest, ScopeBundle, ScopeOverview, ScopeTarget, SecretMetadata, SetSecretRequest,
    SystemStatus, TargetConfigFile,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

#[derive(Debug, Default)]
struct FnoxCache {
    /// (normalized custom override, resolved binary path) — caches `Some(path)` only.
    resolved_binary: Option<(Option<String>, PathBuf)>,
    /// Cached `find_fnox_in_path().is_some()` result.
    cli_in_path: Option<bool>,
    /// Cached `(resolved_bin_path, version_stdout)` for `fnox --version`.
    version: Option<(PathBuf, String)>,
}

#[derive(Clone, Default)]
pub struct FnoxRunner {
    pub custom_binary_path: Option<String>,
    pub config_dir_override: Option<PathBuf>,
    pub state_home_override: Option<PathBuf>,
    cache: Arc<Mutex<FnoxCache>>,
}

#[derive(Debug, Deserialize)]
struct EnvDescribeJson {
    #[serde(default)]
    keys: Vec<EnvDescribeKey>,
}

#[derive(Debug, Deserialize)]
struct EnvDescribeKey {
    key: String,
    #[serde(default)]
    env: bool,
    #[serde(default)]
    as_file: bool,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    source: Option<EnvDescribeSource>,
}

#[derive(Debug, Deserialize)]
struct EnvDescribeSource {
    path: String,
}

pub struct ExecOutput {
    pub status_code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl FnoxRunner {
    #[cfg(test)]
    pub fn with_overrides(config_dir: PathBuf, state_home: PathBuf) -> Self {
        Self {
            custom_binary_path: None,
            config_dir_override: Some(config_dir),
            state_home_override: Some(state_home),
            cache: Arc::default(),
        }
    }

    pub fn invalidate_cache(&self) {
        if let Ok(mut guard) = self.cache.lock() {
            *guard = FnoxCache::default();
        }
    }

    pub fn global_config_dir(&self) -> PathBuf {
        if let Some(dir) = &self.config_dir_override {
            return dir.clone();
        }
        if let Ok(dir) = std::env::var("FNOX_CONFIG_DIR") {
            if !dir.trim().is_empty() {
                return PathBuf::from(dir);
            }
        }
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("fnox");
            }
        }
        #[cfg(windows)]
        {
            if let Some(home) = user_home_dir() {
                return home.join("AppData").join("Local").join("fnox");
            }
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                if !local_app_data.trim().is_empty() {
                    return PathBuf::from(local_app_data).join("fnox");
                }
            }
            return PathBuf::from(".").join("fnox");
        }
        #[cfg(not(windows))]
        {
            user_home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".config")
                .join("fnox")
        }
    }

    pub fn global_config_file(&self) -> PathBuf {
        self.global_config_dir().join("config.toml")
    }

    pub fn resolve_fnox_binary(&self, custom_override: Option<&str>) -> Option<PathBuf> {
        let candidate = custom_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.custom_binary_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            });
        let cache_key = candidate.map(ToOwned::to_owned);

        if let Ok(guard) = self.cache.lock() {
            if let Some((ref cached_key, ref cached_path)) = guard.resolved_binary {
                if cached_key == &cache_key && cached_path.is_file() {
                    return Some(cached_path.clone());
                }
            }
        }

        let resolved = self.probe_fnox_binary(candidate);
        if let Some(ref found) = resolved {
            if let Ok(mut guard) = self.cache.lock() {
                guard.resolved_binary = Some((cache_key, found.clone()));
            }
        }
        resolved
    }

    fn probe_fnox_binary(&self, candidate: Option<&str>) -> Option<PathBuf> {
        if let Some(path_str) = candidate {
            let p = PathBuf::from(path_str);
            if p.is_file() {
                return Some(p);
            }
        }
        let in_path = find_fnox_in_path();
        if let Ok(mut guard) = self.cache.lock() {
            guard.cli_in_path = Some(in_path.is_some());
        }
        if let Some(in_path) = in_path {
            return Some(in_path);
        }
        #[cfg(windows)]
        {
            let mut fallbacks: Vec<PathBuf> = Vec::new();
            if let Some(home) = user_home_dir() {
                fallbacks.push(home.join(".cargo").join("bin").join("fnox.exe"));
                fallbacks.push(home.join("scoop").join("shims").join("fnox.exe"));
                fallbacks.push(home.join(".local").join("bin").join("fnox.exe"));
            }
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                if !local_app_data.trim().is_empty() {
                    let base = PathBuf::from(local_app_data);
                    fallbacks.push(base.join("fnox").join("bin").join("fnox.exe"));
                    fallbacks.push(base.join("mise").join("shims").join("fnox.exe"));
                    fallbacks.push(base.join("Programs").join("fnox").join("fnox.exe"));
                }
            }
            if let Some(found) = fallbacks.into_iter().find(|p| p.is_file()) {
                return Some(found);
            }
        }
        #[cfg(not(windows))]
        {
            let home = user_home_dir().unwrap_or_default();
            let fallbacks = [
                PathBuf::from("/opt/homebrew/bin/fnox"),
                PathBuf::from("/usr/local/bin/fnox"),
                home.join(".local/bin/fnox"),
                home.join(".cargo/bin/fnox"),
                home.join(".local/share/mise/shims/fnox"),
            ];
            if let Some(found) = fallbacks.into_iter().find(|p| p.is_file()) {
                return Some(found);
            }
        }
        find_bundled_fnox_binary()
    }

    fn is_cli_in_path(&self) -> bool {
        if let Ok(guard) = self.cache.lock() {
            if let Some(cached) = guard.cli_in_path {
                return cached;
            }
        }
        let in_path = find_fnox_in_path().is_some();
        if let Ok(mut guard) = self.cache.lock() {
            guard.cli_in_path = Some(in_path);
        }
        in_path
    }

    pub fn resolve_scope_cwd(&self, scope: &ScopeTarget) -> Result<PathBuf, String> {
        match scope {
            ScopeTarget::Global => {
                let dir = self.global_config_dir();
                fs::create_dir_all(&dir)
                    .map_err(|e| format!("Failed to access global config dir: {e}"))?;
                Ok(dir)
            }
            ScopeTarget::Project { path } => {
                let p = PathBuf::from(path);
                if !p.is_dir() {
                    return Err(format!("Project directory does not exist: {path}"));
                }
                Ok(p)
            }
        }
    }

    pub fn resolve_target_file(
        &self,
        scope: &ScopeTarget,
        target: TargetConfigFile,
    ) -> Result<PathBuf, String> {
        match (scope, target) {
            (_, TargetConfigFile::Global) | (ScopeTarget::Global, _) => {
                Ok(self.global_config_file())
            }
            (ScopeTarget::Project { path }, TargetConfigFile::ProjectMain | TargetConfigFile::ProjectLocal) => {
                let proj_dir = Path::new(path);
                let filename = resolve_project_config_filename(proj_dir, target);
                Ok(proj_dir.join(filename))
            }
        }
    }

    fn build_fnox_command(
        &self,
        bin: &Path,
        cwd: Option<&Path>,
        args: &[&str],
        has_stdin: bool,
        allow_interactive: bool,
    ) -> Command {
        let mut cmd = Command::new(bin);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        if let Some(cfg_dir) = &self.config_dir_override {
            cmd.env("FNOX_CONFIG_DIR", cfg_dir);
            cmd.env("XDG_CONFIG_HOME", cfg_dir);
        }
        if let Some(state_dir) = &self.state_home_override {
            cmd.env("XDG_STATE_HOME", state_dir);
            cmd.env("FNOX_STATE_DIR", state_dir);
        }
        if !allow_interactive {
            cmd.env("FNOX_NON_INTERACTIVE", "1");
        }
        cmd.arg("--no-color");
        cmd.args(args);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        if has_stdin {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        cmd
    }

    fn exec_fnox(
        &self,
        custom_bin: Option<&str>,
        cwd: Option<&Path>,
        args: &[&str],
        stdin_payload: Option<Zeroizing<String>>,
        allow_interactive: bool,
    ) -> Result<ExecOutput, String> {
        let bin = self
            .resolve_fnox_binary(custom_bin)
            .ok_or_else(missing_fnox_message)?;

        let mut child = match self
            .build_fnox_command(&bin, cwd, args, stdin_payload.is_some(), allow_interactive)
            .spawn()
        {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.invalidate_cache();
                let retry_bin = self
                    .resolve_fnox_binary(custom_bin)
                    .ok_or_else(missing_fnox_message)?;
                self.build_fnox_command(
                    &retry_bin,
                    cwd,
                    args,
                    stdin_payload.is_some(),
                    allow_interactive,
                )
                .spawn()
                .map_err(|err| format!("Failed to spawn fnox: {err}"))?
            }
            Err(e) => return Err(format!("Failed to spawn fnox: {e}")),
        };

        if let Some(payload) = &stdin_payload {
            if let Some(mut stdin) = child.stdin.take() {
                stdin
                    .write_all(payload.as_bytes())
                    .map_err(|e| format!("Failed to pipe stdin to fnox: {e}"))?;
                stdin
                    .flush()
                    .map_err(|e| format!("Failed to flush stdin to fnox: {e}"))?;
            }
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("Failed waiting for fnox: {e}"))?;

        let mut stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let mut stderr = String::from_utf8_lossy(&output.stderr).to_string();

        // Defense-in-depth: scrub stdin payload if anything echoed unexpectedly.
        if let Some(payload) = &stdin_payload {
            let secret = payload.as_str();
            if !secret.is_empty() && secret.len() >= 3 {
                stdout = stdout.replace(secret, "[REDACTED]");
                stderr = stderr.replace(secret, "[REDACTED]");
            }
        }

        Ok(ExecOutput {
            status_code: output.status.code().unwrap_or(-1),
            stdout,
            stderr,
        })
    }

    pub fn system_status(&self, custom_bin: Option<&str>) -> SystemStatus {
        let global_dir = self.global_config_dir();
        let global_file = self.global_config_file();
        let bin = self.resolve_fnox_binary(custom_bin);

        let (default_storage_mode, keychain_touch_id) = if global_file.exists() {
            match config_editor::inspect_config_file(&global_file, "global", "default") {
                Ok(parsed) => {
                    let def_name = parsed.default_provider.clone();
                    let def_prov = def_name
                        .as_deref()
                        .and_then(|name| parsed.providers.iter().find(|p| p.name == name));
                    let mode = def_prov
                        .map(|p| p.provider_type.clone())
                        .or_else(|| parsed.providers.first().map(|p| p.provider_type.clone()));
                    let tid = parsed
                        .providers
                        .iter()
                        .find(|p| p.provider_type == "keychain")
                        .map(|p| p.touch_id)
                        .unwrap_or(false);
                    (mode, tid)
                }
                Err(_) => (None, false),
            }
        } else {
            (None, false)
        };

        let (fnox_found, fnox_path, fnox_version, error) = match bin {
            Some(path) => {
                let cached_ver = self.cache.lock().ok().and_then(|guard| {
                    guard
                        .version
                        .as_ref()
                        .filter(|(p, _)| p == &path)
                        .map(|(_, v)| v.clone())
                });
                if let Some(ver) = cached_ver {
                    (
                        true,
                        Some(path.to_string_lossy().to_string()),
                        Some(ver),
                        None,
                    )
                } else {
                    match self.exec_fnox(custom_bin, None, &["--version"], None, false) {
                        Ok(out) if out.status_code == 0 => {
                            let ver = out.stdout.trim().to_string();
                            if let Ok(mut guard) = self.cache.lock() {
                                guard.version = Some((path.clone(), ver.clone()));
                            }
                            (
                                true,
                                Some(path.to_string_lossy().to_string()),
                                Some(ver),
                                None,
                            )
                        }
                        Ok(out) => (
                            false,
                            Some(path.to_string_lossy().to_string()),
                            None,
                            Some(out.stderr.trim().to_string()),
                        ),
                        Err(e) => (false, Some(path.to_string_lossy().to_string()), None, Some(e)),
                    }
                }
            }
            None => (
                false,
                None,
                None,
                Some(missing_fnox_message()),
            ),
        };

        SystemStatus {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            fnox_found,
            fnox_path,
            fnox_version,
            bundled_fnox_path: find_bundled_fnox_binary()
                .map(|p| p.to_string_lossy().to_string()),
            cli_in_path: self.is_cli_in_path(),
            global_config_dir: global_dir.to_string_lossy().to_string(),
            global_config_file: global_file.to_string_lossy().to_string(),
            global_config_exists: global_file.exists(),
            default_storage_mode,
            keychain_touch_id,
            platform: std::env::consts::OS.to_string(),
            error,
        }
    }

    /// Installs the bundled `fnox` sidecar binary into the user's CLI PATH
    /// (`~/.local/bin/fnox` on Unix, `%LOCALAPPDATA%\fnox\bin\fnox.exe` on Windows).
    pub fn install_bundled_fnox_to_cli(&self) -> Result<String, String> {
        let bundled = find_bundled_fnox_binary()
            .ok_or_else(|| "当前安装包未内置 fnox 引擎。".to_string())?;

        #[cfg(not(windows))]
        {
            let home = user_home_dir()
                .ok_or_else(|| "无法定位用户主目录（HOME）。".to_string())?;
            let bin_dir = home.join(".local").join("bin");
            fs::create_dir_all(&bin_dir)
                .map_err(|e| format!("创建 {} 失败: {e}", bin_dir.display()))?;
            let target = bin_dir.join("fnox");
            let tmp = bin_dir.join(format!(".fnox.tmp.{}", std::process::id()));

            fs::copy(&bundled, &tmp)
                .map_err(|e| format!("复制 fnox 二进制失败: {e}"))?;
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("设置可执行权限失败: {e}"))?;
            fs::rename(&tmp, &target)
                .map_err(|e| format!("写入 {} 失败: {e}", target.display()))?;

            let in_path = std::env::var("PATH")
                .map(|p| std::env::split_paths(&p).any(|d| d == bin_dir))
                .unwrap_or(false);
            if in_path {
                return Ok("已安装到 ~/.local/bin/fnox，终端与 AI 可直接调用。".into());
            }

            let rc_path = preferred_unix_shell_rc(&home);
            let updated_rc = append_local_bin_to_rc(&rc_path)?;
            let rc_name = rc_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("shell 配置");
            if updated_rc {
                Ok(format!(
                    "已安装到 ~/.local/bin/fnox 并写入 ~/{rc_name}，新开终端生效。"
                ))
            } else {
                Ok("已安装到 ~/.local/bin/fnox，新开终端即可使用。".into())
            }
        }

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let bin_dir = if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                if !local_app_data.trim().is_empty() {
                    PathBuf::from(local_app_data).join("fnox").join("bin")
                } else {
                    user_home_dir()
                        .unwrap_or_else(|| PathBuf::from("."))
                        .join(".local")
                        .join("bin")
                }
            } else {
                user_home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".local")
                    .join("bin")
            };

            fs::create_dir_all(&bin_dir)
                .map_err(|e| format!("创建 {} 失败: {e}", bin_dir.display()))?;
            let target = bin_dir.join("fnox.exe");
            let tmp = bin_dir.join(format!(".fnox.tmp.{}.exe", std::process::id()));
            fs::copy(&bundled, &tmp)
                .map_err(|e| format!("复制 fnox.exe 失败: {e}"))?;
            if fs::rename(&tmp, &target).is_err() {
                let _ = fs::remove_file(&tmp);
                fs::copy(&bundled, &target)
                    .map_err(|e| format!("写入 {} 失败: {e}", target.display()))?;
            }

            let ps_script = r#"
$dir = $env:FNOX_INSTALL_BIN_DIR
$curr = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = @()
if ($curr) {
  $parts = $curr -split ';' | Where-Object { $_ -and $_.Trim() -ne '' }
}
$exists = $parts | Where-Object { $_.TrimEnd('\') -ieq $dir.TrimEnd('\') }
if (-not $exists) {
  $next = ($parts + $dir) -join ';'
  [Environment]::SetEnvironmentVariable('Path', $next, 'User')
}
"#;
            let out = Command::new("powershell.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["-NoProfile", "-NonInteractive", "-Command", ps_script])
                .env("FNOX_INSTALL_BIN_DIR", &bin_dir)
                .output()
                .map_err(|e| format!("更新用户 PATH 失败: {e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(format!("写入用户 PATH 失败: {err}"));
            }

            Ok(format!(
                "已安装到 {} 并加入用户 PATH，新开终端生效。",
                target.display()
            ))
        }
    }

    pub fn load_scope_bundle(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
    ) -> Result<ScopeBundle, String> {
        let cwd = self.resolve_scope_cwd(scope)?;
        let prof = if profile.trim().is_empty() {
            "default"
        } else {
            profile.trim()
        };

        let global_file = self.global_config_file();
        let initialized = match scope {
            ScopeTarget::Global => global_file.exists(),
            ScopeTarget::Project { path } => {
                let p = Path::new(path);
                p.join("fnox.toml").exists()
                    || p.join(".fnox.toml").exists()
                    || p.join("fnox.local.toml").exists()
                    || p.join(".fnox.local.toml").exists()
                    || global_file.exists()
            }
        };

        if !initialized {
            return Ok(ScopeBundle {
                overview: ScopeOverview {
                    initialized: false,
                    active_profile: prof.to_string(),
                    default_provider: None,
                    profiles: vec![ProfileSummary {
                        name: "default".into(),
                        secret_count: 0,
                    }],
                    secret_count: 0,
                    provider_count: 0,
                },
                secrets: Vec::new(),
                providers: Vec::new(),
            });
        }

        // Warm the binary path cache before spawning worker threads.
        let _ = self.resolve_fnox_binary(custom_bin);

        let prof_args = build_profile_args(scope, prof, &["profiles"]);
        let cf_args = build_profile_args(scope, prof, &["config-files"]);
        let env_args = build_profile_args(scope, prof, &["env", "--json", "--describe"]);

        let (prof_res, cf_res, env_res) = std::thread::scope(|s| {
            let h_prof = s.spawn(|| {
                let refs: Vec<&str> = prof_args.iter().map(String::as_str).collect();
                self.exec_fnox(custom_bin, Some(&cwd), &refs, None, false)
            });
            let h_cf = s.spawn(|| {
                let refs: Vec<&str> = cf_args.iter().map(String::as_str).collect();
                self.exec_fnox(custom_bin, Some(&cwd), &refs, None, false)
            });
            let env_refs: Vec<&str> = env_args.iter().map(String::as_str).collect();
            let env_res = self.exec_fnox(custom_bin, Some(&cwd), &env_refs, None, false);
            let prof_res = h_prof
                .join()
                .unwrap_or_else(|_| Err("profiles worker panicked".into()));
            let cf_res = h_cf
                .join()
                .unwrap_or_else(|_| Err("config-files worker panicked".into()));
            (prof_res, cf_res, env_res)
        });

        let prof_out = prof_res?;
        let cf_out = cf_res?;
        let env_out = env_res?;

        let mut profiles = if prof_out.status_code == 0 {
            parse_profiles_output(&prof_out.stdout)
        } else {
            vec![ProfileSummary {
                name: "default".into(),
                secret_count: 0,
            }]
        };
        if !profiles.iter().any(|p| p.name == prof) {
            profiles.push(ProfileSummary {
                name: prof.to_string(),
                secret_count: 0,
            });
        }

        let mut classifier = PathClassifier::new(&global_file, scope);
        let (providers, mut parsed_cache) =
            parse_config_files_output(&cf_out, &global_file, prof, &mut classifier);
        let secrets = build_secrets_metadata(
            env_out,
            prof,
            &providers,
            &mut classifier,
            &mut parsed_cache,
        )?;
        let default_provider = providers
            .iter()
            .find(|p| p.is_default)
            .map(|p| p.name.clone());

        let overview = ScopeOverview {
            initialized: true,
            active_profile: prof.to_string(),
            default_provider,
            profiles,
            secret_count: secrets.len(),
            provider_count: providers.len(),
        };

        Ok(ScopeBundle {
            overview,
            secrets,
            providers,
        })
    }

    pub fn scope_overview(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
    ) -> Result<ScopeOverview, String> {
        self.load_scope_bundle(custom_bin, scope, profile)
            .map(|b| b.overview)
    }

    pub fn list_secrets_metadata(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
    ) -> Result<Vec<SecretMetadata>, String> {
        let prof = if profile.trim().is_empty() {
            "default"
        } else {
            profile.trim()
        };
        let effective_providers = self
            .list_providers(custom_bin, scope, prof)
            .unwrap_or_default();
        self.list_secrets_metadata_with_providers(custom_bin, scope, prof, &effective_providers)
    }

    fn list_secrets_metadata_with_providers(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        prof: &str,
        effective_providers: &[ProviderInfo],
    ) -> Result<Vec<SecretMetadata>, String> {
        let cwd = self.resolve_scope_cwd(scope)?;
        let global_file = self.global_config_file();

        let args = build_profile_args(scope, prof, &["env", "--json", "--describe"]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, None, false)?;

        let mut classifier = PathClassifier::new(&global_file, scope);
        let mut parsed_cache = HashMap::new();
        build_secrets_metadata(
            out,
            prof,
            effective_providers,
            &mut classifier,
            &mut parsed_cache,
        )
    }

    fn resolve_or_create_plain_provider(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
    ) -> Result<String, String> {
        let providers = self.list_providers(custom_bin, scope, profile)?;
        if let Some(existing) = providers.iter().find(|p| p.provider_type == "plain") {
            return Ok(existing.name.clone());
        }
        config_editor::ensure_plain_provider(&self.global_config_file())
    }

    pub fn set_secret(&self, custom_bin: Option<&str>, req: &SetSecretRequest) -> Result<(), String> {
        self.set_secret_inner(custom_bin, req, false)
    }

    fn set_secret_inner(
        &self,
        custom_bin: Option<&str>,
        req: &SetSecretRequest,
        allow_empty_value: bool,
    ) -> Result<(), String> {
        let key = req.key.trim();
        config_editor::validate_secret_name(key)?;
        if !allow_empty_value && req.value.trim().is_empty() {
            return Err("请输入有效的值（不能仅为空白字符）。".into());
        }
        let if_missing = req
            .if_missing
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(im) = if_missing {
            config_editor::validate_if_missing(im)?;
        }
        let url = req
            .url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(u) = url {
            config_editor::validate_http_url(u)?;
        }
        let composed_description =
            config_editor::compose_description(req.description.as_deref(), &req.attributes)?;

        let cwd = self.resolve_scope_cwd(&req.scope)?;
        let target_path = self.resolve_target_file(&req.scope, req.target_file)?;
        config_editor::ensure_config_file_exists(&target_path)?;

        let chosen_provider: Option<String> = if req.as_plain {
            Some(self.resolve_or_create_plain_provider(custom_bin, &req.scope, &req.profile)?)
        } else if let Some(p) = req.provider.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(p.to_string())
        } else {
            let providers = self.list_providers(custom_bin, &req.scope, &req.profile)?;
            providers
                .iter()
                .find(|p| p.is_default && p.provider_type != "plain")
                .or_else(|| providers.iter().find(|p| p.provider_type != "plain"))
                .map(|p| p.name.clone())
        };

        let (mut args, is_global) = build_write_target_args(&req.scope, req.target_file, &req.profile);
        args.push("set".into());
        if is_global {
            args.push("-g".into());
        }
        if let Some(p) = chosen_provider.as_deref() {
            args.push(format!("--provider={p}"));
        }
        if let Some(d) = composed_description.as_deref() {
            args.push(format!("--description={d}"));
        }
        if let Some(im) = if_missing {
            args.push(format!("--if-missing={im}"));
        }
        if let Some(u) = url {
            args.push(format!("--url={u}"));
        }
        if let Some(def) = req.default_value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(format!("--default={def}"));
        }
        args.push("--".into());
        args.push(key.into());

        // CRITICAL SECURITY RULE: Pass value via stdin pipe ONLY, never in argv!
        let payload = Zeroizing::new(req.value.clone());
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, Some(payload), false)?;
        if out.status_code != 0 {
            return Err(clean_cli_error(&out));
        }
        if composed_description.is_none() {
            config_editor::clear_secret_description(&target_path, &req.profile, key)?;
        }
        Ok(())
    }

    pub fn remove_secret(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        target_file: TargetConfigFile,
        profile: &str,
        key: &str,
    ) -> Result<(), String> {
        let cwd = self.resolve_scope_cwd(scope)?;
        let (mut args, is_global) = build_write_target_args(scope, target_file, profile);
        args.push("remove".into());
        if is_global {
            args.push("-g".into());
        }
        args.push("--".into());
        args.push(key.into());
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, None, false)?;
        if out.status_code != 0 {
            return Err(clean_cli_error(&out));
        }
        Ok(())
    }

    pub fn rename_secret(
        &self,
        custom_bin: Option<&str>,
        req: &RenameSecretRequest,
    ) -> Result<(), String> {
        let old_key = req.old_key.trim();
        let new_key = req.new_key.trim();
        if old_key.is_empty() {
            return Err("原名称不能为空。".into());
        }
        config_editor::validate_secret_name(new_key)?;
        if old_key == new_key {
            return Ok(());
        }

        let cwd = self.resolve_scope_cwd(&req.scope)?;
        let (mut args, is_global) =
            build_write_target_args(&req.scope, req.target_file, &req.profile);
        args.push("rename".into());
        if is_global {
            args.push("-g".into());
        }
        args.push("--".into());
        args.push(old_key.into());
        args.push(new_key.into());

        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, None, false)?;
        if out.status_code != 0 {
            return Err(clean_cli_error(&out));
        }
        Ok(())
    }

    /// Reveals a SINGLE secret on explicit user action (e.g. Reveal / Copy click).
    /// Allows interactive prompts (e.g. macOS Touch ID) when triggered by the user.
    pub fn reveal_secret_single(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
        key: &str,
    ) -> Result<String, String> {
        let cwd = self.resolve_scope_cwd(scope)?;
        let mut args = build_profile_args(scope, profile, &["get", "--", key]);
        args.insert(0, "--if-missing=error".into());
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, None, true)?;
        if out.status_code != 0 {
            return Err(clean_cli_error(&out));
        }
        Ok(out.stdout.trim_end_matches(&['\r', '\n'][..]).to_string())
    }

    pub fn check_scope(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
    ) -> Result<CheckReport, String> {
        let cwd = self.resolve_scope_cwd(scope)?;
        let args = build_profile_args(scope, profile, &["check", "--all"]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, None, false)?;
        let combined = format!("{}\n{}", out.stdout.trim(), out.stderr.trim())
            .trim()
            .to_string();
        let healthy = out.status_code == 0;
        let summary = if healthy {
            "所有密钥与存储通道检查正常。".into()
        } else {
            "检测到缺失或无法读取的密钥配置。".into()
        };
        Ok(CheckReport {
            healthy,
            summary,
            details: combined,
        })
    }

    pub fn preview_dotenv_keys(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
        dotenv_content: &str,
    ) -> Result<Vec<DotenvPreviewItem>, String> {
        let existing: BTreeSet<String> = self
            .list_secrets_metadata(custom_bin, scope, profile)?
            .into_iter()
            .map(|s| s.key)
            .collect();

        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        for (key, _val) in parse_dotenv_entries(dotenv_content) {
            if seen.insert(key.clone()) {
                items.push(DotenvPreviewItem {
                    already_exists: existing.contains(&key),
                    key,
                });
            }
        }
        Ok(items)
    }

    pub fn import_dotenv(
        &self,
        custom_bin: Option<&str>,
        req: &ImportDotenvRequest,
    ) -> Result<ImportResult, String> {
        let invalid_keys = collect_invalid_dotenv_keys(&req.dotenv_content);
        if !invalid_keys.is_empty() {
            return Err(format!(
                "以下名称不符合环境变量规范（仅支持英文字母、数字、下划线，且不能以数字开头），请修改后再导入：{}",
                invalid_keys.join("、")
            ));
        }

        let entries = parse_dotenv_entries(&req.dotenv_content);
        if entries.is_empty() {
            return Err("未在内容中识别到有效的 KEY=VALUE 条目。".into());
        }

        let plain_set: BTreeSet<&str> = req.plain_keys.iter().map(String::as_str).collect();
        let (secret_dotenv, plain_dotenv, secret_entries, plain_entries) =
            partition_dotenv_lines(&req.dotenv_content, &plain_set);

        let cwd = self.resolve_scope_cwd(&req.scope)?;
        let target_path = self.resolve_target_file(&req.scope, req.target_file)?;
        config_editor::ensure_config_file_exists(&target_path)?;

        let mut secret_count = 0usize;
        if !secret_entries.is_empty() {
            let providers = self.list_providers(custom_bin, &req.scope, &req.profile)?;
            let chosen_provider = req
                .provider
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|name| providers.iter().find(|p| p.name == name))
                .or_else(|| {
                    providers
                        .iter()
                        .find(|p| p.is_default && p.provider_type != "plain")
                })
                .or_else(|| providers.iter().find(|p| p.provider_type != "plain"))
                .or_else(|| providers.iter().find(|p| p.is_default))
                .or_else(|| providers.first());

            let provider_name = chosen_provider
                .map(|p| p.name.clone())
                .ok_or_else(|| "尚未配置默认存储方式，请先在设置中完成初始化。".to_string())?;
            let provider_type = chosen_provider
                .map(|p| p.provider_type.as_str())
                .unwrap_or("age");

            let unique_secret_keys: BTreeSet<&str> =
                secret_entries.iter().map(|(k, _)| k.as_str()).collect();
            secret_count = unique_secret_keys.len();

            if provider_type == "age" || provider_type == "plain" {
                let (mut args, is_global) =
                    build_write_target_args(&req.scope, req.target_file, &req.profile);
                args.push("import".into());
                if is_global {
                    args.push("-g".into());
                }
                args.push("env".into());
                args.push(format!("--provider={provider_name}"));
                args.push("--force".into());

                let payload = Zeroizing::new(secret_dotenv);
                let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, Some(payload), false)?;
                if out.status_code != 0 {
                    return Err(clean_cli_error(&out));
                }
            } else {
                // Non-encryption backends (e.g. OS keychain) do not support `fnox import`.
                // Deduplicate keeping the last occurrence per key to avoid redundant backend writes,
                // and pipe each value cleanly via stdin through `fnox set`.
                let mut seen_keys = BTreeSet::new();
                let mut deduped = Vec::with_capacity(secret_entries.len());
                for (k, v) in secret_entries.into_iter().rev() {
                    if seen_keys.insert(k.clone()) {
                        deduped.push((k, v));
                    }
                }
                deduped.reverse();

                for (k, v) in deduped {
                    self.set_secret_inner(
                        custom_bin,
                        &SetSecretRequest {
                            scope: req.scope.clone(),
                            target_file: req.target_file,
                            profile: req.profile.clone(),
                            key: k,
                            value: (*v).clone(),
                            provider: Some(provider_name.clone()),
                            description: None,
                            attributes: Vec::new(),
                            if_missing: Some("error".into()),
                            url: None,
                            default_value: None,
                            as_plain: false,
                        },
                        true,
                    )?;
                }
            }
        }

        let mut plain_count = 0usize;
        if !plain_entries.is_empty() {
            let plain_provider =
                self.resolve_or_create_plain_provider(custom_bin, &req.scope, &req.profile)?;
            let unique_plain_keys: BTreeSet<&str> =
                plain_entries.iter().map(|(k, _)| k.as_str()).collect();
            plain_count = unique_plain_keys.len();

            let (mut args, is_global) =
                build_write_target_args(&req.scope, req.target_file, &req.profile);
            args.push("import".into());
            if is_global {
                args.push("-g".into());
            }
            args.push("env".into());
            args.push(format!("--provider={plain_provider}"));
            args.push("--force".into());

            let payload = Zeroizing::new(plain_dotenv);
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, Some(payload), false)?;
            if out.status_code != 0 {
                return Err(clean_cli_error(&out));
            }
        }

        let message = match (secret_count, plain_count) {
            (s, p) if s > 0 && p > 0 => format!("已导入 {s} 条加密密钥、{p} 条明文配置。"),
            (0, p) => format!("已导入 {p} 条明文配置。"),
            (s, _) => format!("已安全导入 {s} 条加密密钥。"),
        };

        Ok(ImportResult {
            imported_count: secret_count + plain_count,
            message,
        })
    }

    pub fn list_providers(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
    ) -> Result<Vec<ProviderInfo>, String> {
        let cwd = self.resolve_scope_cwd(scope)?;
        let prof = if profile.trim().is_empty() {
            "default"
        } else {
            profile.trim()
        };
        let global_file = self.global_config_file();

        let cf_args = build_profile_args(scope, prof, &["config-files"]);
        let cf_refs: Vec<&str> = cf_args.iter().map(String::as_str).collect();
        let cf_out = self.exec_fnox(custom_bin, Some(&cwd), &cf_refs, None, false)?;

        let mut classifier = PathClassifier::new(&global_file, scope);
        let (list, _) =
            parse_config_files_output(&cf_out, &global_file, prof, &mut classifier);
        Ok(list)
    }

    pub fn test_provider(
        &self,
        custom_bin: Option<&str>,
        scope: &ScopeTarget,
        profile: &str,
        name: &str,
    ) -> Result<ProviderTestResult, String> {
        let cwd = self.resolve_scope_cwd(scope)?;
        let args = build_profile_args(scope, profile, &["provider", "test", "--", name]);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, None, true)?;
        let msg = format!("{}\n{}", out.stdout.trim(), out.stderr.trim())
            .trim()
            .to_string();
        Ok(ProviderTestResult {
            name: name.to_string(),
            success: out.status_code == 0,
            message: if msg.is_empty() {
                if out.status_code == 0 {
                    "连接正常。".into()
                } else {
                    "测试失败。".into()
                }
            } else {
                msg
            },
        })
    }

    pub fn get_audit_config(&self, custom_bin: Option<&str>) -> Result<AuditConfig, String> {
        let global_path = self.global_config_file();
        let parsed = if global_path.exists() {
            config_editor::inspect_config_file(&global_path, "global", "default")?
        } else {
            Default::default()
        };

        let cwd = self.global_config_dir();
        let resolved_path = if cwd.exists() {
            self.exec_fnox(custom_bin, Some(&cwd), &["audit", "--path"], None, false)
                .ok()
                .filter(|o| o.status_code == 0)
                .map(|o| o.stdout.trim().to_string())
                .filter(|s| !s.is_empty())
        } else {
            None
        };

        if let Some(ref log_path) = resolved_path {
            let _ = trim_audit_log_if_needed(
                Path::new(log_path),
                AUDIT_LOG_TRIM_THRESHOLD_BYTES,
                AUDIT_LOG_KEEP_LINES,
            );
        }

        Ok(AuditConfig {
            enabled: parsed.audit_enabled.unwrap_or(false),
            custom_path: parsed.audit_path,
            resolved_path,
            global_config_path: global_path.to_string_lossy().to_string(),
        })
    }

    #[cfg(test)]
    pub fn query_audit_logs(
        &self,
        custom_bin: Option<&str>,
        req: &AuditQueryRequest,
    ) -> Result<Vec<AuditEntry>, String> {
        self.query_audit_logs_enriched(custom_bin, req, i64::MAX, &[])
    }

    pub fn query_audit_logs_enriched(
        &self,
        custom_bin: Option<&str>,
        req: &AuditQueryRequest,
        tracking_since_ms: i64,
        desktop_events: &[DesktopAuditEvent],
    ) -> Result<Vec<AuditEntry>, String> {
        let cwd = self.resolve_scope_cwd(&req.scope)?;
        let requested_limit = req.limit.unwrap_or(50).clamp(1, 500) as usize;
        let filter_cmd = req
            .command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let (cli_command, post_origin_filter): (Option<&str>, Option<&str>) = match filter_cmd {
            Some("desktop") => (Some("get"), Some("desktop")),
            Some("cli_get") => (Some("get"), Some("cli_get")),
            Some(other) => (Some(other), None),
            None => (None, None),
        };

        let fetch_limit = if post_origin_filter.is_some() {
            (requested_limit.saturating_mul(4)).clamp(100, 500)
        } else {
            requested_limit
        };

        let mut args: Vec<String> = vec!["audit".into(), "--json".into()];
        args.push(format!("--limit={fetch_limit}"));

        if let Some(s) = req.secret.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(format!("--secret={s}"));
        }
        if let Some(c) = cli_command {
            args.push(format!("--command={c}"));
        }
        if let Some(p) = req.provider.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(format!("--provider={p}"));
        }

        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.exec_fnox(custom_bin, Some(&cwd), &arg_refs, None, false)?;
        if out.status_code != 0 {
            if out.stderr.contains("No such file") || out.stderr.contains("not found") {
                return Ok(Vec::new());
            }
            return Err(clean_cli_error(&out));
        }

        let mut raw_entries = Vec::new();
        for line in out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Ok(entry) = serde_json::from_str::<AuditEntry>(line) {
                raw_entries.push(entry);
            }
        }

        let global_dir = self.global_config_dir();
        let mut enriched =
            enrich_audit_entries(raw_entries, &global_dir, tracking_since_ms, desktop_events);
        if let Some(target_origin) = post_origin_filter {
            enriched.retain(|e| e.origin == target_origin);
        }
        enriched.reverse();
        enriched.truncate(requested_limit);
        Ok(enriched)
    }
}

const AUDIT_LOG_TRIM_THRESHOLD_BYTES: u64 = 1024 * 1024;
const AUDIT_LOG_KEEP_LINES: usize = 2000;

pub fn trim_audit_log_if_needed(
    path: &Path,
    threshold_bytes: u64,
    keep_lines: usize,
) -> Result<bool, String> {
    let Ok(meta) = fs::metadata(path) else {
        return Ok(false);
    };
    if !meta.is_file() || meta.len() <= threshold_bytes {
        return Ok(false);
    }

    let raw_bytes = fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let content = String::from_utf8_lossy(&raw_bytes);
    let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(keep_lines);
    let kept = &lines[start..];

    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    config_editor::atomic_write_file(path, &out)?;
    Ok(true)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_rfc3339_utc_ms(ts: &str) -> Option<i64> {
    let s = ts.trim();
    let (date_part, rest) = s.split_once('T').or_else(|| s.split_once('t'))?;
    let mut d_parts = date_part.split('-');
    let year: i64 = d_parts.next()?.parse().ok()?;
    let month: i64 = d_parts.next()?.parse().ok()?;
    let day: i64 = d_parts.next()?.parse().ok()?;
    if d_parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let (time_part, offset_ms): (&str, i64) = if let Some(stripped) = rest.strip_suffix(['Z', 'z']) {
        (stripped, 0)
    } else if let Some(pos) = rest.rfind(['+', '-']) {
        let (t, off) = rest.split_at(pos);
        let sign = if off.starts_with('-') { -1i64 } else { 1i64 };
        let off_body = &off[1..];
        let (oh, om) = off_body.split_once(':')?;
        let off_h: i64 = oh.parse().ok()?;
        let off_m: i64 = om.parse().ok()?;
        (t, sign * (off_h * 3600 + off_m * 60) * 1000)
    } else {
        return None;
    };

    let (hms, frac_ms) = match time_part.split_once('.') {
        Some((hms_s, frac_s)) => {
            let mut digits = frac_s.chars().take(3).collect::<String>();
            while digits.len() < 3 {
                digits.push('0');
            }
            let ms: i64 = digits.parse().ok()?;
            (hms_s, ms)
        }
        None => (time_part, 0),
    };

    let mut t_parts = hms.split(':');
    let hour: i64 = t_parts.next()?.parse().ok()?;
    let minute: i64 = t_parts.next()?.parse().ok()?;
    let second: i64 = t_parts.next()?.parse().ok()?;
    if t_parts.next().is_some()
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }

    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some(secs * 1000 + frac_ms - offset_ms)
}

fn parent_dir_label(parent: &Path, fallback: &str) -> String {
    parent
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| fallback.to_string())
}

fn resolve_audit_scope_label_cached(
    config_path: &str,
    global_config_dir: &Path,
    canon_global: Option<&Path>,
    cache: &mut HashMap<PathBuf, String>,
) -> String {
    let trimmed = config_path.trim();
    if trimmed.is_empty() {
        return "—".into();
    }
    let cfg = Path::new(trimmed);
    let Some(parent) = cfg.parent() else {
        return "—".into();
    };
    if let Some(cached) = cache.get(parent) {
        return cached.clone();
    }
    let label = if parent == global_config_dir {
        "全局".into()
    } else if let (Ok(canon_parent), Some(cg)) = (fs::canonicalize(parent), canon_global) {
        if canon_parent.as_path() == cg {
            "全局".into()
        } else {
            parent_dir_label(parent, trimmed)
        }
    } else {
        parent_dir_label(parent, trimmed)
    };
    cache.insert(parent.to_path_buf(), label.clone());
    label
}

pub fn enrich_audit_entries(
    mut entries: Vec<AuditEntry>,
    global_config_dir: &Path,
    tracking_since_ms: i64,
    desktop_events: &[DesktopAuditEvent],
) -> Vec<AuditEntry> {
    const MATCH_TOLERANCE_MS: i64 = 2_000;
    let mut used = vec![false; desktop_events.len()];
    let canon_global = fs::canonicalize(global_config_dir).ok();
    let mut scope_label_cache: HashMap<PathBuf, String> = HashMap::new();

    for entry in &mut entries {
        entry.scope_label = resolve_audit_scope_label_cached(
            &entry.config,
            global_config_dir,
            canon_global.as_deref(),
            &mut scope_label_cache,
        );
        match entry.command.as_str() {
            "mcp" => {
                entry.origin = "mcp".into();
                entry.desktop_action = None;
            }
            "exec" => {
                entry.origin = "exec".into();
                entry.desktop_action = None;
            }
            "get" => {
                let entry_ms = parse_rfc3339_utc_ms(&entry.ts);
                let matched_idx = entry_ms.and_then(|ms| {
                    desktop_events
                        .iter()
                        .enumerate()
                        .filter(|(idx, ev)| {
                            !used[*idx]
                                && ev.secret == entry.secret
                                && ms >= ev.start_ms - MATCH_TOLERANCE_MS
                                && ms <= ev.end_ms + MATCH_TOLERANCE_MS
                        })
                        .min_by_key(|(_, ev)| {
                            let mid = ev.start_ms + (ev.end_ms - ev.start_ms) / 2;
                            (ms - mid).abs()
                        })
                        .map(|(idx, _)| idx)
                });

                if let Some(idx) = matched_idx {
                    used[idx] = true;
                    entry.origin = "desktop".into();
                    entry.desktop_action = Some(desktop_events[idx].action.clone());
                } else if entry_ms.is_some_and(|ms| ms >= tracking_since_ms) {
                    entry.origin = "cli_get".into();
                    entry.desktop_action = None;
                } else {
                    entry.origin = "legacy_get".into();
                    entry.desktop_action = None;
                }
            }
            _ => {
                entry.origin = "cli_other".into();
                entry.desktop_action = None;
            }
        }
    }

    entries
}

fn user_home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(up) = std::env::var("USERPROFILE") {
            if !up.trim().is_empty() {
                return Some(PathBuf::from(up));
            }
        }
        if let (Ok(drive), Ok(path)) = (std::env::var("HOMEDRIVE"), std::env::var("HOMEPATH")) {
            let combined = format!("{drive}{path}");
            if !combined.trim().is_empty() {
                return Some(PathBuf::from(combined));
            }
        }
    }
    std::env::var("HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

pub fn find_bundled_fnox_binary() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    #[cfg(windows)]
    let name = "fnox.exe";
    #[cfg(not(windows))]
    let name = "fnox";
    let candidate = exe_dir.join(name);
    candidate.is_file().then_some(candidate)
}

fn find_fnox_in_path() -> Option<PathBuf> {
    let path_var = std::env::var("PATH").ok()?;
    for dir in std::env::split_paths(&path_var) {
        #[cfg(windows)]
        {
            for name in ["fnox.exe", "fnox.cmd"] {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let p = dir.join("fnox");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(any(not(windows), test))]
fn preferred_unix_shell_rc(home: &Path) -> PathBuf {
    let shell = std::env::var("SHELL").unwrap_or_default();
    if shell.contains("zsh") || cfg!(target_os = "macos") {
        home.join(".zshrc")
    } else {
        home.join(".bashrc")
    }
}

#[cfg(any(not(windows), test))]
fn append_local_bin_to_rc(rc_path: &Path) -> Result<bool, String> {
    let existing = if rc_path.exists() {
        fs::read_to_string(rc_path)
            .map_err(|e| format!("读取 {} 失败: {e}", rc_path.display()))?
    } else {
        String::new()
    };

    if existing.contains(".local/bin") {
        return Ok(false);
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(rc_path)
        .map_err(|e| format!("写入 {} 失败: {e}", rc_path.display()))?;

    let prefix = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    write!(
        file,
        "{prefix}\n# Added by fnox UI\nexport PATH=\"$HOME/.local/bin:$PATH\"\n"
    )
    .map_err(|e| format!("写入 {} 失败: {e}", rc_path.display()))?;

    Ok(true)
}

fn missing_fnox_message() -> String {
    #[cfg(windows)]
    {
        "fnox binary not found. Install via `mise use -g fnox`, download from https://github.com/jdx/fnox/releases, or use the Full installer."
            .to_string()
    }
    #[cfg(not(windows))]
    {
        "fnox binary not found. Install via `brew install fnox`, or use the Full installer."
            .to_string()
    }
}

fn strip_bom(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

fn strip_export_prefix(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix("export") {
        if rest.starts_with([' ', '\t']) {
            return rest.trim_start_matches([' ', '\t']);
        }
    }
    line
}

fn collect_invalid_dotenv_keys(content: &str) -> Vec<String> {
    let mut invalid = Vec::new();
    let mut seen = BTreeSet::new();
    for raw_line in strip_bom(content).lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cleaned = strip_export_prefix(line);
        if let Some((k, _)) = cleaned.split_once('=') {
            let key = k.trim();
            if !key.is_empty()
                && !config_editor::is_valid_secret_name(key)
                && seen.insert(key.to_string())
            {
                invalid.push(key.to_string());
            }
        }
    }
    invalid
}

fn parse_dotenv_entries(content: &str) -> Vec<(String, Zeroizing<String>)> {
    let mut out = Vec::new();
    for raw_line in strip_bom(content).lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = strip_export_prefix(line);
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if !config_editor::is_valid_secret_name(key) {
                continue;
            }
            let mut val = v.trim();
            if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
                || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
            {
                val = &val[1..val.len() - 1];
            }
            out.push((key.to_string(), Zeroizing::new(val.to_string())));
        }
    }
    out
}

fn partition_dotenv_lines(
    content: &str,
    plain_keys: &BTreeSet<&str>,
) -> (
    String,
    String,
    Vec<(String, Zeroizing<String>)>,
    Vec<(String, Zeroizing<String>)>,
) {
    let mut secret_lines = Vec::new();
    let mut plain_lines = Vec::new();
    let mut secret_entries = Vec::new();
    let mut plain_entries = Vec::new();

    for raw_line in strip_bom(content).lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cleaned = strip_export_prefix(line);
        if let Some((k, v)) = cleaned.split_once('=') {
            let key = k.trim();
            if !config_editor::is_valid_secret_name(key) {
                continue;
            }
            let mut val = v.trim();
            if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
                || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
            {
                val = &val[1..val.len() - 1];
            }
            let entry = (key.to_string(), Zeroizing::new(val.to_string()));
            if plain_keys.contains(key) {
                plain_lines.push(cleaned);
                plain_entries.push(entry);
            } else {
                secret_lines.push(cleaned);
                secret_entries.push(entry);
            }
        }
    }

    (
        secret_lines.join("\n"),
        plain_lines.join("\n"),
        secret_entries,
        plain_entries,
    )
}

fn canon_or_owned(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

struct PathClassifier {
    global_raw: PathBuf,
    global_canon: Option<PathBuf>,
    local_raws: Vec<PathBuf>,
    local_canons: Vec<PathBuf>,
    project_raws: Vec<PathBuf>,
    project_canons: Vec<PathBuf>,
    memo: HashMap<PathBuf, String>,
}

impl PathClassifier {
    fn new(global_file: &Path, scope: &ScopeTarget) -> Self {
        let (local_raws, project_raws) = match scope {
            ScopeTarget::Project { path: proj } => {
                let proj_path = Path::new(proj);
                (
                    vec![
                        proj_path.join("fnox.local.toml"),
                        proj_path.join(".fnox.local.toml"),
                    ],
                    vec![proj_path.join("fnox.toml"), proj_path.join(".fnox.toml")],
                )
            }
            ScopeTarget::Global => (Vec::new(), Vec::new()),
        };
        let local_canons = local_raws
            .iter()
            .filter_map(|p| fs::canonicalize(p).ok())
            .collect();
        let project_canons = project_raws
            .iter()
            .filter_map(|p| fs::canonicalize(p).ok())
            .collect();

        Self {
            global_raw: global_file.to_path_buf(),
            global_canon: fs::canonicalize(global_file).ok(),
            local_raws,
            local_canons,
            project_raws,
            project_canons,
            memo: HashMap::new(),
        }
    }

    fn classify(&mut self, path: &Path) -> String {
        if let Some(cached) = self.memo.get(path) {
            return cached.clone();
        }

        let kind = if path == self.global_raw {
            "global"
        } else if self.local_raws.iter().any(|p| p == path) {
            "local"
        } else if self.project_raws.iter().any(|p| p == path) {
            "project"
        } else if let Ok(canon) = fs::canonicalize(path) {
            if self.global_canon.as_ref() == Some(&canon) {
                "global"
            } else if self.local_canons.iter().any(|p| p == &canon) {
                "local"
            } else if self.project_canons.iter().any(|p| p == &canon) {
                "project"
            } else {
                "inherited"
            }
        } else {
            "inherited"
        };

        let result = kind.to_string();
        self.memo.insert(path.to_path_buf(), result.clone());
        result
    }
}

struct ParsedFileEntry {
    kind: String,
    secrets: BTreeMap<String, SecretMetadata>,
    raw_values: BTreeMap<String, String>,
}

fn inspect_to_entry(path: &Path, kind: String, prof: &str) -> Option<ParsedFileEntry> {
    let parsed = config_editor::inspect_config_file(path, &kind, prof).ok()?;
    let mut secrets = BTreeMap::new();
    for s in parsed.secrets {
        secrets.insert(s.key.clone(), s);
    }
    Some(ParsedFileEntry {
        kind,
        secrets,
        raw_values: parsed.raw_values,
    })
}

fn parse_config_files_output(
    cf_out: &ExecOutput,
    global_file: &Path,
    prof: &str,
    classifier: &mut PathClassifier,
) -> (Vec<ProviderInfo>, HashMap<PathBuf, ParsedFileEntry>) {
    let mut files: Vec<PathBuf> = Vec::new();
    if cf_out.status_code == 0 {
        for line in cf_out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
            files.push(PathBuf::from(line));
        }
    } else if global_file.exists() {
        files.push(global_file.to_path_buf());
    }

    let mut merged: BTreeMap<String, ProviderInfo> = BTreeMap::new();
    let mut effective_default: Option<String> = None;
    let mut parsed_cache: HashMap<PathBuf, ParsedFileEntry> = HashMap::new();

    for path in files {
        let canon = canon_or_owned(&path);
        if parsed_cache.contains_key(&canon) {
            continue;
        }
        let kind = classifier.classify(&path);
        if let Ok(parsed) = config_editor::inspect_config_file(&path, &kind, prof) {
            if effective_default.is_none() {
                effective_default = parsed.default_provider;
            }
            for p in parsed.providers {
                merged.entry(p.name.clone()).or_insert(p);
            }
            let mut secrets = BTreeMap::new();
            for s in parsed.secrets {
                secrets.insert(s.key.clone(), s);
            }
            parsed_cache.insert(
                canon,
                ParsedFileEntry {
                    kind,
                    secrets,
                    raw_values: parsed.raw_values,
                },
            );
        }
    }

    let mut list: Vec<ProviderInfo> = merged
        .into_values()
        .map(|mut p| {
            p.is_default = effective_default.as_deref() == Some(p.name.as_str());
            p
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    (list, parsed_cache)
}

fn build_secrets_metadata(
    out: ExecOutput,
    prof: &str,
    effective_providers: &[ProviderInfo],
    classifier: &mut PathClassifier,
    parsed_cache: &mut HashMap<PathBuf, ParsedFileEntry>,
) -> Result<Vec<SecretMetadata>, String> {
    if out.status_code != 0 {
        if out.stdout.contains("No configuration file found")
            || out.stderr.contains("No configuration file found")
        {
            return Ok(Vec::new());
        }
        return Err(clean_cli_error(&out));
    }

    let described: EnvDescribeJson = serde_json::from_str(out.stdout.trim())
        .map_err(|e| format!("Failed to parse fnox env --describe output: {e}"))?;

    let provider_types: BTreeMap<String, String> = effective_providers
        .iter()
        .map(|p| (p.name.clone(), p.provider_type.clone()))
        .collect();
    let default_provider_type: Option<String> = effective_providers
        .iter()
        .find(|p| p.is_default)
        .map(|p| p.provider_type.clone());

    let mut src_to_canon: HashMap<String, PathBuf> = HashMap::new();
    for k in &described.keys {
        if let Some(src) = &k.source {
            if !src_to_canon.contains_key(&src.path) {
                let src_p = Path::new(&src.path);
                let canon = canon_or_owned(src_p);
                if !parsed_cache.contains_key(&canon) {
                    let kind = classifier.classify(src_p);
                    let entry = inspect_to_entry(src_p, kind.clone(), prof).unwrap_or_else(|| {
                        ParsedFileEntry {
                            kind,
                            secrets: BTreeMap::new(),
                            raw_values: BTreeMap::new(),
                        }
                    });
                    parsed_cache.insert(canon.clone(), entry);
                }
                src_to_canon.insert(src.path.clone(), canon);
            }
        }
    }

    let mut results = Vec::with_capacity(described.keys.len());
    for k in described.keys {
        let src_path = k
            .source
            .as_ref()
            .map(|s| s.path.clone())
            .unwrap_or_default();
        let entry = src_to_canon
            .get(&src_path)
            .and_then(|canon| parsed_cache.get(canon));
        let src_kind = if src_path.is_empty() {
            "inherited".to_string()
        } else {
            entry
                .map(|e| e.kind.clone())
                .unwrap_or_else(|| classifier.classify(Path::new(&src_path)))
        };
        let toml_meta = entry.and_then(|e| e.secrets.get(&k.key));
        let provider_opt = toml_meta.and_then(|m| m.provider.clone());
        let default_val = toml_meta.and_then(|m| m.default_value.clone());
        let raw_val = entry.and_then(|e| e.raw_values.get(&k.key)).cloned();

        // SECURITY INVARIANT: Only verified `plain` entries (or bare `default`-only fallback
        // without a non-plain provider) may expose `plain_value`. Ciphertext/remote keys
        // MUST ALWAYS have `is_plain = false` and `plain_value = None`.
        let (is_plain, plain_value) = if let Some(ref p_name) = provider_opt {
            if provider_types.get(p_name).map(String::as_str) == Some("plain") {
                (true, raw_val.or_else(|| default_val.clone()))
            } else {
                (false, None)
            }
        } else if raw_val.is_some() {
            if matches!(default_provider_type.as_deref(), None | Some("plain")) {
                (true, raw_val)
            } else {
                (false, None)
            }
        } else if default_val.is_some() {
            (true, default_val.clone())
        } else {
            (false, None)
        };

        let (description, attributes) = match k.description {
            Some(raw_desc) => config_editor::parse_description_and_attributes(Some(&raw_desc)),
            None => (
                toml_meta.and_then(|m| m.description.clone()),
                toml_meta
                    .map(|m| m.attributes.clone())
                    .unwrap_or_default(),
            ),
        };

        results.push(SecretMetadata {
            key: k.key,
            provider: provider_opt,
            description,
            attributes,
            if_missing: toml_meta.and_then(|m| m.if_missing.clone()),
            default_value: default_val,
            url: toml_meta.and_then(|m| m.url.clone()),
            as_file: k.as_file,
            env_injectable: k.env,
            source_path: src_path,
            source_kind: src_kind,
            is_plain,
            plain_value,
        });
    }

    Ok(results)
}

fn resolve_project_config_filename(proj_dir: &Path, target: TargetConfigFile) -> &'static str {
    match target {
        TargetConfigFile::Global => "config.toml",
        TargetConfigFile::ProjectMain => {
            if !proj_dir.join("fnox.toml").exists() && proj_dir.join(".fnox.toml").exists() {
                ".fnox.toml"
            } else {
                "fnox.toml"
            }
        }
        TargetConfigFile::ProjectLocal => {
            if !proj_dir.join("fnox.local.toml").exists()
                && proj_dir.join(".fnox.local.toml").exists()
            {
                ".fnox.local.toml"
            } else {
                "fnox.local.toml"
            }
        }
    }
}

fn build_profile_args(scope: &ScopeTarget, profile: &str, tail: &[&str]) -> Vec<String> {
    let mut args = Vec::new();
    if matches!(scope, ScopeTarget::Global) {
        args.push("--config=config.toml".into());
    }
    let prof = profile.trim();
    if !prof.is_empty() && prof != "default" {
        args.push(format!("--profile={prof}"));
    }
    for t in tail {
        args.push((*t).into());
    }
    args
}

fn build_write_target_args(
    scope: &ScopeTarget,
    target_file: TargetConfigFile,
    profile: &str,
) -> (Vec<String>, bool) {
    let mut args = Vec::new();
    let mut is_global = false;
    match (scope, target_file) {
        (ScopeTarget::Global, _) | (_, TargetConfigFile::Global) => {
            is_global = true;
        }
        (ScopeTarget::Project { path }, TargetConfigFile::ProjectMain | TargetConfigFile::ProjectLocal) => {
            let filename = resolve_project_config_filename(Path::new(path), target_file);
            args.push(format!("--config=.{}{}", std::path::MAIN_SEPARATOR, filename));
        }
    }
    let prof = profile.trim();
    if !prof.is_empty() && prof != "default" {
        args.push(format!("--profile={prof}"));
        args.push(format!("--write-profile={prof}"));
    }
    (args, is_global)
}

fn parse_profiles_output(stdout: &str) -> Vec<ProfileSummary> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Available profiles:") {
            continue;
        }
        if let Some((name, rest)) = trimmed.split_once(" (") {
            let count = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(0);
            out.push(ProfileSummary {
                name: name.trim().to_string(),
                secret_count: count,
            });
        } else {
            out.push(ProfileSummary {
                name: trimmed.to_string(),
                secret_count: 0,
            });
        }
    }
    out
}

fn clean_cli_error(out: &ExecOutput) -> String {
    let err = out.stderr.trim();
    if !err.is_empty() {
        return err.to_string();
    }
    let stdout = out.stdout.trim();
    if !stdout.is_empty() {
        return stdout.to_string();
    }
    format!("fnox exited with status {}", out.status_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn isolated_runner(label: &str) -> (PathBuf, FnoxRunner) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("safe_secret_exec_cli_{label}_{nanos}"));
        let cfg_dir = root.join("config");
        let state_dir = root.join("state");
        let proj_dir = root.join("proj");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::create_dir_all(&state_dir).unwrap();
        fs::create_dir_all(&proj_dir).unwrap();
        let runner = FnoxRunner::with_overrides(cfg_dir, state_dir);
        (root, runner)
    }

    #[test]
    fn native_rust_age_keygen_roundtrips_with_fnox() {
        let (root, runner) = isolated_runner("native_age");
        let status = runner.system_status(None);
        if !status.fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        // One-click global setup with zero external age-keygen dependency
        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();

        let status_after = runner.system_status(None);
        assert!(status_after.global_config_exists);
        assert_eq!(status_after.default_storage_mode.as_deref(), Some("age"));

        // Write & read secret in global scope
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: ScopeTarget::Global,
                    target_file: TargetConfigFile::Global,
                    profile: "default".into(),
                    key: "GLOBAL_TOKEN".into(),
                    value: "tok_native_9876".into(),
                    provider: None,
                    description: Some("Native Rust X25519 test".into()),
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();

        let revealed = runner
            .reveal_secret_single(None, &ScopeTarget::Global, "default", "GLOBAL_TOKEN")
            .unwrap();
        assert_eq!(revealed, "tok_native_9876");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn isolated_end_to_end_secret_lifecycle() {
        let (root, runner) = isolated_runner("lifecycle");
        let status = runner.system_status(None);
        if !status.fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        // 1. One-click global setup (creates X25519 age.txt, [mcp], [audit])
        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();

        // 2. Project scope WITHOUT explicit init beforehand (seamless auto-creation)
        let proj_path = root.join("proj").to_string_lossy().to_string();
        let proj_scope = ScopeTarget::Project {
            path: proj_path.clone(),
        };

        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "API_PASS".into(),
                    value: "pas12456".into(),
                    provider: None,
                    description: Some("Test pass".into()),
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();

        // 3. Metadata list returns key/provider/description without plaintext
        let list = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].key, "API_PASS");
        assert_eq!(list[0].description.as_deref(), Some("Test pass"));

        // 4. Single-row reveal returns expected value & triggers audit log
        let revealed = runner
            .reveal_secret_single(None, &proj_scope, "default", "API_PASS")
            .unwrap();
        assert_eq!(revealed, "pas12456");

        // 5. Check scope succeeds
        let chk = runner.check_scope(None, &proj_scope, "default").unwrap();
        assert!(chk.healthy, "check details: {}", chk.details);

        // 6. Import dotenv via stdin into fnox.local.toml (with provider = None using default)
        let imp = runner
            .import_dotenv(
                None,
                &ImportDotenvRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectLocal,
                    profile: "default".into(),
                    provider: None,
                    dotenv_content: "LOCAL_KEY=\"val999\"\n# comment\nexport SECOND_KEY=val888\n"
                        .into(),
                    plain_keys: vec![],
                },
            )
            .unwrap();
        assert_eq!(imp.imported_count, 2);

        let list_after_import = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        assert_eq!(list_after_import.len(), 3);
        let local_item = list_after_import
            .iter()
            .find(|s| s.key == "LOCAL_KEY")
            .unwrap();
        assert_eq!(local_item.source_kind, "local");

        // 7. Audit log has metadata, zero plaintext
        let logs = runner
            .query_audit_logs(
                None,
                &AuditQueryRequest {
                    scope: proj_scope.clone(),
                    secret: Some("API_PASS".into()),
                    command: None,
                    provider: None,
                    limit: Some(20),
                },
            )
            .unwrap();
        assert!(!logs.is_empty());
        let serialized = serde_json::to_string(&logs).unwrap();
        assert!(serialized.contains("API_PASS"));
        assert!(!serialized.contains("pas12456"));

        // 8. Remove secret
        runner
            .remove_secret(
                None,
                &proj_scope,
                TargetConfigFile::ProjectLocal,
                "default",
                "LOCAL_KEY",
            )
            .unwrap();
        let list_after_rm = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        assert_eq!(list_after_rm.len(), 2);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn isolated_plain_and_encrypted_lifecycle() {
        let (root, runner) = isolated_runner("plain_lifecycle");
        let status = runner.system_status(None);
        if !status.fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();
        let proj_path = root.join("proj").to_string_lossy().to_string();
        let proj_scope = ScopeTarget::Project {
            path: proj_path.clone(),
        };

        // 1. Add a plaintext entry -> auto-creates [providers.plain] in global config without changing default_provider
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "DB_USER".into(),
                    value: "alice@example.com".into(),
                    provider: None,
                    description: Some("数据库账号".into()),
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: true,
                },
            )
            .unwrap();

        // 2. Add an encrypted entry -> remains masked in list_secrets_metadata
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "DB_PASSWORD".into(),
                    value: "s3cr3t_pw".into(),
                    provider: None,
                    description: Some("数据库密码".into()),
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();

        let list = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        let user_item = list.iter().find(|s| s.key == "DB_USER").unwrap();
        assert!(user_item.is_plain);
        assert_eq!(user_item.plain_value.as_deref(), Some("alice@example.com"));

        let pass_item = list.iter().find(|s| s.key == "DB_PASSWORD").unwrap();
        assert!(!pass_item.is_plain);
        assert_eq!(pass_item.plain_value, None);

        // 3. Convert Plain -> Encrypted
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "DB_USER".into(),
                    value: "alice_secret".into(),
                    provider: None,
                    description: Some("转为加密".into()),
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();

        let list2 = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        let user_encrypted = list2.iter().find(|s| s.key == "DB_USER").unwrap();
        assert!(!user_encrypted.is_plain);
        assert_eq!(user_encrypted.plain_value, None);
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "default", "DB_USER")
                .unwrap(),
            "alice_secret"
        );

        // 4. Convert Encrypted -> Plain
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "DB_USER".into(),
                    value: "bob@example.com".into(),
                    provider: None,
                    description: Some("转回明文".into()),
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: true,
                },
            )
            .unwrap();

        let list3 = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        let user_plain_again = list3.iter().find(|s| s.key == "DB_USER").unwrap();
        assert!(user_plain_again.is_plain);
        assert_eq!(
            user_plain_again.plain_value.as_deref(),
            Some("bob@example.com")
        );

        // 5. Mixed dotenv import with plain_keys
        let imp = runner
            .import_dotenv(
                None,
                &ImportDotenvRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    provider: None,
                    dotenv_content:
                        "OPENAI_BASE_URL=\"https://api.example.com/v1\"\nOPENAI_API_KEY=sk-test-123\n"
                            .into(),
                    plain_keys: vec!["OPENAI_BASE_URL".into()],
                },
            )
            .unwrap();
        assert_eq!(imp.imported_count, 2);

        let list4 = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        let url_item = list4.iter().find(|s| s.key == "OPENAI_BASE_URL").unwrap();
        assert!(url_item.is_plain);
        assert_eq!(
            url_item.plain_value.as_deref(),
            Some("https://api.example.com/v1")
        );

        let key_item = list4.iter().find(|s| s.key == "OPENAI_API_KEY").unwrap();
        assert!(!key_item.is_plain);
        assert_eq!(key_item.plain_value, None);
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "default", "OPENAI_API_KEY")
                .unwrap(),
            "sk-test-123"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ensure_shell_rc_path_is_idempotent() {
        let (root, _runner) = isolated_runner("shell_rc");
        let rc = root.join(".zshrc");
        fs::write(&rc, "# existing\nexport FOO=bar").unwrap();

        assert!(append_local_bin_to_rc(&rc).unwrap());
        let after_first = fs::read_to_string(&rc).unwrap();
        assert!(after_first.contains("# existing"));
        assert!(after_first.contains("export FOO=bar"));
        assert!(after_first.contains("export PATH=\"$HOME/.local/bin:$PATH\""));

        // Second call must be a no-op
        assert!(!append_local_bin_to_rc(&rc).unwrap());
        let after_second = fs::read_to_string(&rc).unwrap();
        assert_eq!(after_first, after_second);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn isolated_secret_attributes_lifecycle() {
        use crate::models::SecretAttribute;

        let (root, runner) = isolated_runner("attr_lifecycle");
        let status = runner.system_status(None);
        if !status.fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();
        let proj_path = root.join("proj").to_string_lossy().to_string();
        let proj_scope = ScopeTarget::Project {
            path: proj_path.clone(),
        };

        let initial_attrs = vec![
            SecretAttribute {
                key: "user".into(),
                value: "admin".into(),
            },
            SecretAttribute {
                key: "domain".into(),
                value: "db.internal".into(),
            },
            SecretAttribute {
                key: "ip".into(),
                value: "10.0.0.8".into(),
            },
        ];

        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "PROD_DB_PASS".into(),
                    value: "s3cr3t_pw_99".into(),
                    provider: None,
                    description: Some("生产库凭据".into()),
                    attributes: initial_attrs.clone(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();

        let list = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].description.as_deref(), Some("生产库凭据"));
        assert_eq!(list[0].attributes, initial_attrs);
        assert!(!list[0].is_plain);
        assert_eq!(list[0].plain_value, None);

        // `fnox list --sources` sees structured attributes without decrypting
        let list_out = runner
            .exec_fnox(
                None,
                Some(Path::new(&proj_path)),
                &["list", "--sources"],
                None,
                false,
            )
            .unwrap();
        assert_eq!(list_out.status_code, 0);
        assert!(list_out.stdout.contains("user=admin"));
        assert!(list_out.stdout.contains("ip=10.0.0.8"));
        assert!(!list_out.stdout.contains("s3cr3t_pw_99"));

        // Update metadata attributes only without altering encrypted value
        let updated_attrs = vec![
            SecretAttribute {
                key: "用户名".into(),
                value: "dba|ops".into(),
            },
            SecretAttribute {
                key: "ip".into(),
                value: "10.0.0.9".into(),
            },
        ];
        config_editor::update_secret_metadata(
            Path::new(&list[0].source_path),
            "default",
            "PROD_DB_PASS",
            None,
            &updated_attrs,
            Some("error".into()),
            None,
        )
        .unwrap();

        let list2 = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        assert_eq!(list2[0].description, None);
        assert_eq!(list2[0].attributes, updated_attrs);
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "default", "PROD_DB_PASS")
                .unwrap(),
            "s3cr3t_pw_99"
        );

        // Updating secret value with cleared description + attributes removes description field
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "PROD_DB_PASS".into(),
                    value: "s3cr3t_pw_100".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();

        let list3 = runner
            .list_secrets_metadata(None, &proj_scope, "default")
            .unwrap();
        assert_eq!(list3[0].description, None);
        assert!(list3[0].attributes.is_empty());
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "default", "PROD_DB_PASS")
                .unwrap(),
            "s3cr3t_pw_100"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_rfc3339_and_enrich_audit_entries_distinguishes_origins() {
        assert_eq!(parse_rfc3339_utc_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_utc_ms("2024-02-29T12:30:45.123Z"),
            Some(1_709_209_845_123)
        );
        assert_eq!(
            parse_rfc3339_utc_ms("2024-02-29T20:30:45.123+08:00"),
            Some(1_709_209_845_123)
        );

        let global_dir = Path::new("/tmp/fnox-global-cfg");
        let tracking_since = 1_709_210_000_000;
        let desktop_events = vec![DesktopAuditEvent {
            start_ms: 1_709_210_005_000,
            end_ms: 1_709_210_005_050,
            secret: "JWT_SECRET".into(),
            action: "copy".into(),
        }];

        let make_raw = |ts: &str, cmd: &str, cfg: &str| AuditEntry {
            ts: ts.into(),
            command: cmd.into(),
            profile: vec!["default".into()],
            config: cfg.into(),
            secret: "JWT_SECRET".into(),
            provider: "age".into(),
            cached: false,
            origin: String::new(),
            desktop_action: None,
            scope_label: String::new(),
        };

        let raw = vec![
            // 1. Before tracking started -> legacy_get
            make_raw(
                "2024-02-29T12:33:10.000Z",
                "get",
                "/tmp/fnox-global-cfg/config.toml",
            ),
            // 2. Matches desktop copy event (1-to-1)
            make_raw(
                "2024-02-29T12:33:25.020Z",
                "get",
                "/tmp/my-service/fnox.toml",
            ),
            // 3. Same secret shortly after, but event already consumed -> cli_get
            make_raw(
                "2024-02-29T12:33:25.100Z",
                "get",
                "/tmp/my-service/fnox.toml",
            ),
            // 4. exec & mcp
            make_raw("2024-02-29T12:33:30.000Z", "exec", "/tmp/my-service/fnox.toml"),
            make_raw("2024-02-29T12:33:35.000Z", "mcp", "/tmp/my-service/fnox.toml"),
        ];

        let enriched = enrich_audit_entries(raw, global_dir, tracking_since, &desktop_events);
        assert_eq!(enriched[0].origin, "legacy_get");
        assert_eq!(enriched[0].scope_label, "全局");

        assert_eq!(enriched[1].origin, "desktop");
        assert_eq!(enriched[1].desktop_action.as_deref(), Some("copy"));
        assert_eq!(enriched[1].scope_label, "my-service");

        assert_eq!(enriched[2].origin, "cli_get");
        assert_eq!(enriched[2].desktop_action, None);

        assert_eq!(enriched[3].origin, "exec");
        assert_eq!(enriched[4].origin, "mcp");
    }

    #[test]
    fn isolated_audit_distinguishes_desktop_from_cli_get() {
        use crate::app_store::{now_unix_ms, AppStore};

        let (root, runner) = isolated_runner("audit_origin");
        let status = runner.system_status(None);
        if !status.fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();
        let proj_path = root.join("demo-app");
        fs::create_dir_all(&proj_path).unwrap();
        let proj_scope = ScopeTarget::Project {
            path: proj_path.to_string_lossy().to_string(),
        };

        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "JWT_SECRET".into(),
                    value: "super_secret_jwt".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();

        let mut store = AppStore::load_or_default(&root.join("app_data")).unwrap();

        // 1. Desktop reveal recorded in AppStore
        let t0 = now_unix_ms();
        let revealed = runner
            .reveal_secret_single(None, &proj_scope, "default", "JWT_SECRET")
            .unwrap();
        let t1 = now_unix_ms();
        assert_eq!(revealed, "super_secret_jwt");
        store
            .record_desktop_reveal(t0, t1, "JWT_SECRET", "reveal")
            .unwrap();

        // 2. Direct CLI `fnox get` without recording desktop event
        let cli_out = runner
            .exec_fnox(None, Some(&proj_path), &["get", "JWT_SECRET"], None, false)
            .unwrap();
        assert_eq!(cli_out.status_code, 0);

        // 3. `fnox exec`
        let exec_out = runner
            .exec_fnox(
                None,
                Some(&proj_path),
                &["exec", "--only", "JWT_SECRET", "--", "true"],
                None,
                false,
            )
            .unwrap();
        assert_eq!(exec_out.status_code, 0);

        let (since, events) = store.desktop_audit_snapshot();
        let all = runner
            .query_audit_logs_enriched(
                None,
                &AuditQueryRequest {
                    scope: proj_scope.clone(),
                    secret: Some("JWT_SECRET".into()),
                    command: None,
                    provider: None,
                    limit: Some(20),
                },
                since,
                &events,
            )
            .unwrap();

        assert_eq!(all.len(), 3);
        assert_eq!(all[0].origin, "exec");
        assert_eq!(all[0].scope_label, "demo-app");
        assert_eq!(all[1].origin, "cli_get");
        assert_eq!(all[2].origin, "desktop");
        assert_eq!(all[2].desktop_action.as_deref(), Some("reveal"));

        let desktop_only = runner
            .query_audit_logs_enriched(
                None,
                &AuditQueryRequest {
                    scope: proj_scope.clone(),
                    secret: Some("JWT_SECRET".into()),
                    command: Some("desktop".into()),
                    provider: None,
                    limit: Some(20),
                },
                since,
                &events,
            )
            .unwrap();
        assert_eq!(desktop_only.len(), 1);
        assert_eq!(desktop_only[0].origin, "desktop");

        let cli_get_only = runner
            .query_audit_logs_enriched(
                None,
                &AuditQueryRequest {
                    scope: proj_scope,
                    secret: Some("JWT_SECRET".into()),
                    command: Some("cli_get".into()),
                    provider: None,
                    limit: Some(20),
                },
                since,
                &events,
            )
            .unwrap();
        assert_eq!(cli_get_only.len(), 1);
        assert_eq!(cli_get_only[0].origin, "cli_get");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn trim_audit_log_if_needed_respects_threshold_and_keeps_latest_lines() {
        let (root, _runner) = isolated_runner("trim_audit");
        let log_path = root.join("audit.log");
        let mut initial = String::new();
        for i in 0..50 {
            initial.push_str(&format!(
                "{{\"ts\":\"2026-12-10T14:00:{i:02}.000Z\",\"command\":\"exec\",\"profile\":[\"default\"],\"config\":\"/tmp/fnox.toml\",\"secret\":\"KEY_{i:02}\",\"provider\":\"age\",\"cached\":false}}\n"
            ));
        }
        fs::write(&log_path, &initial).unwrap();

        // Under threshold: no-op
        assert!(!trim_audit_log_if_needed(&log_path, 1024 * 1024, 10).unwrap());
        let unchanged = fs::read_to_string(&log_path).unwrap();
        assert_eq!(unchanged.lines().count(), 50);

        // Over threshold: keep last 10 lines atomically
        assert!(trim_audit_log_if_needed(&log_path, 100, 10).unwrap());
        let trimmed = fs::read_to_string(&log_path).unwrap();
        assert!(trimmed.ends_with('\n'));
        let kept_lines: Vec<&str> = trimmed.lines().collect();
        assert_eq!(kept_lines.len(), 10);

        for (idx, line) in kept_lines.iter().enumerate() {
            let parsed: AuditEntry = serde_json::from_str(line).unwrap();
            assert_eq!(parsed.secret, format!("KEY_{:02}", 40 + idx));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn runner_cache_populates_and_invalidates_cleanly() {
        let (root, runner) = isolated_runner("cache_lifecycle");
        let first = runner.system_status(None);
        if !first.fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        {
            let guard = runner.cache.lock().unwrap();
            assert!(guard.resolved_binary.is_some());
            assert!(guard.cli_in_path.is_some());
            assert!(guard.version.is_some());
        }

        let second = runner.system_status(None);
        assert_eq!(first.fnox_path, second.fnox_path);
        assert_eq!(first.fnox_version, second.fnox_version);
        assert_eq!(first.cli_in_path, second.cli_in_path);

        runner.invalidate_cache();
        {
            let guard = runner.cache.lock().unwrap();
            assert!(guard.resolved_binary.is_none());
            assert!(guard.cli_in_path.is_none());
            assert!(guard.version.is_none());
        }

        let third = runner.system_status(None);
        assert_eq!(first.fnox_path, third.fnox_path);
        assert_eq!(first.fnox_version, third.fnox_version);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parallel_load_scope_bundle_classifies_global_project_and_local_sources() {
        let (root, runner) = isolated_runner("parallel_bundle");
        if !runner.system_status(None).fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();
        let proj_path = root.join("proj");
        let proj_scope = ScopeTarget::Project {
            path: proj_path.to_string_lossy().to_string(),
        };

        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: ScopeTarget::Global,
                    target_file: TargetConfigFile::Global,
                    profile: "default".into(),
                    key: "GLOBAL_VAR".into(),
                    value: "g_val".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: true,
                },
            )
            .unwrap();
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "PROJECT_VAR".into(),
                    value: "p_val".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectLocal,
                    profile: "default".into(),
                    key: "LOCAL_VAR".into(),
                    value: "l_val".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: true,
                },
            )
            .unwrap();

        let global_bundle = runner
            .load_scope_bundle(None, &ScopeTarget::Global, "default")
            .unwrap();
        assert!(global_bundle.overview.initialized);
        assert_eq!(global_bundle.secrets.len(), 1);
        assert_eq!(global_bundle.secrets[0].key, "GLOBAL_VAR");
        assert_eq!(global_bundle.secrets[0].source_kind, "global");
        assert!(!global_bundle.providers.is_empty());

        let proj_bundle = runner
            .load_scope_bundle(None, &proj_scope, "default")
            .unwrap();
        assert!(proj_bundle.overview.initialized);
        assert_eq!(proj_bundle.overview.secret_count, 3);
        assert!(proj_bundle
            .overview
            .profiles
            .iter()
            .any(|p| p.name == "default"));

        let kind_of = |key: &str| {
            proj_bundle
                .secrets
                .iter()
                .find(|s| s.key == key)
                .map(|s| s.source_kind.as_str())
                .unwrap()
        };
        assert_eq!(kind_of("GLOBAL_VAR"), "global");
        assert_eq!(kind_of("PROJECT_VAR"), "project");
        assert_eq!(kind_of("LOCAL_VAR"), "local");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn enrich_audit_entries_resolves_global_and_project_scope_labels_consistently() {
        let (root, _runner) = isolated_runner("audit_scope_cache");
        let global_dir = root.join("global_cfg");
        let proj_dir = root.join("alpha-service");
        fs::create_dir_all(&global_dir).unwrap();
        fs::create_dir_all(&proj_dir).unwrap();

        let global_cfg = global_dir.join("config.toml").to_string_lossy().to_string();
        let proj_cfg = proj_dir.join("fnox.toml").to_string_lossy().to_string();

        let make_entry = |cfg: &str| AuditEntry {
            ts: "2026-12-10T10:00:00Z".into(),
            command: "exec".into(),
            profile: vec!["default".into()],
            config: cfg.into(),
            secret: "API_KEY".into(),
            provider: "age".into(),
            cached: false,
            origin: String::new(),
            desktop_action: None,
            scope_label: String::new(),
        };

        let raw = vec![
            make_entry(&global_cfg),
            make_entry(&proj_cfg),
            make_entry(&global_cfg),
            make_entry(&proj_cfg),
            make_entry(""),
        ];
        let enriched = enrich_audit_entries(raw, &global_dir, 0, &[]);
        assert_eq!(enriched[0].scope_label, "全局");
        assert_eq!(enriched[1].scope_label, "alpha-service");
        assert_eq!(enriched[2].scope_label, "全局");
        assert_eq!(enriched[3].scope_label, "alpha-service");
        assert_eq!(enriched[4].scope_label, "—");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn isolated_validation_leading_dash_flags_dotenv_bom_and_dot_config() {
        let (root, runner) = isolated_runner("validation_and_edge_cases");
        if !runner.system_status(None).fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();
        let proj_path = root.join("proj");
        let proj_str = proj_path.to_string_lossy().to_string();
        let proj_scope = ScopeTarget::Project {
            path: proj_str.clone(),
        };

        // 1. Invalid names & whitespace-only values must fail BEFORE creating fnox.toml
        for bad_name in ["密码", "1ABC", "MY-KEY", "MY.KEY", "-DASH"] {
            let res = runner.set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: bad_name.into(),
                    value: "val123".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            );
            assert!(res.is_err(), "{bad_name} should be rejected");
            assert!(
                !proj_path.join("fnox.toml").exists(),
                "failed validation for {bad_name} must not create fnox.toml"
            );
        }

        let ws_res = runner.set_secret(
            None,
            &SetSecretRequest {
                scope: proj_scope.clone(),
                target_file: TargetConfigFile::ProjectMain,
                profile: "default".into(),
                key: "VALID_KEY".into(),
                value: "   \t\n ".into(),
                provider: None,
                description: None,
                attributes: Vec::new(),
                if_missing: Some("error".into()),
                url: None,
                default_value: None,
                as_plain: false,
            },
        );
        assert!(ws_res.is_err());
        assert!(!proj_path.join("fnox.toml").exists());

        // 2. Leading-dash description / default_value / audit secret filter work safely
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "DASH_META_KEY".into(),
                    value: "secret_v1".into(),
                    provider: None,
                    description: Some("-leading note".into()),
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: Some("-fallback".into()),
                    as_plain: false,
                },
            )
            .unwrap();

        let revealed = runner
            .reveal_secret_single(None, &proj_scope, "default", "DASH_META_KEY")
            .unwrap();
        assert_eq!(revealed, "secret_v1");

        let audit_res = runner.query_audit_logs(
            None,
            &AuditQueryRequest {
                scope: proj_scope.clone(),
                secret: Some("-filter".into()),
                command: None,
                provider: None,
                limit: Some(10),
            },
        );
        assert!(audit_res.is_ok());

        // 3. Dotenv rejects invalid keys cleanly and handles UTF-8 BOM + export\tKEY=VAL
        let bad_imp = runner.import_dotenv(
            None,
            &ImportDotenvRequest {
                scope: proj_scope.clone(),
                target_file: TargetConfigFile::ProjectLocal,
                profile: "default".into(),
                provider: None,
                dotenv_content: "GOOD_KEY=1\n密码=2\nMY-KEY=3\n".into(),
                plain_keys: vec![],
            },
        );
        assert!(bad_imp.is_err());
        assert!(!proj_path.join("fnox.local.toml").exists());

        let good_imp = runner
            .import_dotenv(
                None,
                &ImportDotenvRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectLocal,
                    profile: "default".into(),
                    provider: None,
                    dotenv_content: "\u{feff}BOM_KEY=bom_val\nexport\tTAB_KEY=tab_val\n".into(),
                    plain_keys: vec!["TAB_KEY".into()],
                },
            )
            .unwrap();
        assert_eq!(good_imp.imported_count, 2);
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "default", "BOM_KEY")
                .unwrap(),
            "bom_val"
        );
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "default", "TAB_KEY")
                .unwrap(),
            "tab_val"
        );

        // 4. Dot-prefixed .fnox.toml works for set_secret & remove_secret
        let dot_proj = root.join("dot_proj");
        fs::create_dir_all(&dot_proj).unwrap();
        fs::write(dot_proj.join(".fnox.toml"), "[secrets]\n").unwrap();
        let dot_scope = ScopeTarget::Project {
            path: dot_proj.to_string_lossy().to_string(),
        };

        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: dot_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "default".into(),
                    key: "DOT_CONFIG_KEY".into(),
                    value: "dot_val".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();
        assert!(!dot_proj.join("fnox.toml").exists());
        assert_eq!(
            runner
                .reveal_secret_single(None, &dot_scope, "default", "DOT_CONFIG_KEY")
                .unwrap(),
            "dot_val"
        );
        runner
            .remove_secret(
                None,
                &dot_scope,
                TargetConfigFile::ProjectMain,
                "default",
                "DOT_CONFIG_KEY",
            )
            .unwrap();
        let list_after_rm = runner
            .list_secrets_metadata(None, &dot_scope, "default")
            .unwrap();
        assert!(list_after_rm.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn isolated_rename_secret_global_local_profile_and_conflicts() {
        let (root, runner) = isolated_runner("rename_secret");
        if !runner.system_status(None).fnox_found {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        config_editor::quick_setup_global(&runner.global_config_dir(), "age", false).unwrap();

        // 1. Global age secret rename: preserves plaintext, description, attributes & TOML comments
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: ScopeTarget::Global,
                    target_file: TargetConfigFile::Global,
                    profile: "default".into(),
                    key: "OLD_GLOBAL_KEY".into(),
                    value: "global_secret_val".into(),
                    provider: None,
                    description: Some("primary db".into()),
                    attributes: vec![crate::models::SecretAttribute {
                        key: "user".into(),
                        value: "alice".into(),
                    }],
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();
        let global_cfg_path = runner.global_config_file();
        let raw_before = fs::read_to_string(&global_cfg_path).unwrap();
        fs::write(&global_cfg_path, format!("# Keep global comment\n{raw_before}")).unwrap();

        runner
            .rename_secret(
                None,
                &RenameSecretRequest {
                    scope: ScopeTarget::Global,
                    target_file: TargetConfigFile::Global,
                    profile: "default".into(),
                    old_key: "OLD_GLOBAL_KEY".into(),
                    new_key: "NEW_GLOBAL_KEY".into(),
                },
            )
            .unwrap();

        let global_after = fs::read_to_string(&global_cfg_path).unwrap();
        assert!(global_after.contains("# Keep global comment"));
        let global_list = runner
            .list_secrets_metadata(None, &ScopeTarget::Global, "default")
            .unwrap();
        assert!(!global_list.iter().any(|s| s.key == "OLD_GLOBAL_KEY"));
        let renamed_global = global_list
            .iter()
            .find(|s| s.key == "NEW_GLOBAL_KEY")
            .unwrap();
        assert_eq!(renamed_global.description.as_deref(), Some("primary db"));
        assert_eq!(
            renamed_global.attributes,
            vec![crate::models::SecretAttribute {
                key: "user".into(),
                value: "alice".into(),
            }]
        );
        assert_eq!(
            runner
                .reveal_secret_single(None, &ScopeTarget::Global, "default", "NEW_GLOBAL_KEY")
                .unwrap(),
            "global_secret_val"
        );

        // 2. Project fnox.local.toml & non-default profile ("staging")
        let proj_path = root.join("proj");
        fs::create_dir_all(&proj_path).unwrap();
        let proj_scope = ScopeTarget::Project {
            path: proj_path.to_string_lossy().to_string(),
        };

        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectLocal,
                    profile: "default".into(),
                    key: "LOCAL_OLD".into(),
                    value: "local_val".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();
        runner
            .rename_secret(
                None,
                &RenameSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectLocal,
                    profile: "default".into(),
                    old_key: "LOCAL_OLD".into(),
                    new_key: "LOCAL_NEW".into(),
                },
            )
            .unwrap();
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "default", "LOCAL_NEW")
                .unwrap(),
            "local_val"
        );

        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "staging".into(),
                    key: "STG_OLD".into(),
                    value: "stg_val".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();
        runner
            .rename_secret(
                None,
                &RenameSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "staging".into(),
                    old_key: "STG_OLD".into(),
                    new_key: "STG_NEW".into(),
                },
            )
            .unwrap();
        assert_eq!(
            runner
                .reveal_secret_single(None, &proj_scope, "staging", "STG_NEW")
                .unwrap(),
            "stg_val"
        );

        // 3. Invalid new_key must fail before touching files
        let proj_main_before = fs::read_to_string(proj_path.join("fnox.toml")).unwrap();
        for bad_new in ["1BAD", "MY-KEY"] {
            let err_res = runner.rename_secret(
                None,
                &RenameSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "staging".into(),
                    old_key: "STG_NEW".into(),
                    new_key: bad_new.into(),
                },
            );
            assert!(err_res.is_err(), "{bad_new} should be rejected");
        }
        assert_eq!(
            fs::read_to_string(proj_path.join("fnox.toml")).unwrap(),
            proj_main_before
        );

        // 4. Same-file collision must fail
        runner
            .set_secret(
                None,
                &SetSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "staging".into(),
                    key: "STG_EXISTING".into(),
                    value: "other_val".into(),
                    provider: None,
                    description: None,
                    attributes: Vec::new(),
                    if_missing: Some("error".into()),
                    url: None,
                    default_value: None,
                    as_plain: false,
                },
            )
            .unwrap();
        let conflict_res = runner.rename_secret(
            None,
            &RenameSecretRequest {
                scope: proj_scope.clone(),
                target_file: TargetConfigFile::ProjectMain,
                profile: "staging".into(),
                old_key: "STG_NEW".into(),
                new_key: "STG_EXISTING".into(),
            },
        );
        assert!(conflict_res.is_err());

        // 5. No-op rename (old_key == new_key) returns Ok(())
        runner
            .rename_secret(
                None,
                &RenameSecretRequest {
                    scope: proj_scope.clone(),
                    target_file: TargetConfigFile::ProjectMain,
                    profile: "staging".into(),
                    old_key: "STG_NEW".into(),
                    new_key: "STG_NEW".into(),
                },
            )
            .unwrap();

        let _ = fs::remove_dir_all(&root);
    }
}
