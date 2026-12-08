# safe-secret-exec

让 AI Coding Agent 在**零明文接触**前提下安全使用本地密钥与环境变量：**人用 `fnox UI`（轻量桌面端）管理，Agent 用 `SKILL.md` + [`fnox`](https://fnox.jdx.dev) 安全执行**。

> **核心原则**：大模型上下文永远不接触明文密钥；只有确定性层（本地加密库 / 系统钥匙串 + `fnox` 子进程）在运行时按需注入并实时脱敏输出。

---

## 解决什么问题？

直接把密钥放在 `.env` 或粘贴进聊天框里，通常会带来三个风险：

1. **上下文泄露**：Agent 读取 `.env` 或人在对话里贴密码，明文会直接进入大模型上下文、厂商日志与本地会话记录；
2. **回显污染**：命令报错或调试输出把密钥打印到 `stdout`/`stderr`，同样会回流进模型上下文；
3. **缺少易用的桌面管理与 Agent 规范**：[`fnox`](https://fnox.jdx.dev) 原生能力很强，但缺少直观管理多项目与明文/加密变量的桌面界面，以及开箱即用的 Agent 使用规范。

---

## 核心能力

### 1. 桌面端 `fnox UI`（macOS / Windows）

基于 Tauri v2 构建的极简桌面端，直接读写标准 `fnox` 配置文件：

- **工作空间管理**：支持「全局通用」与多个本地项目切换；项目视图优先展示本项目专属条目，底部折叠显示全局继承项并支持一键项目级覆盖；
- **加密密钥 + 明文变量共存**：
  - **加密密钥**：内置「本地加密文件（`age`，自动生成密钥、零外部依赖）」与「系统钥匙串 / Windows 凭据管理器」（macOS 支持 Touch ID），列表默认隐藏密文，仅在点击单条「查看/复制」时按需解密，窗口失焦或切换时自动清除；
  - **明文变量**：账号、Host、Base URL 等非敏感环境变量可存为明文并在列表直接展示，方便与加密密钥成组放在同一个项目中注入；
- **`.env` 批量导入**：支持拖入或粘贴 `.env` 内容，默认全部加密，可按条目切换「加密 / 明文」，导入后自动清空输入缓冲；
- **访问记录**：可视化查看 `fnox audit` 记录，仅显示读取时间、名称与来源（AI / 命令行 / 桌面），绝不记录明文值。

### 2. Agent Skill（`skill/safe-secret-exec/`）

纯 Markdown 作业规范，不依赖桌面端即可独立安装到支持 Agent Skills 的工具（Antigravity、Claude Code、Cursor、Codex 等）：

- **查元数据不解密**：通过 `fnox list --sources` 或 `fnox env --json --describe` 发现可用键名与备注；
- **缺密引导人工录入**：严禁向用户索要明文密码或读取 `.env`，缺密时提示用户在 `fnox UI` 或终端 `fnox set` 中录入；
- **最小注入与输出脱敏**：执行命令时通过 `fnox exec --only <KEY1,KEY2> --redact --if-missing error` 仅注入所需变量，并将非 TTY 输出中的密钥替换为 `[REDACTED]`。

---

## 快速开始

### 第 1 步：下载并安装 `fnox UI`

前往 [GitHub Releases](https://github.com/yimindev/safe-secret-exec/releases) 选择适合你的安装包：

| 版本 | 适用场景 | 包含内容 |
| :--- | :--- | :--- |
| **完整版 `*-full.*`（推荐）** | **公网 / 企业内网离线一站式安装** | `fnox UI` + 内置官方 `fnox` CLI，下载单包即可用 |
| **纯 UI 轻量版 `*-lite.*`** | 本机已安装 `fnox` CLI、追求极小体积（约 2 MB） | 仅 `fnox UI` 桌面端 |

- **使用完整版（推荐 / 企业内网离线环境）**：
  1. 下载对应系统的 `*-full.dmg`（macOS Apple Silicon 选 `aarch64`、Intel 选 `x64`）或 `*-full-setup.exe`（Windows x64）；内网管理员只需分发该单个安装包（可附带 `SHA256SUMS.txt` 校验），**全程无需访问公网**。
  2. 打开 `fnox UI`，按引导一键启用「本地加密文件」或「系统钥匙串」。
  3. 如需在终端或给 AI Agent 调用 `fnox` 命令，点击应用顶部提示条（或「设置 → 高级设置」）里的**「安装到命令行」**，即可一键将内置 `fnox` 接入系统 `PATH`。

- **使用纯 UI 轻量版（需单独安装 `fnox` CLI）**：
  - **macOS**：
    ```sh
    brew install fnox
    ```
  - **Windows**：
    - 通过 [`mise`](https://mise.jdx.dev) 安装（推荐）：
      ```powershell
      winget install jdx.mise
      mise use -g fnox
      ```
    - 或从 [jdx/fnox Releases](https://github.com/jdx/fnox/releases) 下载 `fnox-x86_64-pc-windows-msvc.zip`，解压后将 `fnox.exe` 所在目录加入用户 `PATH`；
    - 已有 Rust 工具链时也可运行 `cargo install fnox --locked`。

> **macOS 首次打开提示**：当前安装包未签名，拖入「应用程序」后如遇系统拦截，请在终端运行一次：
> ```sh
> xattr -cr "/Applications/fnox UI.app"
> ```

*(纯命令行用户也可直接克隆仓库并运行 `./scripts/setup.sh` 初始化全局 `fnox` 安全基线。)*

### 第 2 步：安装 Agent Skill

将仓库中的 [`skill/safe-secret-exec/`](skill/safe-secret-exec/) 目录复制到你所用 Agent 的 Skills 目录即可：

- **Antigravity**：`~/.gemini/config/skills/safe-secret-exec`
- **Claude Code**：`~/.claude/skills/safe-secret-exec`
- **其他支持 Agent Skills 的客户端**：放到对应全局或项目级 `skills/` 目录

配置完成后，Agent 运行需要凭证的任务时会自动执行类似流程：

```text
用户：帮我用测试库跑一下数据迁移脚本
Agent：
  1. fnox list --sources             -> 发现存在 DB_HOST（明文）和 DB_PASSWORD（加密）
  2. fnox exec --only DB_HOST,DB_PASSWORD --redact --if-missing error -- sh -c '...' 2>&1 | cat
  3. 仅拿到脱敏后的执行结果，全过程不接触明文密码
```

---

## 工作原理

```text
┌─────────────────────────── 人在 UI 维护 ───────────────────────────┐
│  fnox UI 桌面端                                                     │
│  • 全局通用 & 多项目切换   • 加密密钥（按需查看）/ 明文变量（直显） │
│  • .env 逐条加密/明文导入  • 内置加密通道配置       • 访问记录      │
└────────────────────────────────┬────────────────────────────────────┘
                                 │ 调用标准 fnox CLI / toml_edit 保真读写
                                 ▼
┌─────────────────────────── fnox 核心引擎 ──────────────────────────┐
│  配置：~/.config/fnox/config.toml | <repo>/fnox.toml | .local.toml │
│  通道：age 本地加密文件 | OS Keychain (+ Touch ID) | plain 明文    │
│  执行：fnox exec --only <KEY> --redact  |  fnox mcp  |  fnox audit │
└────────────────────────────────▲────────────────────────────────────┘
                                 │ 仅查元数据 + 盲执行（零明文接触）
┌────────────────────────────────┴────────────────────────────────────┐
│  AI Coding Agent（遵循 skill/safe-secret-exec/SKILL.md）            │
└─────────────────────────────────────────────────────────────────────┘
```

---

## 安全与零锁定承诺

- **上下文零明文**：Agent 只读键名与备注，不读 `.env`，不调用 `fnox get`。
- **最小权限注入**：执行时显式指定 `--only` 与 `--redact`，避免无关密钥进入子进程或回显。
- **不存明文缓存**：桌面端不持久化任何解密后的密钥，密码输入统一通过 `stdin` 管道交给 `fnox`。
- **100% 零锁定**：所有配置与密文完全保存在标准 `fnox` 文件中，卸载 `fnox UI` 后所有密钥在 `fnox` CLI 下仍原生可用。

---

## 本地开发与构建

<details>
<summary>展开查看源码目录与开发命令</summary>

```text
safe-secret-exec/
├── desktop/                 # Tauri v2 桌面端（React + TypeScript + Rust）
├── skill/safe-secret-exec/  # 独立可分发的 Agent Skill
├── scripts/                 # fnox 安全基线初始化与验证脚本
├── docs/                    # fnox 协议实测参考
└── AGENTS.md                # AI 协作开发安全红线与工程规范
```

前置要求：Node.js 22+、`pnpm`、Rust 工具链、[`fnox`](https://fnox.jdx.dev)。

```sh
# 桌面端开发预览
cd desktop && pnpm install && pnpm tauri dev

# 前端检查与构建
cd desktop && pnpm typecheck && pnpm build

# 构建内置 fnox 的完整版（需先在 desktop/src-tauri/binaries/ 放置对应目标三元组命名的 fnox）
cd desktop && pnpm tauri build --config src-tauri/tauri.bundled.conf.json

# Rust 后端检查与隔离测试
cd desktop/src-tauri && cargo check && cargo test
```

参与开发或 AI 协作前请阅读 [AGENTS.md](AGENTS.md)。

</details>
