---
name: safe-secret-exec
description: Zero-plaintext secret discovery and blind command execution using fnox. Use whenever a task requires API keys, database passwords, tokens, or credentials (e.g., running psql, curl, deploy/API scripts, or inspecting fnox.toml) so secret values never enter the LLM context or tool outputs.
---

# safe-secret-exec: Zero-Plaintext Secret Execution with `fnox`

You operate strictly in the **zero-plaintext layer**: discover secret key names via metadata, delegate secret entry to the human, and execute commands blindly through `fnox exec` or `fnox mcp` with minimal injection and output redaction.

---

## 1. Hard Security Redlines (Never Violate)

1. **Never ask the user to paste secrets in chat.**
2. **Never read secret stores or dotenv files**: do NOT open/read `.env`, `.env.*` (other than `.env.example`), `age.txt`, `*.kdbx`, or `~/.ssh/*` private keys.
3. **Never inspect or dump secret values**: do NOT run `fnox get`, `fnox list --values`, `fnox export`, `fnox env --json` (without `--describe`), `env`, `printenv`, `set`, or `echo "$SECRET"`.
4. **Never pass plaintext secrets in CLI arguments**: never put a secret value in `argv` (e.g., `fnox set KEY VALUE`).

---

## 2. Standard Operating Workflow

### Step 1: Discover Available Secret Keys (Metadata Only)

Use non-decrypting metadata commands to check what keys and profiles exist:

```sh
# List key names, provider types, and descriptions (never resolves values)
fnox list
fnox list --sources

# Machine-readable metadata without resolving any values
fnox env --json --describe

# Check active profiles or verify provider reachability (no values printed)
fnox profiles
fnox check
```

If using a non-default profile (e.g., `staging`), pass `-P <PROFILE>` before the subcommand:

```sh
fnox -P staging list
```

### Step 2: Request Missing Secrets (Human-in-the-Loop)

If a required key is missing or fails `fnox check`:

- **Option A — via `fnox mcp` (`request_secret` tool, if enabled)**:
  Call `request_secret` with `name` (exact env var name) and `reason` (why it is needed and where to obtain it). `fnox` opens a temporary local web page for the user and stores the secret directly without returning the value to you.
- **Option B — via Terminal Command for the Human**:
  Tell the user which key name is missing and give them the single-line interactive command to run in their own terminal:
  ```sh
  fnox set <KEY_NAME>
  ```
  Wait for the user to confirm they have saved it; do **not** ask them to reply with the value.

### Step 3: Execute Blindly (Minimal Injection + Redaction)

#### Using CLI (`fnox exec`)

Always specify `--only`, `--redact`, and `--if-missing error`:

```sh
fnox exec --only <KEY1,KEY2> --redact --if-missing error -- <COMMAND> [ARGS...]
```

Critical rules:
1. **Single-quote shell scripts** so the outer shell does NOT expand `$VAR` before `fnox` injects it:
   ```sh
   fnox exec --only DATABASE_URL --redact --if-missing error -- sh -c 'psql "$DATABASE_URL" -c "\dt"'
   ```
2. **Ensure non-TTY stream redaction**: `fnox exec --redact` replaces secret values with `[REDACTED]` on **piped or redirected** `stdout`/`stderr`, while leaving direct TTY streams untouched for interactive programs. If your tool runner allocates a PTY, pipe output so redaction always engages:
   ```sh
   fnox exec --only API_TOKEN --redact --if-missing error -- sh -c 'curl -sS -H "Authorization: Bearer $API_TOKEN" https://api.example.com/v1/me' 2>&1 | cat
   ```
3. **Select only needed keys**: `--only` prevents unrelated secrets from being decrypted or injected into the subprocess.

#### Using `fnox mcp` (`exec` tool)

When connected to `fnox mcp`, pass `command` as a **JSON array of strings** (no implicit shell is invoked):

```json
{
  "name": "exec",
  "arguments": {
    "command": ["sh", "-c", "psql \"$DATABASE_URL\" -c \"\\dt\""]
  }
}
```

---

## 3. Common Recipes & Leak Traps

### Database Queries (`psql` / `mysql`)

```sh
# PostgreSQL using DATABASE_URL or PGPASSWORD
fnox exec --only DATABASE_URL --redact --if-missing error -- sh -c 'psql "$DATABASE_URL" -c "SELECT version();"' 2>&1 | cat

# MySQL using MYSQL_PWD (avoid -p"$PASS" in argv if possible)
fnox exec --only MYSQL_PWD --redact --if-missing error -- mysql -h 127.0.0.1 -u app mydb -e "SHOW TABLES;" 2>&1 | cat
```

### HTTP Requests (`curl`)

- **Avoid `-v`, `--trace`, `--trace-ascii`, or `-i` when headers/bodies echo credentials**; `-v` prints `Authorization` headers to `stderr` (and transformed/encoded auth like Basic base64 will NOT match raw password redaction!).
- For Basic auth or Bearer tokens, prefer keeping credentials inside stdin-fed curl config (`-K -`) or a non-echoed variable:
  ```sh
  fnox exec --only API_TOKEN --redact --if-missing error -- sh -c '
    printf "header = \"Authorization: Bearer %s\"\n" "$API_TOKEN" | curl -sS --fail-with-body -K - https://api.example.com/status
  ' 2>&1 | cat
  ```

### Leak Traps to Avoid

- **Transformed values bypass `--redact`**: `--redact` searches for the raw secret string (length >= 3). Base64-encoding, hex-encoding, URL-encoding, or reversing a secret in a script can evade redaction — never transform and print secret variables.
- **Outer-shell expansion**: `fnox exec -- echo "$SECRET"` expands `$SECRET` in the *parent* shell before `fnox` runs. Always wrap variable references inside `sh -c '...'` with single quotes.
- **Debug tracing**: never enable `set -x` (`bash -x`) inside `fnox exec` scripts.
- **Writing secrets to disk**: never redirect `$SECRET` into temp files inside the workspace; if a tool requires a file path, configure `as_file = true` on that secret in `fnox.toml` so `fnox` manages an ephemeral private file and cleans it up on exit.

---

## 4. Recommended Secure-by-Default `[mcp]` Configuration

When advising on or verifying `fnox.toml` / `~/.config/fnox/config.toml` for AI agents, enforce:

```toml
[mcp]
# Omit "get_secret" so agents cannot retrieve plaintext values.
tools = ["exec", "request_secret"]
# Restrict which secrets the MCP server may access:
secrets = ["DATABASE_URL", "API_TOKEN"]
redact_output = true
exec_timeout_secs = 300

[audit]
enabled = true
```
