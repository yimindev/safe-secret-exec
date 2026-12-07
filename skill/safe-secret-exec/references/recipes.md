# 跨平台安全执行配方（Recipes）

以下示例均遵循：`fnox` 参数放在 `--` 之前、用 `--only` 最小注入，并通过管道/重定向确保即使在 PTY 环境中 `--redact` 也能正常生效。

## 1. 运行应用程序、本地服务与测试

在执行本地后端、脚本、CLI 工具或集成测试时，直接把启动命令放在 `--` 之后（支持用通配符如 `STRIPE_*`、`AWS_*` 匹配一组键）：

```sh
# 启动本地开发服务（Node / Python / Rust / Go）
fnox exec --only 'DATABASE_URL,STRIPE_*' --redact --if-missing error -- npm run dev 2>&1 | cat
fnox exec --only 'DATABASE_URL,API_KEY' --redact --if-missing error -- python3 app.py 2>&1 | cat
fnox exec --only DATABASE_URL --redact --if-missing error -- cargo run 2>&1 | cat
fnox exec --only DATABASE_URL --redact --if-missing error -- go run . 2>&1 | cat

# 运行需要真实环境变量的集成测试 / E2E 测试
fnox exec --only 'TEST_DB_URL,OPENAI_API_KEY' --redact --if-missing error -- pytest tests/integration 2>&1 | cat
fnox exec --only 'BASE_URL,API_TOKEN' --redact --if-missing error -- pnpm test:e2e 2>&1 | cat
```

> **提示**：自定义 Python/Node/Go 程序应从 `os.environ` / `process.env` / `os.Getenv` 读取凭证，并在捕获异常时避免把包含密码的连接串（DSN）或 `Authorization` 请求头直接打印进堆栈或日志。

## 2. 数据库操作

### PostgreSQL（`psql`）

```sh
# 使用 DATABASE_URL（单引号 sh -c 将变量展开延迟到 fnox 注入之后）
fnox exec --only DATABASE_URL --redact --if-missing error -- \
  sh -c 'psql "$DATABASE_URL" -c "SELECT current_database(), current_user;"' 2>&1 | cat

# 当主机/用户/库名分开传入时，使用 PGPASSWORD
fnox exec --only PGPASSWORD --redact --if-missing error -- \
  psql -h 127.0.0.1 -U app -d mydb -c "\dt" 2>&1 | cat
```

### MySQL（`mysql`）

通过环境变量 `MYSQL_PWD` 传密码（不要把 `-p"$PASS"` 放进 `argv`）：

```sh
fnox exec --only MYSQL_PWD --redact --if-missing error -- \
  mysql -h 127.0.0.1 -u app mydb -e "SHOW TABLES;" 2>&1 | cat
```

### Redis（`redis-cli`）

通过环境变量 `REDISCLI_AUTH` 传密码（不要把 `-a "$PASS"` 放进 `argv`）：

```sh
fnox exec --only REDISCLI_AUTH --redact --if-missing error -- \
  redis-cli -h 127.0.0.1 -p 6379 PING 2>&1 | cat
```

## 3. HTTP 请求（`curl`）

### 通过标准输入配置（`-K -`）传递 Bearer Token

使用 `-K -` 从 `stdin` 读取请求头配置，避免 `Authorization` 出现在进程命令行参数中：

```sh
fnox exec --only API_TOKEN --redact --if-missing error -- sh -c '
  printf "header = \"Authorization: Bearer %s\"\n" "$API_TOKEN" |
    curl -sS --fail-with-body -K - https://api.example.com/v1/me
' 2>&1 | cat
```

### Basic 认证与调试开关禁忌

- **严禁配合 `-v`、`--trace` 或 `--trace-ascii` 使用**：`-v` 会把 `Authorization: Basic <base64>` 打印到 `stderr`；经 Base64 编码后的字符串不再匹配原始密码，`--redact` 无法脱敏。
- 通过 `-K -` 写入 `user = "username:password"`，且不要开启调试输出：
  ```sh
  fnox exec --only API_USER,API_PASS --redact --if-missing error -- sh -c '
    printf "user = \"%s:%s\"\n" "$API_USER" "$API_PASS" |
      curl -sS --fail-with-body -K - https://api.example.com/status
  ' 2>&1 | cat
  ```
- 不要打印拼接好的请求头或包含凭证的请求体。

## 4. 临时凭据文件与缓存刷新

### 文件型凭证（`as_file = true`）

当外部工具要求传入文件路径（例如 `GOOGLE_APPLICATION_CREDENTIALS`、TLS 私钥、kubeconfig）：
- **不要**在工作区写入临时明文文件。
- 在 `fnox.toml` 的 `[secrets.<KEY>]` 下配置 `as_file = true`，`fnox exec` 会自动创建临时私有文件、把路径赋给环境变量，并在命令退出后删除。

### 绕过 Daemon 缓存（`--refresh`）

如果用户刚轮换了密钥，但 `fnox` daemon 仍返回旧缓存值：

```sh
fnox exec --only API_TOKEN --refresh API_TOKEN --redact --if-missing error -- \
  sh -c '...' 2>&1 | cat
```

## 5. Windows（PowerShell）等价写法

在 Windows 上，通过 PowerShell 管道转发输出（`2>&1 | ForEach-Object { "$_" }`）确保原生流处于非 TTY 重定向状态以激活 `--redact`；如内联引用环境变量，必须用单引号包裹 `-Command '...'`（变量写作 `$env:KEY`），防止外层提前展开：

```powershell
# 运行本地应用 / 服务
fnox exec --only 'DATABASE_URL,API_KEY' --redact --if-missing error -- `
  npm run dev 2>&1 | ForEach-Object { "$_" }

# PowerShell 7 (pwsh) 或 Windows PowerShell (powershell) 内联引用环境变量
fnox exec --only DATABASE_URL --redact --if-missing error -- `
  pwsh -NoProfile -Command 'psql $env:DATABASE_URL -c "\dt"' 2>&1 | ForEach-Object { "$_" }
```

```powershell
# 在 PowerShell 中发起带鉴权的 HTTP 请求（不回显请求头）
fnox exec --only API_TOKEN --redact --if-missing error -- pwsh -NoProfile -Command '
  $resp = Invoke-RestMethod -Uri "https://api.example.com/v1/me" -Headers @{ Authorization = "Bearer $env:API_TOKEN" }
  $resp | ConvertTo-Json -Depth 5
' 2>&1 | ForEach-Object { "$_" }
```
