---
name: safe-secret-exec
description: 通过 fnox CLI 零明文注入密钥并执行命令，避免密码、Token、API Key 进入上下文。需要真实凭证运行程序、服务、脚本、查库、调鉴权接口，或查看密钥与迁移 .env 时使用；纯写代码或假数据单测时不用。
compatibility: 依赖本机已安装 fnox CLI (https://fnox.jdx.dev)
---

# safe-secret-exec：零明文密钥执行规范

大模型上下文、工具输出和会话记录（`transcript.jsonl`）都会明文留存，普通密码一旦打印也无法靠网关正则兜底。必须把解密限制在 `fnox` 子进程内，让密钥只短暂存在于子进程内存中。

## 安全红线

1. **严禁向用户索要明文密码**：缺密钥时交给 **`fnox UI`** 或 `fnox set` 录入。
2. **严禁读取明文密钥文件**：不要查看 `.env`、`.env.*`（`.env.example` / `.env.template` 除外）、`age.txt`、`*.kdbx` 或 `~/.ssh/*` 私钥——迁移 `.env` 时也不例外。
3. **严禁打印或导出密钥值**：禁用 `fnox get`、`fnox list --values`、`fnox export`、不带 `--describe` 的 `fnox env --json`、`env`、`printenv`、`set`、`echo "$SECRET"`。
4. **严禁通过命令行参数（`argv`）传密钥**：`ps`、Shell 历史和崩溃日志会捕获参数。
5. **不要用 `fnox check` 发现密钥**：它会触发 Provider 解析（可能连续弹 macOS Touch ID），发现键名只用元数据命令。

## 三步工作流

### 1. 查元数据（零解密）

```sh
fnox list --sources          # 键名、Provider、来源文件、备注（不解密）
fnox env --json --describe   # 机器可读元数据（不解析值）
fnox profiles                # 可用环境 Profile
fnox config-files            # 当前生效的配置文件链（项目 -> 上级 -> 全局）
```

- 切换环境时把 `-P <PROFILE>` 放在子命令前（如 `fnox -P staging list`）。
- `description` 中可能包含通过 `fnox UI` 维护的关联属性（如 `user=... | domain=... | ip=...`）；Agent 可直接读取这些非敏感上下文构造命令参数，再通过 `fnox exec --only ... --redact` 仅注入密钥本身。
- 若未装 `fnox`、未初始化或只有 `.env`，先读 [references/troubleshooting-and-setup.md](references/troubleshooting-and-setup.md)。

### 2. 缺密钥时引导人工录入

当 `fnox list --sources` 缺少所需键名时，告知用户精确的键名、作用域（项目/全局）及 Profile，提供以下任一录入方式，并请用户完成后确认（勿贴明文）：

- **fnox UI**（[桌面端](https://github.com/yimindev/safe-secret-exec)）：在对应项目或「通用密钥」中点击「添加密钥」或「导入 .env」。
- **终端命令**：
  ```sh
  fnox set <KEY_NAME>                 # 当前项目（default）
  fnox -P <PROFILE> set <KEY_NAME>    # 指定项目 Profile
  fnox set -g <KEY_NAME>              # 全局（~/.config/fnox/config.toml）
  ```

### 3. 用 `fnox exec` 盲执行

所有 `fnox` 参数放在 `--` 之前，按最小集合注入并强制输出脱敏：

```sh
fnox exec --only <KEY1,KEY2> --redact --if-missing error -- <COMMAND> [ARGS...]
```

- `--only`（支持通配符如 `AWS_*`）只解密并注入所需密钥；`--if-missing error` 缺密即中止；`--redact` 将非 TTY 流中的密钥（长度 >= 3）替换为 `[REDACTED]`。
- **单引号延迟展开 + 强制非 TTY 管道**：`fnox exec --redact` 默认不脱敏直连 TTY，而 Agent 执行器常分配 PTY；POSIX 下用 `sh -c '...'` 配合 `2>&1 | cat`：
  ```sh
  fnox exec --only DATABASE_URL --redact --if-missing error -- sh -c 'psql "$DATABASE_URL" -c "\dt"' 2>&1 | cat
  ```
- **避开 `--redact` 盲区**：
  - 编码/变形会绕过原串匹配：严禁 `curl -v`/`--trace`/`-i`（Base64 Basic 头不会脱敏）或 `set -x`；
  - Python/Node/Go 客户端异常堆栈可能带出连接串或请求头，脚本内需捕错脱敏；
  - 勿把 `$SECRET` 写入工作区临时文件，需文件路径时在 `fnox.toml` 设 `as_file = true`。

## 扩展参考

- [references/recipes.md](references/recipes.md) — **运行程序/本地服务/集成测试**、PostgreSQL/MySQL/Redis、`curl`、文件凭据与 **Windows PowerShell** 写法。
- [references/troubleshooting-and-setup.md](references/troubleshooting-and-setup.md) — 安装、`age` 兼容、`.env` 安全迁移、`fnox scan`、排障，以及可选 `fnox mcp` / `fnox proxy` 加固。
