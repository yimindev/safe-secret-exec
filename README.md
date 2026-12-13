# safe-secret-exec

基于 [`fnox`](https://fnox.jdx.dev) 的本地密钥管理工具（`fnox UI` 桌面端 + Agent Skill）：把分散在各处的密码和密钥**统一加密管理**，并在运行各种命令时**按需注入**，避免在 Agent 对话中泄露密码。

![fnox UI](docs/fnox-ui.png)

> **安全边界说明**：本项目定位是**防君子不防小人**。如果 Agent 本身拥有本机 Shell 权限且主动绕过规范，无法在系统底层彻底阻止它读取密钥；但它可以有效避免**日常协作中的无意泄露**——不用在对话中明文输入密码，也避免 Agent 随手读取本地 `.env` 或把报错中的密钥带进上下文。

## 快速开始

### 1. 安装 `fnox UI`

前往 [GitHub Releases](https://github.com/yimindev/safe-secret-exec/releases) 下载安装包（支持 macOS / Windows）：

- **`full` 版**：内置 `fnox` CLI，下载即用；打开后点击**「安装到命令行」**即可让终端和 Agent 直接调用 `fnox`。
- **`lite` 版**：仅含桌面端（约 2 MB），需要额外安装 `fnox` CLI。

> 应用未做代码签名，首次打开可能触发系统默认安全告警，选择信任 / 允许运行即可。

### 2. 录入或导入密钥

首次打开按引导启用加密通道，之后在「全局通用」或项目工作空间中手动添加密钥，或直接拖入 `.env` 批量导入。

### 3. 安装 Agent Skill

将 [`skill/safe-secret-exec/`](skill/safe-secret-exec/) 复制到你所用客户端的 Skills 目录。配置完成后，日常交互效果如下：

```text
你：帮我查一下 dati 库里最近 5 条订单记录

Agent：
  1. fnox list --sources
     -> 读到 DB_PWD 及属性（user: dati、url: ...），不解密密码
  2. fnox exec --only DB_PWD --redact -- sh -c 'MYSQL_PWD="$DB_PWD" mysql -u dati ...'
     -> 仅在子进程注入密码并返回结果，若输出意外包含密码自动脱敏为 [REDACTED]
```

## 项目结构与技术栈

- **底层引擎**：[`fnox`](https://fnox.jdx.dev)（所有配置与密文直接保存在标准 `fnox` 配置文件中）
- **桌面端**（`desktop/`）：Tauri v2 + React 19 + TypeScript + Tailwind CSS + Rust（`toml_edit` 保真编辑）
- **Agent 规范**（`skill/safe-secret-exec/`）：独立可分发的纯 Markdown Skill
- **辅助脚本**（`scripts/`）：`fnox` 初始化与安全基线验证脚本

参与开发或 AI 协作请参考 [AGENTS.md](AGENTS.md)。
