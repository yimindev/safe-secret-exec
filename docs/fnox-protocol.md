# `fnox` Protocol Reference (Verified on `fnox 1.51.0`)

本文档记录在严格隔离的临时环境中对本机 `fnox 1.51.0`（macOS arm64）实测验证的 CLI 参数、配置 Schema、脱敏行为、MCP 协议与审计日志格式，作为 `scripts/`、`skill/` 及 Phase 3 Tauri Rust 封装的契约基线。

---

## 1. 环境隔离与配置文件解析规则

- **全局配置目录**：由 `FNOX_CONFIG_DIR` 控制，未设置时遵循 `${XDG_CONFIG_HOME:-$HOME/.config}/fnox`，全局文件为 `config.toml`（以及 `age.txt` 等本地密钥文件）。
- **状态/审计目录**：默认遵循 `XDG_STATE_HOME`（未设置时 `~/.local/state/fnox/audit.log`）。
- **项目配置发现**：`fnox config-files` 按优先级从近到远列出加载的配置文件（`fnox.toml`、`.fnox.toml`、`fnox.local.toml`、`.fnox.local.toml`，向上搜索至含 `root = true` 的文件，最后附加全局 `config.toml`）。
- **全局可用 Flag**（所有子命令之前或全局传递）：
  - `-c, --config <CONFIG>`
  - `-P, --profile <PROFILE>`（支持重复或逗号分隔分层）
  - `--if-missing <error|warn|ignore>`
  - `--no-color`、`--no-daemon`、`--no-defaults`、`--non-interactive`（`FNOX_NON_INTERACTIVE`）
  - `--walk-up`、`--write-profile <WRITE_PROFILE>`

---

## 2. 核心 CLI 协议实测结果

### 2.1 初始化与只读元数据查看（绝不触发批量解密）
| 命令 | 验证行为与输出格式 |
| :--- | :--- |
| `fnox init [--global] [--skip-wizard] [--force]` | 非 TTY 或 `--skip-wizard` 时创建空配置文件；不带 `--force` 拒绝覆盖已有文件。 |
| `fnox list [--sources] [--full] [--no-color]` | 仅输出表格元数据（`Key`、`Type`、`Source File`、`Provider Key`、`Description`）；**不传 `--values` 时不解密任何密钥**。 |
| `fnox env --json --describe` | 输出单行 JSON（`schema: 1`, `fnox_version`, `profile`, `keys[]`, `dynamic_leases`, `daemon_enabled`），**不解密密钥**。 |
| `fnox profiles` | 列出 `Available profiles:` 及每个 profile 的 secret 数量。 |
| `fnox config-files` | 每行一个实际加载的配置文件绝对路径。 |
| `fnox doctor` | 校验配置、统计 secret/provider 数量并测试 Provider 连通性，不打印密钥值。 |
| `fnox check [-a/--all] [--strict]` | 解析并校验 Provider 密钥可达性；默认检查 `if_missing = "error"`，`-a` 含 `warn`/`ignore`，`--strict` 将警告视为错误（退出码 `1`）。 |

### 2.2 密钥写入、导入与删除（禁止 `argv` 明文）
- **`fnox set [KEY]`（stdin 管道写密）**：
  - 支持参数：`-d/--description <TEXT>`、`-g/--global`、`-p/--provider <NAME>`、`--if-missing <error|warn|ignore>`、`--default <DEFAULT>`、`--url <URL>`、`--generate [--generate-type password|hex|base64|uuid] [--length N] [--force]`。
  - **关键安全协议**：省略 `[VALUE]` 参数，通过 `stdin` 传入明文（`fnox` 自动去除首尾空白；若需逐字节保留用 `--from-file`）。严禁将明文放在命令行位置参数中。
- **`fnox import [FORMAT]`（批量导入）**：
  - `FORMAT` 支持 `env`（默认）、`json`、`yaml`、`toml`。
  - 通过 `stdin` 导入时**必须**传 `--force`（或 `--dry-run` 预览），否则无法回答交互确认。
  - `-p, --provider <PROVIDER>` 指定加密 Provider（仅支持加密/本地存储 Provider，不支持远程存储）。
- **`fnox remove <KEY>`**（别名 `rm`, `delete`）：从配置移除条目并保留注释与格式，支持 `-g/--global`、`-n/--dry-run`。

### 2.3 安全执行与流式脱敏（`fnox exec`）
实测命令：
```sh
fnox exec --only <KEY1,KEY2> --redact --if-missing error -- <COMMAND> [ARGS...]
```
- **最小注入（`--only`）**：
  - 支持逗号分隔或重复传入键名/通配符（如 `AWS_*`）。
  - 未被 `--only` 选中的密钥**不会解析、不会触发其 Provider、也不会注入子进程环境**。
  - 若 `--only` 指定的键名不存在，退出码为 `1`（实测报错：`fnox::env::keys_rejected`）。
- **流式脱敏（`--redact`）**：
  - 实测普通无特征弱密码 `pas12456` 在 `stdout` 和 `stderr` 中均被替换为 **`[REDACTED]`**。
  - **关键实测差异（必须注意）**：`--redact` 仅对**非终端（piped 或 redirected）**的 `stdout`/`stderr` 生效；若流直接连向 TTY，`fnox` 保留原输出以兼容交互式终端程序。另外长度小于 3 个字符的值不脱敏（`--help` 明确说明）。
  - 若运行环境可能分配 PTY，可通过管道（如 `2>&1 | cat`）或 `fnox mcp` 的 `exec` 工具确保脱敏生效。
- **Shell 延迟展开**：引用注入环境变量时需使用单引号 `sh -c '...'`，避免外层 shell 在 `fnox` 启动前提前展开为空或泄露变量。

---

## 3. Provider TOML Schema（实测 `fnox provider add` 输出）

```toml
[providers.keychain]
type = "keychain"
service = "fnox"
touch_id = true          # macOS 可选：启用 Touch ID 时服务名为 <service>.touch-id

[providers.age]
type = "age"
recipients = ["age1..."] # 对应密钥文件位于 $FNOX_CONFIG_DIR/age.txt 或 FNOX_AGE_KEY
                         # 兼容提示：age >= 1.4 默认生成 mlkem768x25519 (AGE-SECRET-KEY-PQ-...)，
                         # fnox 1.51.0 仅支持经典 X25519，需使用 `age-keygen -pq=false` 生成密钥。

[providers.kp]
type = "keepass"
database = "~/secrets.kdbx"

[providers.op]
type = "1password"
vault = "default"

[providers.bw]
type = "bitwarden"

[providers.vt]
type = "vault"
address = "http://localhost:8200"
path = "secret"

[providers.aw]
type = "aws-sm"          # CLI `fnox provider add <name> aws` 生成 type = "aws-sm"
region = "us-east-1"

[providers.gc]
type = "gcp-sm"          # CLI `fnox provider add <name> gcp` 生成 type = "gcp-sm"
project = "my-project"

[providers.pl]
type = "plain"
```

Provider 管理子命令：
- `fnox provider list`
- `fnox provider add <PROVIDER> <PROVIDER_TYPE> [-g|--global]`
- `fnox provider remove <PROVIDER> [-g|--global]`
- `fnox provider test [<PROVIDER> | -a|--all]`

---

## 4. `[mcp]` 安全配置与 JSON-RPC 实测

### 4.1 配置 Schema
```toml
[mcp]
tools = ["exec", "request_secret"]   # 安全基线：严禁默认包含 "get_secret"
secrets = ["TEST_DB_PASS"]           # 显式白名单；省略时默认可访问当前 profile 全部密钥
redact_output = true                 # 自动将输出中的密钥替换为 [REDACTED]
exec_timeout_secs = 60               # 默认 300，最小 1
```

### 4.2 实测 JSON-RPC 行为（`fnox mcp` via stdio）
- **`tools/list`**：仅返回 `tools` 数组中声明的工具。配置 `tools = ["exec", "request_secret"]` 时不暴露 `get_secret`。
- **调用被禁用的 `get_secret`**：返回 JSON-RPC 错误：
  `{"code":-32600,"message":"Tool 'get_secret' is not enabled in this configuration"}`。
- **`exec` 工具入参格式**：
  - `arguments.command` **必须是字符串数组**（例如 `["sh", "-c", "printf ..."]`），传入单字符串会报 `invalid type: string ..., expected a sequence`。
  - 受 `secrets` 白名单约束：未列入 `secrets` 的密钥不会注入子进程；输出中的密钥自动脱敏为 `[REDACTED]`。
- **`request_secret` 工具入参**：`name`（必填）、`reason`（可选）、`replace`（可选布尔，默认 `false`）。引导用户在本地临时页面输入，明文不返回给 Agent。

---

## 5. `[audit]` 配置与日志格式实测

### 5.1 配置 Schema
```toml
[audit]
enabled = true
# path = "~/.local/state/fnox/audit.log"  # 可选，默认 $XDG_STATE_HOME/fnox/audit.log
```

### 5.2 CLI 与 JSONL 结构
- `fnox audit --path`：打印审计日志文件路径。
- `fnox audit [--command <cmd>] [--provider <p>] [--secret <s>] [-n <limit>] [--json]`：
- 实测 `--json` 每行格式（不含任何密钥明文）：
  ```json
  {"ts":"2026-12-05T14:25:44.435Z","command":"mcp","profile":["default"],"config":"/path/to/fnox.toml","secret":"TEST_DB_PASS","provider":"age","cached":false}
  ```
