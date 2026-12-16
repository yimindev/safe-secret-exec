use crate::models::{
    AuditConfig, GeneratedAgeIdentity, ProviderInfo, SecretAttribute, SecretMetadata,
};
use bech32::{Bech32, Hrp};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use toml_edit::{Array, DocumentMut, Item, Table, Value};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

#[derive(Debug, Default)]
pub struct ParsedConfig {
    pub default_provider: Option<String>,
    pub providers: Vec<ProviderInfo>,
    pub secrets: Vec<SecretMetadata>,
    pub raw_values: BTreeMap<String, String>,
    pub audit_enabled: Option<bool>,
    pub audit_path: Option<String>,
}

/// Atomically writes `content` to `path` using a same-directory temp file,
/// preserving restrictive permissions (0600 on Unix for new files).
pub fn atomic_write_file(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("Invalid config path without parent: {}", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;

    let existing_perms = fs::metadata(path).ok().map(|m| m.permissions());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.toml");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{nanos}"));

    let write_res = (|| -> Result<(), String> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600);

        let mut file = opts
            .open(&tmp_path)
            .map_err(|e| format!("Failed to create temp file {}: {e}", tmp_path.display()))?;
        file.write_all(content.as_bytes())
            .map_err(|e| format!("Failed to write temp file: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Failed to sync temp file: {e}"))?;
        drop(file);

        if let Some(perms) = existing_perms {
            let _ = fs::set_permissions(&tmp_path, perms);
        }
        fs::rename(&tmp_path, path)
            .map_err(|e| format!("Failed to replace {}: {e}", path.display()))?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

pub fn ensure_config_file_exists(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    atomic_write_file(path, "")
}

fn load_or_create_doc(path: &Path) -> Result<DocumentMut, String> {
    if !path.exists() {
        return Ok(DocumentMut::new());
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    raw.parse::<DocumentMut>()
        .map_err(|e| format!("Failed to parse TOML {}: {e}", path.display()))
}

fn item_as_table(item: &Item) -> Option<&Table> {
    match item {
        Item::Table(t) => Some(t),
        _ => None,
    }
}

fn value_to_string(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => Some(s.value().clone()),
        Value::Integer(i) => Some(i.value().to_string()),
        Value::Boolean(b) => Some(b.value().to_string()),
        Value::Float(f) => Some(f.value().to_string()),
        Value::Array(arr) => {
            let parts: Vec<String> = arr.iter().filter_map(value_to_string).collect();
            Some(parts.join(", "))
        }
        _ => None,
    }
}

fn item_field_str(table_like: &Item, key: &str) -> Option<String> {
    match table_like {
        Item::Table(t) => t.get(key).and_then(|v| v.as_value()).and_then(value_to_string),
        Item::Value(Value::InlineTable(it)) => it.get(key).and_then(value_to_string),
        _ => None,
    }
}

fn item_field_bool(table_like: &Item, key: &str) -> Option<bool> {
    match table_like {
        Item::Table(t) => t.get(key).and_then(|v| v.as_bool()),
        Item::Value(Value::InlineTable(it)) => it.get(key).and_then(|v| v.as_bool()),
        _ => None,
    }
}

fn collect_table_fields(item: &Item) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    match item {
        Item::Table(t) => {
            for (k, v) in t.iter() {
                if let Some(val) = v.as_value().and_then(value_to_string) {
                    map.insert(k.to_string(), val);
                }
            }
        }
        Item::Value(Value::InlineTable(it)) => {
            for (k, v) in it.iter() {
                if let Some(val) = value_to_string(v) {
                    map.insert(k.to_string(), val);
                }
            }
        }
        _ => {}
    }
    map
}

fn parse_providers_table(
    providers_item: &Item,
    default_provider: Option<&str>,
    source_path: &str,
    source_kind: &str,
    out: &mut Vec<ProviderInfo>,
) {
    let Some(table) = item_as_table(providers_item) else {
        return;
    };
    for (name, item) in table.iter() {
        let mut fields = collect_table_fields(item);
        let provider_type = fields
            .remove("type")
            .unwrap_or_else(|| "unknown".to_string());
        let touch_id = fields
            .get("touch_id")
            .map(|v| v == "true")
            .unwrap_or(false);
        out.push(ProviderInfo {
            name: name.to_string(),
            provider_type,
            is_default: default_provider == Some(name),
            source_path: source_path.to_string(),
            source_kind: source_kind.to_string(),
            fields,
            touch_id,
        });
    }
}

pub fn is_valid_secret_name(key: &str) -> bool {
    let bytes = key.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && rest.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

pub fn validate_secret_name(key: &str) -> Result<(), String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err("请输入名称。".into());
    }
    if !is_valid_secret_name(trimmed) {
        return Err(format!(
            "名称 '{trimmed}' 格式无效：仅支持英文字母、数字和下划线，且必须以字母或下划线开头。"
        ));
    }
    Ok(())
}

pub fn validate_if_missing(val: &str) -> Result<(), String> {
    let trimmed = val.trim();
    if matches!(trimmed, "error" | "warn" | "ignore") {
        Ok(())
    } else {
        Err(format!(
            "缺失策略 '{trimmed}' 无效：仅支持 error、warn 或 ignore。"
        ))
    }
}

pub fn validate_http_url(val: &str) -> Result<(), String> {
    let trimmed = val.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"));
    let Some(after_scheme) = rest else {
        return Err(format!("URL '{trimmed}' 无效：必须以 http:// 或 https:// 开头。"));
    };
    if after_scheme.is_empty()
        || after_scheme.starts_with('/')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!("URL '{trimmed}' 格式无效，请检查域名和路径。"));
    }
    Ok(())
}

pub fn is_valid_attribute_key(key: &str) -> bool {
    let trimmed = key.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= 48
        && trimmed
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn normalize_single_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;
    for ch in input.trim().chars() {
        if matches!(ch, '\r' | '\n') {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = ch.is_whitespace();
        }
    }
    out.trim().to_string()
}

fn escape_segment(input: &str) -> String {
    let single_line = normalize_single_line(input);
    let mut out = String::with_capacity(single_line.len());
    for ch in single_line.chars() {
        match ch {
            '\\' => out.push_str(r"\\"),
            '|' => out.push_str(r"\|"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if next == '\\' || next == '|' {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

fn split_unescaped_pipes(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '|' {
            parts.push(&input[start..idx]);
            start = idx + 1;
        }
    }
    parts.push(&input[start..]);
    parts
}

pub fn parse_description_and_attributes(
    raw: Option<&str>,
) -> (Option<String>, Vec<SecretAttribute>) {
    let Some(raw_str) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (None, Vec::new());
    };

    let segments = split_unescaped_pipes(raw_str);
    let mut rev_attrs = Vec::new();
    let mut split_idx = segments.len();

    for (idx, seg) in segments.iter().enumerate().rev() {
        let seg_trimmed = seg.trim();
        let Some((lhs, rhs)) = seg_trimmed.split_once('=') else {
            break;
        };
        let key = lhs.trim();
        if !is_valid_attribute_key(key) {
            break;
        }
        let val = unescape_segment(rhs.trim());
        if val.is_empty() {
            break;
        }
        rev_attrs.push(SecretAttribute {
            key: key.to_string(),
            value: val,
        });
        split_idx = idx;
    }

    if rev_attrs.is_empty() {
        return (Some(raw_str.to_string()), Vec::new());
    }

    rev_attrs.reverse();
    let left_raw = segments[..split_idx]
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    let note = if left_raw.is_empty() {
        None
    } else {
        let unescaped = unescape_segment(&left_raw);
        let cleaned = unescaped.trim();
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned.to_string())
        }
    };
    (note, rev_attrs)
}

pub fn compose_description(
    note: Option<&str>,
    attributes: &[SecretAttribute],
) -> Result<Option<String>, String> {
    let cleaned_note = note
        .map(normalize_single_line)
        .filter(|s| !s.is_empty());

    let mut cleaned_attrs = Vec::new();
    for attr in attributes {
        let k = attr.key.trim();
        let v = normalize_single_line(&attr.value);
        if k.is_empty() && v.is_empty() {
            continue;
        }
        if k.is_empty() || v.is_empty() {
            return Err("关联属性的键和值都需要填写。".into());
        }
        if !is_valid_attribute_key(k) {
            return Err(format!(
                "属性名 '{k}' 格式无效，仅支持字母、数字、中文及 _ - ."
            ));
        }
        cleaned_attrs.push(SecretAttribute {
            key: k.to_string(),
            value: v,
        });
    }

    if cleaned_attrs.is_empty() {
        return Ok(cleaned_note);
    }

    let mut parts = Vec::with_capacity(cleaned_attrs.len() + 1);
    if let Some(n) = cleaned_note {
        parts.push(escape_segment(&n));
    }
    for attr in &cleaned_attrs {
        parts.push(format!("{}={}", attr.key, escape_segment(&attr.value)));
    }
    Ok(Some(parts.join(" | ")))
}

fn parse_secrets_table(
    secrets_item: &Item,
    source_path: &str,
    source_kind: &str,
    out: &mut Vec<SecretMetadata>,
    raw_values: &mut BTreeMap<String, String>,
) {
    let Some(table) = item_as_table(secrets_item) else {
        return;
    };
    for (key, item) in table.iter() {
        // NEVER expose ciphertext/remote `value` in SecretMetadata here;
        // fnox_cli resolves provider types across the config hierarchy and only populates
        // `plain_value` for verified `plain` entries.
        if let Some(raw_val) = item_field_str(item, "value") {
            raw_values.insert(key.to_string(), raw_val);
        }
        let provider = item_field_str(item, "provider");
        let raw_description = item_field_str(item, "description");
        let (description, attributes) =
            parse_description_and_attributes(raw_description.as_deref());
        let if_missing = item_field_str(item, "if_missing");
        let default_value = item_field_str(item, "default");
        let url = item_field_str(item, "url");
        let as_file = item_field_bool(item, "as_file").unwrap_or(false);
        let env_injectable = item_field_bool(item, "env").unwrap_or(true);
        out.push(SecretMetadata {
            key: key.to_string(),
            provider,
            description,
            attributes,
            if_missing,
            default_value,
            url,
            as_file,
            env_injectable,
            source_path: source_path.to_string(),
            source_kind: source_kind.to_string(),
            is_plain: false,
            plain_value: None,
        });
    }
}

pub fn inspect_config_file(
    path: &Path,
    source_kind: &str,
    profile: &str,
) -> Result<ParsedConfig, String> {
    if !path.exists() {
        return Ok(ParsedConfig::default());
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let doc = raw
        .parse::<DocumentMut>()
        .map_err(|e| format!("Failed to parse {}: {e}", path.display()))?;

    let source_path = path.to_string_lossy().to_string();
    let mut parsed = ParsedConfig::default();

    let top_default = doc
        .get("default_provider")
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    parsed.default_provider = top_default.clone();

    if let Some(providers_item) = doc.get("providers") {
        parse_providers_table(
            providers_item,
            top_default.as_deref(),
            &source_path,
            source_kind,
            &mut parsed.providers,
        );
    }

    if let Some(secrets_item) = doc.get("secrets") {
        parse_secrets_table(
            secrets_item,
            &source_path,
            source_kind,
            &mut parsed.secrets,
            &mut parsed.raw_values,
        );
    }

    if let Some(profiles_table) = doc.get("profiles").and_then(item_as_table) {
        if let Some(p_table) = profiles_table.get(profile).and_then(item_as_table) {
            let prof_default = p_table
                .get("default_provider")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned)
                .or_else(|| parsed.default_provider.clone());
            if prof_default.is_some() {
                parsed.default_provider = prof_default.clone();
            }
            if let Some(p_providers) = p_table.get("providers") {
                parse_providers_table(
                    p_providers,
                    prof_default.as_deref(),
                    &source_path,
                    source_kind,
                    &mut parsed.providers,
                );
            }
            if let Some(p_secrets) = p_table.get("secrets") {
                parse_secrets_table(
                    p_secrets,
                    &source_path,
                    source_kind,
                    &mut parsed.secrets,
                    &mut parsed.raw_values,
                );
            }
        }
    }

    if let Some(audit_table) = doc.get("audit").and_then(item_as_table) {
        parsed.audit_enabled = audit_table.get("enabled").and_then(|i| i.as_bool());
        parsed.audit_path = audit_table
            .get("path")
            .and_then(|i| i.as_str())
            .map(ToOwned::to_owned);
    }

    Ok(parsed)
}

fn ensure_subtable<'a>(root: &'a mut Table, key: &str) -> &'a mut Table {
    if !root.contains_key(key) || !root[key].is_table() {
        let mut t = Table::new();
        t.set_implicit(true);
        root[key] = Item::Table(t);
    }
    root[key]
        .as_table_mut()
        .expect("ensured subtable is a Table")
}

fn set_top_level_key(doc: &mut DocumentMut, key: &str, value: Value) {
    doc[key] = Item::Value(value);
}

fn write_provider_fields(
    entry: &mut Table,
    provider_type: &str,
    fields: &BTreeMap<String, String>,
) {
    entry.clear();
    entry["type"] = toml_edit::value(provider_type);
    for (k, v) in fields {
        let val_trimmed = v.trim();
        if val_trimmed.is_empty() {
            continue;
        }
        if k == "touch_id" {
            entry[k] = toml_edit::value(val_trimmed == "true");
        } else if k == "recipients" {
            let mut arr = Array::new();
            for item in val_trimmed
                .split([',', '\n'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                arr.push(item);
            }
            entry[k] = Item::Value(Value::Array(arr));
        } else {
            entry[k] = toml_edit::value(val_trimmed);
        }
    }
}

#[cfg(test)]
pub fn upsert_provider(
    path: &Path,
    profile: &str,
    name: &str,
    provider_type: &str,
    fields: &BTreeMap<String, String>,
    set_default: bool,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Provider name cannot be empty.".into());
    }
    let mut doc = load_or_create_doc(path)?;

    if profile == "default" || profile.is_empty() {
        if set_default {
            set_top_level_key(&mut doc, "default_provider", Value::from(name));
        }
        let providers = ensure_subtable(doc.as_table_mut(), "providers");
        let entry = ensure_subtable(providers, name);
        write_provider_fields(entry, provider_type, fields);
    } else {
        let profiles = ensure_subtable(doc.as_table_mut(), "profiles");
        let prof_table = ensure_subtable(profiles, profile);
        if set_default {
            prof_table["default_provider"] = toml_edit::value(name);
        }
        let providers = ensure_subtable(prof_table, "providers");
        let entry = ensure_subtable(providers, name);
        write_provider_fields(entry, provider_type, fields);
    }

    atomic_write_file(path, &doc.to_string())
}

pub fn remove_provider(path: &Path, profile: &str, name: &str) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Config file does not exist: {}", path.display()));
    }
    let mut doc = load_or_create_doc(path)?;
    if profile == "default" || profile.is_empty() {
        if let Some(providers) = doc.get_mut("providers").and_then(|i| i.as_table_mut()) {
            providers.remove(name);
        }
        if doc.get("default_provider").and_then(|v| v.as_str()) == Some(name) {
            let leading_comment = doc
                .key("default_provider")
                .and_then(|k| k.leaf_decor().prefix())
                .and_then(|raw| raw.as_str())
                .unwrap_or("")
                .to_string();
            doc.remove("default_provider");
            if !leading_comment.is_empty() {
                let existing = doc
                    .decor()
                    .prefix()
                    .and_then(|r| r.as_str())
                    .unwrap_or("")
                    .to_string();
                doc.decor_mut()
                    .set_prefix(format!("{existing}{leading_comment}"));
            }
        }
    } else if let Some(prof) = doc
        .get_mut("profiles")
        .and_then(|i| i.as_table_mut())
        .and_then(|t| t.get_mut(profile))
        .and_then(|i| i.as_table_mut())
    {
        if let Some(providers) = prof.get_mut("providers").and_then(|i| i.as_table_mut()) {
            providers.remove(name);
        }
        if prof.get("default_provider").and_then(|v| v.as_str()) == Some(name) {
            prof.remove("default_provider");
        }
    }
    atomic_write_file(path, &doc.to_string())
}

/// Pure-Rust classic X25519 `age.txt` identity generation & inspection.
/// Zero external `age-keygen` CLI dependency; compatible with `fnox 1.51.0`.
pub fn generate_age_identity(config_dir: &Path) -> Result<GeneratedAgeIdentity, String> {
    fs::create_dir_all(config_dir)
        .map_err(|e| format!("Failed to create {}: {e}", config_dir.display()))?;
    let key_file = config_dir.join("age.txt");

    if key_file.exists() {
        let raw = fs::read_to_string(&key_file)
            .map_err(|e| format!("Failed to read {}: {e}", key_file.display()))?;
        for line in raw.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("# public key:") {
                let candidate = rest.trim();
                if candidate.starts_with("age1pq1") {
                    return Err(
                        "Existing age.txt uses post-quantum key (age1pq1...), which fnox 1.51.0 cannot parse yet."
                            .into(),
                    );
                }
                if candidate.starts_with("age1") {
                    return Ok(GeneratedAgeIdentity {
                        key_file: key_file.to_string_lossy().to_string(),
                        public_recipient: candidate.to_string(),
                    });
                }
            }
        }
        // Fallback: derive public recipient from AGE-SECRET-KEY-1... line
        for line in raw.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("AGE-SECRET-KEY-PQ-") {
                return Err(
                    "Existing age.txt uses post-quantum key (AGE-SECRET-KEY-PQ-), which fnox 1.51.0 cannot parse yet."
                        .into(),
                );
            }
            if line.starts_with("AGE-SECRET-KEY-1") {
                let (_hrp, bytes) = bech32::decode(line)
                    .map_err(|e| format!("Failed to decode age secret key: {e}"))?;
                let raw_arr: [u8; 32] = bytes
                    .try_into()
                    .map_err(|_| "Invalid X25519 age secret key length".to_string())?;
                let secret = StaticSecret::from(raw_arr);
                let public = PublicKey::from(&secret);
                let pub_hrp = Hrp::parse("age").map_err(|e| e.to_string())?;
                let public_recipient = bech32::encode::<Bech32>(pub_hrp, public.as_bytes())
                    .map_err(|e| format!("Failed to encode age public key: {e}"))?;
                return Ok(GeneratedAgeIdentity {
                    key_file: key_file.to_string_lossy().to_string(),
                    public_recipient,
                });
            }
        }
        return Err(format!(
            "No valid X25519 age key found in {}",
            key_file.display()
        ));
    }

    let mut raw_bytes = Zeroizing::new([0u8; 32]);
    getrandom::fill(raw_bytes.as_mut())
        .map_err(|e| format!("Failed to generate OS entropy for age key: {e}"))?;
    let secret = StaticSecret::from(*raw_bytes);
    let public = PublicKey::from(&secret);

    let sec_hrp = Hrp::parse("age-secret-key-").map_err(|e| e.to_string())?;
    let pub_hrp = Hrp::parse("age").map_err(|e| e.to_string())?;

    let secret_str = Zeroizing::new(
        bech32::encode::<Bech32>(sec_hrp, secret.as_bytes())
            .map_err(|e| format!("Failed to encode age secret key: {e}"))?
            .to_uppercase(),
    );
    let public_recipient = bech32::encode::<Bech32>(pub_hrp, public.as_bytes())
        .map_err(|e| format!("Failed to encode age public key: {e}"))?;

    let content = Zeroizing::new(format!(
        "# public key: {public_recipient}\n{}\n",
        secret_str.as_str()
    ));
    atomic_write_file(&key_file, &content)?;

    Ok(GeneratedAgeIdentity {
        key_file: key_file.to_string_lossy().to_string(),
        public_recipient,
    })
}

/// Initializes or updates the global fnox baseline (`config.toml`) with zero-jargon defaults:
/// - Default local encrypted file (`age`, pure-Rust X25519 keygen) OR `keychain` (optional Touch ID)
/// - Secure-by-default `[mcp]` (if absent: `tools = ["exec"]`, `redact_output = true`, omitting `get_secret`)
/// - `[audit]` enabled (if absent)
pub fn quick_setup_global(
    config_dir: &Path,
    storage_mode: &str,
    touch_id: bool,
) -> Result<String, String> {
    configure_builtin_provider(config_dir, storage_mode, touch_id, true)
}

fn find_provider_by_type(doc: &DocumentMut, target_type: &str) -> Option<(String, Option<String>)> {
    let providers = doc.get("providers").and_then(item_as_table)?;
    for (name, item) in providers.iter() {
        if item_field_str(item, "type").as_deref() == Some(target_type) {
            let service = item_field_str(item, "service");
            return Some((name.to_string(), service));
        }
    }
    None
}

pub fn configure_builtin_provider(
    config_dir: &Path,
    storage_mode: &str,
    touch_id: bool,
    set_default: bool,
) -> Result<String, String> {
    fs::create_dir_all(config_dir)
        .map_err(|e| format!("Failed to create {}: {e}", config_dir.display()))?;
    let global_config = config_dir.join("config.toml");
    let mut doc = load_or_create_doc(&global_config)?;

    let has_default = doc
        .get("default_provider")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let should_set_default = set_default || !has_default;

    match storage_mode {
        "age" => {
            let existing = find_provider_by_type(&doc, "age").map(|(n, _)| n);
            let prov_name = existing.unwrap_or_else(|| "age".to_string());
            if !doc
                .get("providers")
                .and_then(item_as_table)
                .is_some_and(|t| t.contains_key(&prov_name))
            {
                let identity = generate_age_identity(config_dir)?;
                let providers = ensure_subtable(doc.as_table_mut(), "providers");
                let entry = ensure_subtable(providers, &prov_name);
                let mut fields = BTreeMap::new();
                fields.insert("recipients".into(), identity.public_recipient);
                write_provider_fields(entry, "age", &fields);
            }
            if should_set_default {
                set_top_level_key(&mut doc, "default_provider", Value::from(prov_name.as_str()));
            }
        }
        "keychain" => {
            let (prov_name, existing_service) = find_provider_by_type(&doc, "keychain")
                .unwrap_or_else(|| ("keychain".to_string(), None));
            let providers = ensure_subtable(doc.as_table_mut(), "providers");
            let entry = ensure_subtable(providers, &prov_name);
            let mut fields = BTreeMap::new();
            fields.insert(
                "service".into(),
                existing_service
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "fnox".into()),
            );
            if touch_id {
                fields.insert("touch_id".into(), "true".into());
            }
            write_provider_fields(entry, "keychain", &fields);
            if should_set_default {
                set_top_level_key(&mut doc, "default_provider", Value::from(prov_name.as_str()));
            }
        }
        other => {
            return Err(format!("Unsupported default storage mode: {other}"));
        }
    }

    if !doc.contains_key("mcp") {
        let mcp = ensure_subtable(doc.as_table_mut(), "mcp");
        mcp.set_implicit(false);
        let mut tools = Array::new();
        tools.push("exec");
        mcp["tools"] = Item::Value(Value::Array(tools));
        mcp["redact_output"] = toml_edit::value(true);
        mcp["exec_timeout_secs"] = toml_edit::value(300i64);
    }

    if !doc.contains_key("audit") {
        let audit = ensure_subtable(doc.as_table_mut(), "audit");
        audit.set_implicit(false);
        audit["enabled"] = toml_edit::value(true);
    }

    atomic_write_file(&global_config, &doc.to_string())?;
    Ok(global_config.to_string_lossy().to_string())
}

pub fn set_default_provider(
    config_path: &Path,
    profile: &str,
    name: &str,
) -> Result<(), String> {
    let cleaned = name.trim();
    if cleaned.is_empty() {
        return Err("Provider name cannot be empty.".into());
    }
    let mut doc = load_or_create_doc(config_path)?;
    if profile == "default" || profile.is_empty() {
        set_top_level_key(&mut doc, "default_provider", Value::from(cleaned));
    } else {
        let profiles = ensure_subtable(doc.as_table_mut(), "profiles");
        let prof_table = ensure_subtable(profiles, profile);
        prof_table["default_provider"] = toml_edit::value(cleaned);
    }
    atomic_write_file(config_path, &doc.to_string())
}

pub fn save_audit_config(
    global_config_path: &Path,
    enabled: bool,
    custom_path: Option<String>,
) -> Result<AuditConfig, String> {
    let mut doc = load_or_create_doc(global_config_path)?;
    let audit = ensure_subtable(doc.as_table_mut(), "audit");
    audit.set_implicit(false);
    audit["enabled"] = toml_edit::value(enabled);

    let cleaned_path = custom_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    match &cleaned_path {
        Some(p) => {
            audit["path"] = toml_edit::value(p.as_str());
        }
        None => {
            audit.remove("path");
        }
    }

    atomic_write_file(global_config_path, &doc.to_string())?;
    Ok(AuditConfig {
        enabled,
        custom_path: cleaned_path,
        resolved_path: None,
        global_config_path: global_config_path.to_string_lossy().to_string(),
    })
}

pub fn update_secret_metadata(
    path: &Path,
    profile: &str,
    key: &str,
    description: Option<String>,
    attributes: &[SecretAttribute],
    if_missing: Option<String>,
    url: Option<String>,
) -> Result<(), String> {
    if let Some(im) = if_missing.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        validate_if_missing(im)?;
    }
    if let Some(u) = url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        validate_http_url(u)?;
    }
    if !path.exists() {
        return Err(format!("Config file not found: {}", path.display()));
    }
    let composed_description = compose_description(description.as_deref(), attributes)?;
    let mut doc = load_or_create_doc(path)?;

    let secrets_table = if profile == "default" || profile.is_empty() {
        doc.get_mut("secrets").and_then(|i| i.as_table_mut())
    } else {
        doc.get_mut("profiles")
            .and_then(|i| i.as_table_mut())
            .and_then(|p| p.get_mut(profile))
            .and_then(|i| i.as_table_mut())
            .and_then(|p| p.get_mut("secrets"))
            .and_then(|i| i.as_table_mut())
    };

    let secrets = secrets_table
        .ok_or_else(|| format!("Secret '{key}' was not found in {}", path.display()))?;
    let entry = secrets
        .get_mut(key)
        .ok_or_else(|| format!("Secret '{key}' was not found in {}", path.display()))?;

    let apply_opt = |k: &str, val: Option<&str>, entry: &mut Item| match entry {
        Item::Table(t) => {
            if let Some(v) = val.map(str::trim).filter(|s| !s.is_empty()) {
                t[k] = toml_edit::value(v);
            } else {
                t.remove(k);
            }
        }
        Item::Value(Value::InlineTable(it)) => {
            if let Some(v) = val.map(str::trim).filter(|s| !s.is_empty()) {
                it.insert(k, Value::from(v));
            } else {
                it.remove(k);
            }
        }
        _ => {}
    };

    apply_opt("description", composed_description.as_deref(), entry);
    apply_opt("if_missing", if_missing.as_deref(), entry);
    apply_opt("url", url.as_deref(), entry);

    atomic_write_file(path, &doc.to_string())
}

pub fn clear_secret_description(path: &Path, profile: &str, key: &str) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let mut doc = load_or_create_doc(path)?;
    let secrets_table = if profile == "default" || profile.is_empty() {
        doc.get_mut("secrets").and_then(|i| i.as_table_mut())
    } else {
        doc.get_mut("profiles")
            .and_then(|i| i.as_table_mut())
            .and_then(|p| p.get_mut(profile))
            .and_then(|i| i.as_table_mut())
            .and_then(|p| p.get_mut("secrets"))
            .and_then(|i| i.as_table_mut())
    };
    let Some(entry) = secrets_table.and_then(|t| t.get_mut(key)) else {
        return Ok(());
    };
    let removed = match entry {
        Item::Table(t) => t.remove("description").is_some(),
        Item::Value(Value::InlineTable(it)) => it.remove("description").is_some(),
        _ => false,
    };
    if removed {
        atomic_write_file(path, &doc.to_string())?;
    }
    Ok(())
}

/// Ensures a `type = "plain"` provider exists in the global fnox config without modifying
/// `default_provider` or losing existing comments/formatting.
pub fn ensure_plain_provider(global_config_path: &Path) -> Result<String, String> {
    let mut doc = load_or_create_doc(global_config_path)?;
    if let Some(providers) = doc.get("providers").and_then(item_as_table) {
        for (name, item) in providers.iter() {
            if item_field_str(item, "type").as_deref() == Some("plain") {
                return Ok(name.to_string());
            }
        }
    }

    let providers = ensure_subtable(doc.as_table_mut(), "providers");
    let entry = ensure_subtable(providers, "plain");
    write_provider_fields(entry, "plain", &BTreeMap::new());
    atomic_write_file(global_config_path, &doc.to_string())?;
    Ok("plain".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("safe_secret_exec_cfg_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn preserves_comments_and_order_with_toml_edit() {
        let dir = temp_dir("comments");
        let cfg = dir.join("fnox.toml");
        let initial = r#"# Project header comment
# Keep this intact!
default_provider = "age"

[providers.age]
type = "age"
recipients = ["age1example"]

[secrets]
# Important DB password
DB_PASS = { provider = "age", value = "ciphertext_here", description = "old desc" }
"#;
        fs::write(&cfg, initial).unwrap();

        let mut kc_fields = BTreeMap::new();
        kc_fields.insert("service".into(), "fnox".into());
        kc_fields.insert("touch_id".into(), "true".into());
        upsert_provider(&cfg, "default", "kc", "keychain", &kc_fields, false).unwrap();

        update_secret_metadata(
            &cfg,
            "default",
            "DB_PASS",
            Some("updated desc".into()),
            &[],
            Some("error".into()),
            None,
        )
        .unwrap();

        let after = fs::read_to_string(&cfg).unwrap();
        assert!(after.contains("# Project header comment"));
        assert!(after.contains("# Keep this intact!"));
        assert!(after.contains("# Important DB password"));
        assert!(after.contains("ciphertext_here"));
        assert!(after.contains("updated desc"));
        assert!(after.contains("[providers.kc]"));
        assert!(after.contains("touch_id = true"));

        let entries: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["fnox.toml".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_provider_preserves_other_entries() {
        let dir = temp_dir("remove_prov");
        let cfg = dir.join("config.toml");
        fs::write(
            &cfg,
            "# Global\ndefault_provider = \"kc\"\n\n[providers.kc]\ntype = \"keychain\"\nservice = \"fnox\"\n\n[providers.plain]\ntype = \"plain\"\n",
        )
        .unwrap();

        remove_provider(&cfg, "default", "kc").unwrap();
        let after = fs::read_to_string(&cfg).unwrap();
        assert!(after.contains("# Global"));
        assert!(!after.contains("[providers.kc]"));
        assert!(!after.contains("default_provider = \"kc\""));
        assert!(after.contains("[providers.plain]"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn quick_setup_writes_secure_defaults_and_x25519_age() {
        let dir = temp_dir("quick_setup");
        quick_setup_global(&dir, "age", false).unwrap();

        let age_txt = fs::read_to_string(dir.join("age.txt")).unwrap();
        assert!(age_txt.contains("# public key: age1"));
        assert!(age_txt.contains("AGE-SECRET-KEY-1"));
        assert!(!age_txt.contains("AGE-SECRET-KEY-PQ-"));

        let cfg = fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(cfg.contains("default_provider = \"age\""));
        assert!(cfg.contains("[providers.age]"));
        assert!(cfg.contains("[mcp]"));
        assert!(!cfg.contains("get_secret"));
        assert!(cfg.contains("redact_output = true"));
        assert!(cfg.contains("[audit]"));
        assert!(cfg.contains("enabled = true"));

        // Idempotent switch to keychain preserves existing [mcp] and [audit]
        quick_setup_global(&dir, "keychain", true).unwrap();
        let cfg2 = fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(cfg2.contains("default_provider = \"keychain\""));
        assert!(cfg2.contains("touch_id = true"));
        assert!(cfg2.contains("[providers.age]"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_plain_provider_is_idempotent_and_preserves_comments() {
        let dir = temp_dir("ensure_plain");
        let cfg = dir.join("config.toml");
        let initial = "# User header\ndefault_provider = \"age\"\n\n[providers.age]\ntype = \"age\"\nrecipients = [\"age1example\"]\n";
        fs::write(&cfg, initial).unwrap();

        let p1 = ensure_plain_provider(&cfg).unwrap();
        assert_eq!(p1, "plain");
        let after1 = fs::read_to_string(&cfg).unwrap();
        assert!(after1.contains("# User header"));
        assert!(after1.contains("default_provider = \"age\""));
        assert!(after1.contains("[providers.plain]"));
        assert!(after1.contains("type = \"plain\""));

        let p2 = ensure_plain_provider(&cfg).unwrap();
        assert_eq!(p2, "plain");
        let after2 = fs::read_to_string(&cfg).unwrap();
        assert_eq!(after1, after2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn configure_builtin_provider_and_set_default_preserve_existing() {
        let dir = temp_dir("builtin_provider");
        quick_setup_global(&dir, "age", false).unwrap();
        let cfg = dir.join("config.toml");

        // Enabling keychain without set_default preserves default_provider = "age"
        configure_builtin_provider(&dir, "keychain", true, false).unwrap();
        let after_kc = fs::read_to_string(&cfg).unwrap();
        assert!(after_kc.contains("default_provider = \"age\""));
        assert!(after_kc.contains("[providers.keychain]"));
        assert!(after_kc.contains("touch_id = true"));

        // Toggling Touch ID off preserves default_provider = "age"
        configure_builtin_provider(&dir, "keychain", false, false).unwrap();
        let after_no_tid = fs::read_to_string(&cfg).unwrap();
        assert!(after_no_tid.contains("default_provider = \"age\""));
        assert!(!after_no_tid.contains("touch_id"));

        // Explicit set_default_provider switches default_provider while keeping [providers.age]
        set_default_provider(&cfg, "default", "keychain").unwrap();
        let after_switch = fs::read_to_string(&cfg).unwrap();
        assert!(after_switch.contains("default_provider = \"keychain\""));
        assert!(after_switch.contains("[providers.age]"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn description_and_attributes_roundtrip_and_validation() {
        // 1. Plain legacy note containing '|' and '?a=1&b=2' stays verbatim
        let legacy = "主库密码 | 参见内网文档 https://wiki.local/doc?a=1&b=2";
        let (note, attrs) = parse_description_and_attributes(Some(legacy));
        assert_eq!(note.as_deref(), Some(legacy));
        assert!(attrs.is_empty());

        // 2. Attributes only (no note) -> no leading separator
        let attrs_only = vec![
            SecretAttribute {
                key: "user".into(),
                value: "admin".into(),
            },
            SecretAttribute {
                key: "domain".into(),
                value: "db.example.com".into(),
            },
            SecretAttribute {
                key: "ip".into(),
                value: "10.0.0.1".into(),
            },
        ];
        let composed_only = compose_description(None, &attrs_only).unwrap();
        assert_eq!(
            composed_only.as_deref(),
            Some("user=admin | domain=db.example.com | ip=10.0.0.1")
        );
        let (parsed_note, parsed_attrs) =
            parse_description_and_attributes(composed_only.as_deref());
        assert_eq!(parsed_note, None);
        assert_eq!(parsed_attrs, attrs_only);

        // 3. Note + Chinese keys + values with '=', '|', '\\', and newlines
        let mixed_attrs = vec![
            SecretAttribute {
                key: "用户名".into(),
                value: "ops|root\\1".into(),
            },
            SecretAttribute {
                key: "endpoint".into(),
                value: "https://api.example.com?token=1".into(),
            },
        ];
        let composed_mixed =
            compose_description(Some("生产环境\n核心库 | 备份"), &mixed_attrs).unwrap();
        let (parsed_note2, parsed_attrs2) =
            parse_description_and_attributes(composed_mixed.as_deref());
        assert_eq!(parsed_note2.as_deref(), Some("生产环境 核心库 | 备份"));
        assert_eq!(parsed_attrs2, mixed_attrs);

        // 4. Validation rejects half-empty rows and invalid keys
        assert!(compose_description(
            None,
            &[SecretAttribute {
                key: "user".into(),
                value: "   ".into(),
            }]
        )
        .is_err());
        assert!(compose_description(
            None,
            &[SecretAttribute {
                key: "bad key".into(),
                value: "123".into(),
            }]
        )
        .is_err());
        assert!(compose_description(
            None,
            &[SecretAttribute {
                key: "a=b".into(),
                value: "123".into(),
            }]
        )
        .is_err());
        assert!(compose_description(
            None,
            &[SecretAttribute {
                key: "   ".into(),
                value: "   ".into(),
            }]
        )
        .unwrap()
        .is_none());
    }

    #[test]
    fn update_secret_metadata_persists_and_clears_attributes_with_comments() {
        let dir = temp_dir("attr_meta");
        let cfg = dir.join("fnox.toml");
        let initial = "# Header\n[secrets]\n# DB secret\nDB_PASS = { provider = \"age\", value = \"cipher\" }\n";
        fs::write(&cfg, initial).unwrap();

        let attrs = vec![
            SecretAttribute {
                key: "user".into(),
                value: "postgres".into(),
            },
            SecretAttribute {
                key: "ip".into(),
                value: "10.1.2.3".into(),
            },
        ];
        update_secret_metadata(
            &cfg,
            "default",
            "DB_PASS",
            Some("主库".into()),
            &attrs,
            Some("error".into()),
            None,
        )
        .unwrap();

        let parsed = inspect_config_file(&cfg, "project", "default").unwrap();
        assert_eq!(parsed.secrets[0].description.as_deref(), Some("主库"));
        assert_eq!(parsed.secrets[0].attributes, attrs);

        // Clearing description + attributes removes `description` while preserving comments
        update_secret_metadata(&cfg, "default", "DB_PASS", None, &[], Some("error".into()), None)
            .unwrap();
        let after_clear = fs::read_to_string(&cfg).unwrap();
        assert!(after_clear.contains("# Header"));
        assert!(after_clear.contains("# DB secret"));
        assert!(!after_clear.contains("description"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn secret_name_if_missing_and_url_validation() {
        for valid in ["API_KEY", "_PRIVATE", "_", "a1_b2", "Z"] {
            assert!(is_valid_secret_name(valid), "{valid} should be valid");
            assert!(validate_secret_name(valid).is_ok());
        }
        for invalid in ["", "   ", "密码", "KEY_中文", "1ABC", "MY-KEY", "MY.KEY", "-DASH", "A B", "CAFÉ"] {
            assert!(!is_valid_secret_name(invalid), "{invalid} should be invalid");
            assert!(validate_secret_name(invalid).is_err());
        }

        assert!(validate_if_missing("error").is_ok());
        assert!(validate_if_missing("warn").is_ok());
        assert!(validate_if_missing("ignore").is_ok());
        assert!(validate_if_missing("bogus").is_err());

        assert!(validate_http_url("https://example.com/keys?a=1").is_ok());
        assert!(validate_http_url("http://localhost:8080").is_ok());
        assert!(validate_http_url("ftp://example.com").is_err());
        assert!(validate_http_url("https://").is_err());
        assert!(validate_http_url("https:///path").is_err());
        assert!(validate_http_url("https://example.com/a b").is_err());
    }

    #[test]
    fn update_secret_metadata_rejects_invalid_if_missing_or_url_without_touching_file() {
        let dir = temp_dir("meta_validation");
        let cfg = dir.join("fnox.toml");
        let initial = "[secrets]\nAPI_KEY = { provider = \"plain\", value = \"v1\" }\n";
        fs::write(&cfg, initial).unwrap();

        assert!(update_secret_metadata(
            &cfg,
            "default",
            "API_KEY",
            None,
            &[],
            Some("invalid_policy".into()),
            None,
        )
        .is_err());

        assert!(update_secret_metadata(
            &cfg,
            "default",
            "API_KEY",
            None,
            &[],
            Some("error".into()),
            Some("not-a-url".into()),
        )
        .is_err());

        let after = fs::read_to_string(&cfg).unwrap();
        assert_eq!(after, initial);

        let _ = fs::remove_dir_all(&dir);
    }
}
