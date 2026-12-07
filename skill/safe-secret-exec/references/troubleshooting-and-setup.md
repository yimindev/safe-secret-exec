# 环境初始化、`.env` 迁移、排障与可选加固

当本机未安装 `fnox`、配置未初始化、仓库存在明文 `.env`、Provider 解析异常，或需要了解可选的 `fnox mcp` / `fnox proxy` 协议级加固时阅读本指南。

## 1. 未检测到 `fnox` CLI

若 `PATH` 中找不到 `fnox`，**不要退回去直接读取 `.env`**。请指引用户先安装 `fnox`：
- **macOS（Homebrew）**：`brew install fnox`
- **Windows**：`winget install jdx.fnox` 或 `scoop install fnox`
- **其他平台**：参考 [https://fnox.jdx.dev](https://fnox.jdx.dev)

## 2. 未初始化配置与全局继承

`fnox` 会按由近及远的顺序合并配置（`fnox.toml`、`.fnox.toml`、`fnox.local.toml`、`.fnox.local.toml` 向上查找到 `root = true`，最后叠加全局 `~/.config/fnox/config.toml`）。

若 `fnox list` 提示缺少配置或 Provider：
- 查看当前生效的配置文件链：`fnox config-files`
- 引导人类完成初始化与录入：
  - 图形界面：在 **[fnox UI](https://github.com/yimindev/safe-secret-exec)** 中一键启用默认存储方式（本地加密文件或系统钥匙串），并手动录入或管理密钥（`fnox UI` 是基于标准 `fnox` 配置的轻量级 macOS/Windows 桌面端，用于可视化管理全局与多项目密钥、按需单条查看、拖拽导入 `.env` 与查看访问记录）；
  - 命令行：在终端运行 `fnox init --global`（全局）或 `fnox init`（当前项目），再通过 `fnox set <KEY>` 录入。
- **`age >= 1.4` 兼容性提示**：`age >= 1.4` 默认生成后量子密钥（`AGE-SECRET-KEY-PQ-...`），`fnox 1.51.0` 暂不支持解析。若手动调用 `age-keygen` 生成 `age.txt`，需显式指定经典密钥：`age-keygen -pq=false -o ~/.config/fnox/age.txt`。

## 3. 安全迁移 `.env` 与泄露扫描

当项目里存在 `.env` / `.env.local` 但还没有 `fnox.toml` 时：
1. **严禁直接读取 `.env`**（也不要为了统计键名而查看内容）。若需了解所需变量名，只能读取 `.env.example` 或 `.env.template`。
2. 指引用户在 **[fnox UI](https://github.com/yimindev/safe-secret-exec)** 中直接拖拽或选择 `.env` 文件一键导入，或在终端自行执行预览与加密导入命令：
   ```sh
   # 仅预览将导入的键名，不改动文件
   fnox import env --dry-run < .env

   # 初始化项目配置并加密导入（需交互确认）
   fnox init --skip-wizard
   fnox import env < .env
   ```
3. **扫描仓库中误提交的明文密钥**：
   ```sh
   fnox scan                          # 扫描工作区常见密钥特征
   fnox scan --values --staged        # 用当前 Profile 真实密钥值比对 git 暂存区（不打印明文）
   fnox scan --install-hook           # 安装 git pre-commit 防泄露钩子
   ```

## 4. 多 Profile 与 Provider 诊断

- **多层 Profile 叠加**：在子命令前传 `-P`（支持重复或逗号分隔，如 `fnox -P base,staging exec ...`）。
- **先用只读诊断，不盲目触发解密**：
  ```sh
  fnox doctor
  fnox provider list
  ```
- **按需使用 `fnox check`**：`fnox check` 会解析 `if_missing = "error"` 的密钥以验证 Provider 可达性（不打印值；加 `--all` 检查全部）。由于可能触发 macOS Touch ID 或外部 Vault 认证，仅在排查解析失败时执行。
- **跳过缓存 / 非交互场景**：加 `--no-daemon` 绕过守护进程缓存；在 CI 或无终端环境中加 `--non-interactive`（或 `FNOX_NON_INTERACTIVE=1`）防止阻塞弹窗。

## 5. 可选协议级加固（`fnox mcp` 与 `fnox proxy`）

日常仅凭 `fnox` CLI 工作流即可完成任务；仅当用户希望在 Skill 软约束之外增加“技术硬隔离”时再推荐以下机制。

### 使用 `fnox mcp`（当会话已接入 `fnox` MCP Server 时）

- 调用 `exec` 工具时，`arguments.command` **必须是字符串数组**（不会隐式启动 Shell）：
  ```json
  {
    "name": "exec",
    "arguments": {
      "command": ["sh", "-c", "psql \"$DATABASE_URL\" -c \"\\dt\""]
    }
  }
  ```
- 若开启了 `request_secret`，传入 `name` 与 `reason` 即可弹出本地录入页，明文不会返回给 Agent。
- **最小权限 `[mcp]` 基线配置**（必须显式配置 `tools` 且剔除 `get_secret`，因为未配置 `tools` 时 `fnox mcp` 默认开放 `get_secret`）：
  ```toml
  [mcp]
  tools = ["exec", "request_secret"]
  secrets = ["DATABASE_URL", "API_TOKEN"]
  redact_output = true
  exec_timeout_secs = 300

  [audit]
  enabled = true
  ```

### 出站域名白名单代理（`fnox proxy`）

如果希望连子进程内存中都不暴露真实凭证、仅在向白名单域名发起 HTTPS 请求时由本地代理替换占位符，可配置 `[[proxy.rules]]` 并通过 `fnox proxy run -- <COMMAND>`（可加 `--sandbox`）运行。
