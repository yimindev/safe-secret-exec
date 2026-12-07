#!/usr/bin/env bash
set -euo pipefail

# safe-secret-exec baseline setup script
# Checks fnox installation and initializes a secure-by-default global fnox config
# without clobbering existing user settings or comments.

NON_INTERACTIVE=0
CHECK_ONLY=0
PROVIDER=""
TOUCH_ID_OPT="" # "true" | "false" | ""

usage() {
  cat <<'EOF'
Usage: scripts/setup.sh [OPTIONS]

Initialize or audit the global fnox configuration with secure-by-default settings.
Respects FNOX_CONFIG_DIR (defaults to ${XDG_CONFIG_HOME:-$HOME/.config}/fnox).

Options:
  --non-interactive        Do not prompt; choose sensible OS defaults
  --provider <type>        Default local provider to configure if none exists (keychain | age)
  --touch-id               Enable macOS Touch ID on the keychain provider (touch_id = true)
  --no-touch-id            Disable Touch ID on the keychain provider
  --check-only             Audit existing config without modifying any files
  -h, --help               Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --non-interactive)
      NON_INTERACTIVE=1
      shift
      ;;
    --provider)
      if [[ $# -lt 2 ]]; then
        echo "Error: --provider requires a value (keychain or age)." >&2
        exit 2
      fi
      PROVIDER="$2"
      shift 2
      ;;
    --touch-id)
      TOUCH_ID_OPT="true"
      shift
      ;;
    --no-touch-id)
      TOUCH_ID_OPT="false"
      shift
      ;;
    --check-only)
      CHECK_ONLY=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Error: unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ -n "$PROVIDER" && "$PROVIDER" != "keychain" && "$PROVIDER" != "age" ]]; then
  echo "Error: unsupported --provider '$PROVIDER' (expected 'keychain' or 'age')." >&2
  exit 2
fi

# 1. Check fnox installation
if ! command -v fnox >/dev/null 2>&1; then
  echo "Error: 'fnox' is not installed or not in PATH." >&2
  if [[ "$(uname -s)" == "Darwin" ]]; then
    echo "Install via Homebrew: brew install fnox" >&2
  else
    echo "See installation guide: https://fnox.jdx.dev" >&2
  fi
  exit 1
fi

FNOX_VER="$(fnox --version)"
echo "Found: $FNOX_VER"

CONFIG_DIR="${FNOX_CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/fnox}"
CONFIG_FILE="$CONFIG_DIR/config.toml"

has_toml_section() {
  local section="$1"
  local file="$2"
  grep -Eq "^[[:space:]]*\[${section}\][[:space:]]*(#.*)?$" "$file"
}

has_providers_section() {
  local file="$1"
  grep -Eq '^[[:space:]]*\[providers(\.[^]]+)?\][[:space:]]*(#.*)?$' "$file"
}

has_top_level_default_provider() {
  local file="$1"
  awk '
    /^[[:space:]]*\[/ { exit }
    /^[[:space:]]*default_provider[[:space:]]*=/ { found=1; exit }
    END { exit (found ? 0 : 1) }
  ' "$file"
}

prepend_top_level_line() {
  local line="$1"
  local file="$2"
  local tmp_file
  tmp_file="$(mktemp "${file}.tmp.XXXXXX")"
  {
    printf '%s\n' "$line"
    cat "$file"
  } > "$tmp_file"
  mv "$tmp_file" "$file"
}

audit_security_posture() {
  local file="$1"
  local warnings=0

  if [[ ! -f "$file" ]]; then
    echo "WARN: Global config not found at $file"
    return 1
  fi

  if ! has_providers_section "$file"; then
    echo "WARN: No [providers.*] configured in $file"
    warnings=$((warnings + 1))
  fi

  if ! has_toml_section "mcp" "$file"; then
    echo "WARN: No [mcp] section in $file (fnox mcp defaults to enabling get_secret!)"
    warnings=$((warnings + 1))
  else
    local mcp_block
    mcp_block="$(awk '
      /^[[:space:]]*\[mcp\][[:space:]]*(#.*)?$/ { in_mcp=1; next }
      in_mcp && /^[[:space:]]*\[/ { exit }
      in_mcp { print }
    ' "$file" | sed 's/#.*$//')"

    if printf '%s\n' "$mcp_block" | grep -Eq '"get_secret"|'\''get_secret'\'''; then
      echo "WARN: [mcp] in $file enables 'get_secret' — remove it to prevent plaintext secret reads by AI agents."
      warnings=$((warnings + 1))
    fi
    if ! printf '%s\n' "$mcp_block" | grep -Eq '^[[:space:]]*tools[[:space:]]*='; then
      echo "WARN: [mcp] in $file omits 'tools' — fnox mcp enables get_secret by default unless tools is explicitly set."
      warnings=$((warnings + 1))
    fi
    if printf '%s\n' "$mcp_block" | grep -Eq '^[[:space:]]*redact_output[[:space:]]*=[[:space:]]*false'; then
      echo "WARN: [mcp] in $file disables redact_output — set redact_output = true."
      warnings=$((warnings + 1))
    fi
    if ! printf '%s\n' "$mcp_block" | grep -Eq '^[[:space:]]*secrets[[:space:]]*='; then
      echo "INFO: [mcp] has no explicit 'secrets = [...]' allowlist (all profile secrets are reachable by allowed tools)."
    fi
  fi

  if ! has_toml_section "audit" "$file"; then
    echo "WARN: No [audit] section in $file"
    warnings=$((warnings + 1))
  else
    local audit_block
    audit_block="$(awk '
      /^[[:space:]]*\[audit\][[:space:]]*(#.*)?$/ { in_audit=1; next }
      in_audit && /^[[:space:]]*\[/ { exit }
      in_audit { print }
    ' "$file" | sed 's/#.*$//')"
    if ! printf '%s\n' "$audit_block" | grep -Eq '^[[:space:]]*enabled[[:space:]]*=[[:space:]]*true'; then
      echo "WARN: [audit] in $file does not have enabled = true."
      warnings=$((warnings + 1))
    fi
  fi

  if [[ $warnings -eq 0 ]]; then
    echo "OK: Security posture checks passed for $file"
  fi
  return 0
}

# 2. Check-only mode
if [[ "$CHECK_ONLY" -eq 1 ]]; then
  echo "Checking fnox config at: $CONFIG_FILE"
  audit_security_posture "$CONFIG_FILE"
  if [[ -f "$CONFIG_FILE" ]]; then
    fnox --no-color provider list >/dev/null 2>&1 && echo "Providers:" && fnox --no-color provider list || true
  fi
  exit 0
fi

# 3. Determine default provider if needed
if [[ -z "$PROVIDER" ]]; then
  if [[ "$(uname -s)" == "Darwin" ]]; then
    if [[ "$NON_INTERACTIVE" -eq 1 || ! -t 0 ]]; then
      PROVIDER="keychain"
    else
      read -r -p "Default local provider to configure [keychain/age] (default: keychain): " ans
      PROVIDER="${ans:-keychain}"
      if [[ "$PROVIDER" != "keychain" && "$PROVIDER" != "age" ]]; then
        echo "Error: invalid provider '$PROVIDER'." >&2
        exit 2
      fi
    fi
  else
    PROVIDER="age"
  fi
fi

# Determine Touch ID preference on macOS when using keychain
if [[ "$PROVIDER" == "keychain" && -z "$TOUCH_ID_OPT" ]]; then
  if [[ "$(uname -s)" == "Darwin" ]]; then
    if [[ "$NON_INTERACTIVE" -eq 1 || ! -t 0 ]]; then
      TOUCH_ID_OPT="true"
    else
      read -r -p "Enable macOS Touch ID for keychain provider? [Y/n]: " tid_ans
      case "${tid_ans:-Y}" in
        n|N|no|NO) TOUCH_ID_OPT="false" ;;
        *) TOUCH_ID_OPT="true" ;;
      esac
    fi
  else
    TOUCH_ID_OPT="false"
  fi
fi

# 4. Initialize config directory and file without clobbering existing config
mkdir -p "$CONFIG_DIR"
if [[ ! -f "$CONFIG_FILE" ]]; then
  FNOX_NON_INTERACTIVE=1 fnox init --global --skip-wizard >/dev/null
  echo "Initialized global config: $CONFIG_FILE"
else
  echo "Using existing global config: $CONFIG_FILE"
fi

# 5. Idempotently ensure a provider block exists
if ! has_providers_section "$CONFIG_FILE"; then
  if [[ "$PROVIDER" == "keychain" ]]; then
    if ! has_top_level_default_provider "$CONFIG_FILE"; then
      prepend_top_level_line 'default_provider = "keychain"' "$CONFIG_FILE"
    fi
    {
      printf '\n[providers.keychain]\n'
      printf 'type = "keychain"\n'
      printf 'service = "fnox"\n'
      if [[ "$TOUCH_ID_OPT" == "true" ]]; then
        printf 'touch_id = true\n'
      fi
    } >> "$CONFIG_FILE"
    echo "Added [providers.keychain] (touch_id=${TOUCH_ID_OPT:-false})."
  else
    AGE_KEY_FILE="$CONFIG_DIR/age.txt"
    if [[ ! -f "$AGE_KEY_FILE" ]]; then
      if ! command -v age-keygen >/dev/null 2>&1; then
        echo "Error: 'age-keygen' is required to create $AGE_KEY_FILE for --provider age." >&2
        if [[ "$(uname -s)" == "Darwin" ]]; then
          echo "Install via Homebrew: brew install age" >&2
        else
          echo "See https://github.com/FiloSottile/age" >&2
        fi
        exit 1
      fi
      umask 077
      # age >= 1.4 defaults to post-quantum mlkem768x25519 keys, which fnox 1.51.0 cannot parse yet.
      if age-keygen --help 2>&1 | grep -q -- '-pq'; then
        age-keygen -pq=false -o "$AGE_KEY_FILE" >/dev/null 2>&1
      else
        age-keygen -o "$AGE_KEY_FILE" >/dev/null 2>&1
      fi
      chmod 600 "$AGE_KEY_FILE"
      echo "Created age identity file: $AGE_KEY_FILE"
    fi

    if command -v age-keygen >/dev/null 2>&1; then
      AGE_PUB="$(age-keygen -y "$AGE_KEY_FILE")"
    else
      AGE_PUB="$(sed -n 's/^# public key: \(age1[a-z0-9]*\).*/\1/p' "$AGE_KEY_FILE" | head -n 1)"
    fi
    if [[ -z "$AGE_PUB" ]]; then
      echo "Error: could not extract public age recipient from $AGE_KEY_FILE" >&2
      exit 1
    fi

    if ! has_top_level_default_provider "$CONFIG_FILE"; then
      prepend_top_level_line 'default_provider = "age"' "$CONFIG_FILE"
    fi
    {
      printf '\n[providers.age]\n'
      printf 'type = "age"\n'
      printf 'recipients = ["%s"]\n' "$AGE_PUB"
    } >> "$CONFIG_FILE"
    echo "Added [providers.age] with recipient from $AGE_KEY_FILE."
  fi
fi

# 6. Idempotently ensure Secure-by-Default [mcp] block
if ! has_toml_section "mcp" "$CONFIG_FILE"; then
  cat >> "$CONFIG_FILE" <<'EOF'

[mcp]
# Secure by default: get_secret is omitted so AI agents cannot read plaintext values.
# Add "request_secret" if you want agents to prompt you via a local web page.
tools = ["exec"]
# Recommended: restrict accessible secrets to an explicit allowlist:
# secrets = ["DATABASE_URL", "API_KEY"]
redact_output = true
exec_timeout_secs = 300
EOF
  echo "Added secure-by-default [mcp] block (get_secret disabled, redact_output = true)."
fi

# 7. Idempotently ensure [audit] block
if ! has_toml_section "audit" "$CONFIG_FILE"; then
  cat >> "$CONFIG_FILE" <<'EOF'

[audit]
enabled = true
EOF
  echo "Added [audit] block (enabled = true)."
fi

# 8. Validate config & report posture (read-only, never prints secret values)
audit_security_posture "$CONFIG_FILE"
echo "Configured providers:"
fnox --no-color provider list
echo "Defined secrets (metadata only):"
fnox --no-color list
echo "Tip: You can add or import secrets via the 'fnox UI' desktop app (https://github.com/yimindev/safe-secret-exec), or run 'fnox set <KEY>' / 'fnox set -g <KEY>'."
