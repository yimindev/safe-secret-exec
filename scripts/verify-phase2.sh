#!/usr/bin/env bash
set -euo pipefail

# End-to-end Phase 2 verification in a strictly isolated temporary environment.
# NEVER touches the user's real ~/.config/fnox or real macOS Keychain.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
SETUP_SCRIPT="$REPO_ROOT/scripts/setup.sh"

REAL_HOME_FNOX="$HOME/.config/fnox"
REAL_EXISTED_BEFORE=0
REAL_MTIME_BEFORE=""
if [[ -e "$REAL_HOME_FNOX" ]]; then
  REAL_EXISTED_BEFORE=1
  REAL_MTIME_BEFORE="$(stat -f '%m' "$REAL_HOME_FNOX" 2>/dev/null || stat -c '%Y' "$REAL_HOME_FNOX")"
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

export FNOX_CONFIG_DIR="$TMP_DIR/fnox_cfg"
export XDG_CONFIG_HOME="$TMP_DIR/xdg_cfg"
export XDG_STATE_HOME="$TMP_DIR/xdg_state"
export XDG_DATA_HOME="$TMP_DIR/xdg_data"
export FNOX_NON_INTERACTIVE=1

PROJ_DIR="$TMP_DIR/proj"
mkdir -p "$PROJ_DIR"

pass() { printf 'PASS: %s\n' "$1"; }
fail() { printf 'FAIL: %s\n' "$1" >&2; exit 1; }

echo "=== Check 1: setup.sh idempotency & baseline ==="
"$SETUP_SCRIPT" --non-interactive --provider age >/dev/null
FIRST_CONFIG_SNAPSHOT="$(cat "$FNOX_CONFIG_DIR/config.toml")"
"$SETUP_SCRIPT" --non-interactive --provider age >/dev/null
SECOND_CONFIG_SNAPSHOT="$(cat "$FNOX_CONFIG_DIR/config.toml")"

[[ "$FIRST_CONFIG_SNAPSHOT" == "$SECOND_CONFIG_SNAPSHOT" ]] || fail "setup.sh is not idempotent"
[[ "$(grep -c '^\[mcp\]' "$FNOX_CONFIG_DIR/config.toml")" -eq 1 ]] || fail "duplicate [mcp] section"
[[ "$(grep -c '^\[audit\]' "$FNOX_CONFIG_DIR/config.toml")" -eq 1 ]] || fail "duplicate [audit] section"
[[ "$(grep -c '^\[providers\.age\]' "$FNOX_CONFIG_DIR/config.toml")" -eq 1 ]] || fail "duplicate [providers.age] section"

python3 - "$FNOX_CONFIG_DIR/config.toml" <<'PY'
import sys, tomllib
with open(sys.argv[1], "rb") as f:
    cfg = tomllib.load(f)
assert cfg.get("default_provider") == "age", f"unexpected default_provider: {cfg}"
mcp = cfg.get("mcp", {})
tools = mcp.get("tools", [])
assert "get_secret" not in tools, f"get_secret must NOT be in default [mcp].tools: {tools}"
assert "exec" in tools, f"exec must be in [mcp].tools: {tools}"
assert mcp.get("redact_output") is True, f"redact_output must be True: {mcp}"
assert cfg.get("audit", {}).get("enabled") is True, f"audit.enabled must be True: {cfg.get('audit')}"
PY

"$SETUP_SCRIPT" --check-only >/dev/null
pass "setup.sh idempotency, TOML validity, and secure defaults"

echo "=== Check 2: Stdin write & metadata-only list ==="
cd "$PROJ_DIR"
fnox init --skip-wizard >/dev/null
printf '%s' 'pas12456' | fnox set TEST_DB_PASS -d "Isolated test password" >/dev/null
printf '%s' 'other98765' | fnox set UNRELATED_SECRET -d "Unrelated secret" >/dev/null

LIST_OUT="$(fnox --no-color list)"
printf '%s\n' "$LIST_OUT" | grep -q 'TEST_DB_PASS' || fail "TEST_DB_PASS missing from fnox list"
printf '%s\n' "$LIST_OUT" | grep -q 'UNRELATED_SECRET' || fail "UNRELATED_SECRET missing from fnox list"
! printf '%s\n' "$LIST_OUT" | grep -q 'pas12456' || fail "plaintext leaked in fnox list"
! printf '%s\n' "$LIST_OUT" | grep -q 'other98765' || fail "unrelated plaintext leaked in fnox list"
pass "stdin write and metadata-only fnox list"

echo "=== Check 3: Minimal injection (--only) & stdout/stderr redaction (--redact) ==="
STDOUT_FILE="$TMP_DIR/exec.out"
STDERR_FILE="$TMP_DIR/exec.err"
fnox exec --only TEST_DB_PASS --redact --if-missing error -- sh -c '
  printf "db=%s other=%s\n" "$TEST_DB_PASS" "${UNRELATED_SECRET:-UNSET}"
  printf "err_db=%s\n" "$TEST_DB_PASS" >&2
' >"$STDOUT_FILE" 2>"$STDERR_FILE"

EXEC_OUT="$(cat "$STDOUT_FILE")"
EXEC_ERR="$(cat "$STDERR_FILE")"
[[ "$EXEC_OUT" == *"db=[REDACTED]"* ]] || fail "stdout was not redacted: $EXEC_OUT"
[[ "$EXEC_OUT" == *"other=UNSET"* ]] || fail "unrelated secret was unexpectedly injected: $EXEC_OUT"
[[ "$EXEC_OUT" != *"pas12456"* ]] || fail "stdout leaked TEST_DB_PASS"
[[ "$EXEC_OUT" != *"other98765"* ]] || fail "stdout leaked UNRELATED_SECRET"
[[ "$EXEC_ERR" == *"err_db=[REDACTED]"* ]] || fail "stderr was not redacted: $EXEC_ERR"
[[ "$EXEC_ERR" != *"pas12456"* ]] || fail "stderr leaked TEST_DB_PASS"
pass "minimal injection and stdout/stderr redaction for non-patterned password"

echo "=== Check 4: Missing key fail-fast (--if-missing error) ==="
set +e
fnox exec --only MISSING_KEY --redact --if-missing error -- echo "should-not-run" >"$TMP_DIR/missing.out" 2>"$TMP_DIR/missing.err"
MISSING_RC=$?
set -e
[[ "$MISSING_RC" -ne 0 ]] || fail "expected non-zero exit code for missing key"
! grep -q 'should-not-run' "$TMP_DIR/missing.out" || fail "command ran despite missing key"
pass "missing key fail-fast"

echo "=== Check 5: fnox mcp boundary (no get_secret, exec redacted) ==="
python3 - <<'PY'
import json, subprocess

proc = subprocess.Popen(
    ["fnox", "mcp"],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    text=True,
)
reqs = [
    {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "verify", "version": "1.0"}}},
    {"jsonrpc": "2.0", "method": "notifications/initialized"},
    {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
    {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "get_secret", "arguments": {"name": "TEST_DB_PASS"}}},
    {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "exec", "arguments": {"command": ["sh", "-c", "printf \"mcp=%s\" \"$TEST_DB_PASS\""]}}},
]
out, err = proc.communicate("\n".join(json.dumps(r) for r in reqs) + "\n", timeout=15)
assert proc.returncode == 0, f"fnox mcp exited with {proc.returncode}: {err}"

responses = {}
for line in out.strip().splitlines():
    msg = json.loads(line)
    if "id" in msg:
        responses[msg["id"]] = msg

tools = [t["name"] for t in responses[2]["result"]["tools"]]
assert "exec" in tools, f"exec missing from tools/list: {tools}"
assert "get_secret" not in tools, f"get_secret must NOT be in tools/list: {tools}"
assert "error" in responses[3], f"get_secret call should error: {responses[3]}"
exec_text = responses[4]["result"]["content"][0]["text"]
assert "[REDACTED]" in exec_text and "pas12456" not in exec_text, f"MCP exec failed redaction: {exec_text}"
PY
pass "fnox mcp boundary enforced (no get_secret, exec redacted)"

echo "=== Check 6: Audit log metadata & zero-plaintext ==="
AUDIT_JSON="$(fnox audit --json)"
[[ -n "$AUDIT_JSON" ]] || fail "audit log is empty"
printf '%s\n' "$AUDIT_JSON" | grep -q '"secret":"TEST_DB_PASS"' || fail "TEST_DB_PASS missing from audit log"
printf '%s\n' "$AUDIT_JSON" | grep -q '"command":"exec"' || fail "exec event missing from audit log"
printf '%s\n' "$AUDIT_JSON" | grep -q '"command":"mcp"' || fail "mcp event missing from audit log"
! printf '%s\n' "$AUDIT_JSON" | grep -q 'pas12456' || fail "audit log leaked pas12456"
! printf '%s\n' "$AUDIT_JSON" | grep -q 'other98765' || fail "audit log leaked other98765"
pass "audit log records metadata without plaintext"

echo "=== Check 7: Real ~/.config/fnox isolation sanity ==="
if [[ "$REAL_EXISTED_BEFORE" -eq 0 ]]; then
  [[ ! -e "$REAL_HOME_FNOX" ]] || fail "real $REAL_HOME_FNOX was created unexpectedly"
else
  REAL_MTIME_AFTER="$(stat -f '%m' "$REAL_HOME_FNOX" 2>/dev/null || stat -c '%Y' "$REAL_HOME_FNOX")"
  [[ "$REAL_MTIME_BEFORE" == "$REAL_MTIME_AFTER" ]] || fail "real $REAL_HOME_FNOX was modified"
fi
pass "real ~/.config/fnox untouched"

echo "ALL PHASE 2 CHECKS PASSED"
