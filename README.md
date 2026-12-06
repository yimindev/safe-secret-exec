# safe-secret-exec

面向 AI Coding Agent 的轻量级密钥安全管理套件：**基于 [`fnox`](https://fnox.jdx.dev) 内核，人用极简桌面 UI（Tauri v2），Agent 用 Skill + `fnox` 安全执行**。

> **核心安全原则**：概率层（大模型上下文）永远不接触明文密钥；只有确定性层（本地钥匙串、加密库、`fnox` 执行器）在子进程运行时按需注入并实时脱敏输出。

---

## 为什么做这个项目？

在使用 Antigravity、Claude Code、Cursor、Codex 等 AI Agent 时，直接把密码或 API Key 放在明文 `.env`、配置文件或聊天框里会带来 4 个现实风险：

1. **上下文泄露**：Agent 读取 `.env` 或用户在对话中直接粘贴密码，明文会直接进入大模型上下文与厂商日志；
2. **回显污染**：命令执行报错、`curl -v` 或 `printenv` 将密钥打印到 `stdout`/`stderr`，回流到模型上下文与本地会话记录（如 `transcript.jsonl`）；
3. **网关脱敏局限**：单纯依赖 LLM 网关正则替换（如 Magpie），对普通无特征密码（如数据库密码 `pas12456`）极易漏脱敏，且可逆占位符容易被模型误改或因编码变形还原失败；
4. **缺少面向人的可视化管理**：[`fnox`](https://fnox.jdx.dev) 已经提供了非常成熟的本地钥匙串（支持 macOS Touch ID）、`age` 加密、KeePass、多项目继承、最小注入（`--only`）、流式脱敏（`--redact`）、`fnox mcp` 和审计能力，但缺少**让人顺手管理多项目/多渠道密钥的图形界面**，以及**一套开箱即用的 Agent 使用规范（Skill）**。

本项目不重复造加密轮子，而是做 **`fnox` 的薄封装（Thin Wrapper）**：
- **给人用**：轻量 Tauri v2 桌面端，集中管理全局与各个本地项目的密钥、多渠道 Provider、Agent 授权白名单与审计日志；
- **给 Agent 用**：跨平台 `SKILL.md`，让 Agent 只看到密钥元数据，通过 `fnox exec --only ... --redact` 或 `fnox mcp` 盲执行。

---

## 核心架构

```text
┌─────────────────────────── 给人维护（UI Wrapper） ───────────────────────────┐
│                                                                              │
│   Tauri v2 桌面端 (React + TypeScript + Rust)                                │
│   • 全局与多项目切换  • 元数据列表 / 按需单条查看  • .env 一键导入           │
│   • Provider 向导     • [mcp] 权限白名单与一键接入 • 审计日志面板            │
│                                      │                                       │
└──────────────────────────────────────┼───────────────────────────────────────┘
                                       ▼ 调用标准 fnox CLI / 读写标准 fnox.toml
┌───────────────────────────── fnox 核心引擎 ──────────────────────────────────┐
│                                                                              │
│   配置层: ~/.config/fnox/config.toml | <repo>/fnox.toml | fnox.local.toml    │
│   存储层: OS Keychain (+ macOS Touch ID) | age | KeePass | 1Password | Vault │
│   执行层: fnox exec --only <KEY> --redact  |  fnox mcp  |  fnox audit        │
│                                                                              │
└──────────────────────────────────────▲───────────────────────────────────────┘
                                       │
┌────────────────────────── 给 Agent 使用（零明文） ───────────────────────────┐
│                                                                              │
│   skill/safe-secret-exec/SKILL.md（跨平台作业规范）                          │
│   • 只用 fnox list 发现可用键名，严禁向用户索要、读取 .env 或调用 fnox get   │
│   • 缺密钥时调用 request_secret 或输出终端 fnox set 命令由人录入             │
│   • 执行强制带 --only <KEY> --redact --if-missing error，或走 fnox mcp       │
│                                                                              │
└──────────────────────────────────────────────────────────────────────────────┘
```

---

## 项目目标与范围（Scope）

### In Scope（本项目包含）

1. **跨平台 Agent Skill（`skill/safe-secret-exec/`）**
   - 独立、零重依赖的 `SKILL.md` 与场景模板（数据库、HTTP Auth、SSH/CLI 等），可直接安装到任何支持 Skills 的 Agent 中使用，不依赖桌面端；
   - 配套初始化脚本（`scripts/`），协助检测 `fnox` 环境并生成安全默认配置。
2. **轻量级 Tauri v2 桌面端（`desktop/`）**
   - **全局 + 本地多项目导航**：管理 `~/.config/fnox/config.toml` 与任意注册的本地项目（`fnox.toml` / `fnox.local.toml`），支持切换 Profile；
   - **密钥元数据列表与安全 CRUD**：默认仅展示键名、描述、Provider 与来源，不批量解密；支持新增/修改/删除、随机密码生成、`fnox check` 体检与 `.env` 一键导入；单条查看/复制按需解密并支持限时隐藏；
   - **多渠道 Provider 配置向导**：可视化配置 OS Keychain（含 macOS Touch ID 开关）、`age`（支持私钥托管进 Keychain）、KeePass `.kdbx` 以及常见外部密码库/云厂商；
   - **Agent 安全授权中心**：图形化管理 `fnox.toml` 中的 `[mcp]` 配置（默认禁用 `get_secret`，仅开放 `exec` / 可选 `request_secret` 与允许访问的 `secrets` 白名单），并支持一键生成 Skill 与 MCP 配置；
   - **审计日志面板**：可视化检索 `fnox audit` 访问记录。
3. **零锁定与极致轻量化**
   - 所有配置与密钥完全遵循 `fnox` 原生规范，UI 不自建密码库、不缓存明文；卸载 UI 后，所有配置和密钥在 `fnox` CLI 中 100% 原生可用；
   - 追求极小安装包与二进制体积。

### Out of Scope（本项目不做）

- **不做各 Agent 平台的自定义 Hook 拦截系统**：不同 Agent 的 Hook 协议差异较大、维护面散，硬边界隔离优先通过 `fnox mcp` 白名单与 macOS Touch ID 等底层机制实现；
- **不自研加密算法或私有密钥库格式**：加密、钥匙串读写、输出脱敏全部复用 `fnox`；
- **不自建 LLM API 网关脱敏（如 Magpie）或自定义 HTTPS MITM 代理**：如需 HTTP 出站域名白名单代理，直接引导使用 `fnox proxy`；
- **不做云端多租户 SaaS 或自建同步服务端**：跨设备/团队同步由 `fnox` 的 `age` + Git 或用户自选的外部 Provider（如 1Password / Bitwarden / Vault）完成。

---

## 技术栈与轻量化策略

| 层级 | 选型 | 选型理由与体积控制策略 |
| :--- | :--- | :--- |
| **核心引擎** | [`fnox`](https://fnox.jdx.dev) (Rust 单二进制) | 原生支持 Keychain / Touch ID / `age` / KeePass / 多云后端、`--only`、`--redact`、`fnox mcp`、`fnox audit` |
| **桌面外壳 & 后端** | **Tauri v2 + Rust** | 复用系统原生 WebView（macOS WKWebView），无需打包 Chromium；使用 `toml_edit` 保留注释改写配置；Release 开启 `opt-level = "z"`、`lto = true`、`codegen-units = 1`、`strip = true`、`panic = "abort"` |
| **桌面前端** | **React + TypeScript + Vite + Tailwind CSS (`pnpm`)** | 主流通用、构建产物小；严禁引入重型 UI 组件库 |
| **Skill & 初始化脚本** | **Markdown + Shell** | 零第三方依赖，可脱离桌面端独立分发与安装 |

---

## 规划目录结构

> 注：`skill/`、`scripts/`、`fnox` 协议文档与 `desktop/` Tauri v2 桌面端 MVP 已完成并通过编译与隔离测试；Phase 4 将聚焦发布瘦身与跨平台打包打磨。

```text
safe-secret-exec/
├── README.md                        # 项目说明、目标、范围与路线图
├── AGENTS.md                        # 面向 AI 协作开发的安全红线与工程规范
├── docs/
│   └── fnox-protocol.md             # fnox 1.51.0 实测 CLI / TOML / MCP / Audit 协议参考
├── skill/
│   └── safe-secret-exec/
│       └── SKILL.md                 # 独立可分发的 Agent Skill 核心规范
├── scripts/
│   ├── setup.sh                     # fnox 检查与全局安全基线初始化脚本
│   └── verify-phase2.sh             # 隔离环境下的 Phase 2 端到端自动化验证脚本
└── desktop/                         # Tauri v2 轻量桌面端
    ├── package.json
    ├── src/                         # React + TypeScript + Tailwind 前端（M1–M5）
    └── src-tauri/                   # Rust 后端（封装 fnox CLI、toml_edit 与非敏感偏好存储）
```

---

## 开发路线图（Roadmap）

- [x] **Phase 1 — 项目定义与工程规范**：完成 `README.md` 与 `AGENTS.md`，明确目标、范围与安全红线。
- [x] **Phase 2 — `fnox` 实测验证 + Skill 落地**：在本机验证 `fnox` 各子命令的真实输入输出协议（记录于 `docs/fnox-protocol.md`），完成 `skill/safe-secret-exec/SKILL.md`、`scripts/setup.sh` 与 `scripts/verify-phase2.sh`，并跑通 `fnox exec --only ... --redact` / `fnox mcp` 端到端验证。
- [x] **Phase 3 — Tauri v2 桌面端 MVP**：实现全局与本地多项目切换、密钥元数据列表与安全增删改/`.env` 导入、多渠道 Provider 配置、Agent `[mcp]` 安全授权中心与审计日志面板。
- [ ] **Phase 4 — 轻量化瘦身与发布打磨**：优化 Rust/前端产物体积、完善 macOS Touch ID 与异常提示、产出跨平台安装与打包流程。
