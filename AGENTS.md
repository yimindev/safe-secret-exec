# AGENTS.md

本文件为参与 `safe-secret-exec` 仓库开发、调试或文档维护的所有 AI Agent 与协作者提供项目上下文、安全红线与工程约束。

---

## 1. 项目定位与核心原则

1. **Thin Wrapper over `fnox`**
   - 本项目的底层引擎是 [`fnox`](https://fnox.jdx.dev)。**禁止重造加密算法、自定义本地密钥库格式、或自行实现流式脱敏引擎**，除非实测证明 `fnox` 缺失某项必需能力且已明确决策补充。
2. **人机分离（Human-in-UI / Agent-via-Skill）**
   - **人**通过 `desktop/`（Tauri v2 桌面端）维护密钥、配置 Provider、管理 `[mcp]` 授权白名单与查看审计；
   - **Agent** 通过 `skill/safe-secret-exec/SKILL.md` 在零明文暴露的前提下调用 `fnox exec --only ... --redact` 或 `fnox mcp`。
3. **零锁定（Zero Lock-in）**
   - 所有配置与密钥状态必须保存在标准 `fnox` 配置文件（`~/.config/fnox/config.toml`、`<project>/fnox.toml`、`<project>/fnox.local.toml`）及 `fnox` 原生 Provider 中；
   - `desktop/` 最多只持久化非敏感的 UI 偏好与已注册项目路径列表，**绝不持久化任何密钥明文**。

---

## 2. 安全红线（不可违背）

以下规则在代码实现、测试和文档示例中均为**硬性约束**：

1. **禁止命令行参数传递明文密钥**
   - 在 Rust 后端或脚本中调用 `fnox set` 或任何外部命令时，**严禁将明文密钥放在 `argv` 命令行参数中**（防止被 `ps`、系统日志或崩溃转储捕获）；必须通过 `stdin` 管道传入并在使用后尽快清理内存缓冲。
2. **禁止明文落盘与前端持久化**
   - 严禁将密钥明文写入 `localStorage`、`sessionStorage`、`IndexedDB`、前端状态快照、应用日志文件或错误提示弹窗中。
3. **禁止列表加载时批量解密**
   - 密钥列表渲染、项目切换、`fnox check` 等常规视图只能读取元数据（如 `fnox list`）；
   - 仅当用户显式点击单条密钥的“查看/复制”时，才按需解密该单条记录（防止无意触发大面积解密或连续弹窗，如 macOS Touch ID），且 UI 需具备自动隐藏与剪贴板定时清理能力。
4. **Agent 最小权限默认安全（Secure by Default）**
   - 任何由本仓库生成或推荐的 `[mcp]` 配置，默认**必须禁用 `get_secret`**，默认仅启用 `exec`（按需开启 `request_secret`），并鼓励显式配置 `secrets = [...]` 白名单；
   - Skill 文档与生成命令中，调用 `fnox exec` 时必须显式带上 `--only <KEY>`、`--redact` 与 `--if-missing error`，避免全量注入无关密钥。
5. **配置文件保真编辑**
   - 修改 `fnox.toml` / `config.toml` 时，Rust 后端必须使用 **`toml_edit`** 保留原有注释、键顺序与格式，并采用原子写入方式；禁止用普通序列化整文件覆盖导致用户注释丢失。

---

## 3. 目录边界与轻量化约束

| 目录 | 边界要求 |
| :--- | :--- |
| `skill/` | 必须保持**独立可分发**。纯 Markdown（`SKILL.md`）与轻量示例，不依赖 `desktop/` 构建产物。 |
| `scripts/` | 辅助安装与初始化脚本（如检查 `fnox`、`init --global` 安全基线），保持幂等与可重复执行。 |
| `desktop/` | Tauri v2 桌面端，**严格控制最终二进制与安装包体积**。 |

### 轻量化编码约束（`desktop/`）
- **前端**：仅使用 `React + TypeScript + Vite + Tailwind CSS`（由 `pnpm` 管理）及轻量图标库；**禁止引入重型 UI 组件库**（如 Ant Design、MUI 等）或不必要的运行时 polyfill。
- **Rust 后端**：严格克制 Cargo 依赖数量，只引入确实必要的 crate（如 `tauri`、`serde`、`serde_json`、`toml_edit`）；`Cargo.toml` 的 `[profile.release]` 必须配置体积优化项（`opt-level = "z"`、`lto = true`、`codegen-units = 1`、`strip = true`、`panic = "abort"`）。

---

## 4. 开发与验证规范

1. **先实测，后封装**
   - 在编写调用 `fnox` 的 Rust 封装或 Skill 指令前，必须先在本机执行实际 `fnox` 二进制确认各子命令的参数、JSON/文本输出格式、环境变量与退出码，**禁止凭猜测或过时记忆硬编码 CLI 协议**。
2. **测试环境严格隔离**
   - 所有自动化测试与本地验证必须使用临时目录配合 `FNOX_CONFIG_DIR`（及隔离的测试密钥/Provider），**严禁读写开发机用户的真实 `~/.config/fnox` 或真实个人系统钥匙串条目**。
3. **变更验证门槛**
   - 修改 `desktop/src-tauri/`：必须运行 `cargo check` 与 `cargo test`（使用临时测试配置验证）；
   - 修改 `desktop/src/`：必须运行 TypeScript 类型检查与 `pnpm build`；
   - 修改 `skill/` 或 `scripts/`：必须在隔离的 `FNOX_CONFIG_DIR` 临时环境中实际验证初始化脚本、Skill 指引命令、`fnox exec --only ... --redact` 脱敏效果以及 `fnox mcp` 权限边界。
