# 架构说明

## 三个部分

| 部分 | 技术 | 职责 |
| --- | --- | --- |
| 运营后台 `console/` | Go 标准库，单个二进制 | 运营者配置站点；对站点配置签名并通过公开接口下发 |
| 客户端 | Tauri（cc-switch 二开）+ `crates/codenow-core` | 用户登录、充值、选分组、同步密钥到 Codex 配置、启动 ChatGPT 桌面端 |
| 桥接页 `bridge/` | 一个静态 HTML | 部署在中转站域名下，把浏览器里的登录状态交给客户端 |

中转站本身（New API / Sub2API）不需要改动。

## 核心闭环

1. **启动**：客户端用打包时写入的站点 ID 去运营后台拉取站点配置，用内置公钥验签。拉取失败时用上次缓存的签名配置。
2. **登录**：
   - 账号密码：客户端直接调用中转站登录接口。
     - New API：站点开了「密码加密传输」时，先取 `/api/user/login/encryption-key`，用 RSA-OAEP + AES-GCM 加密密码。登录成功后用密码做一次安全验证（`POST /api/verify` → `X-Security-Proof`），创建长期有效、权限受限的个人访问令牌（PAT），并撤销之前的 CodeNow PAT。账号开了两步验证时，登录返回 `flow_token`，客户端让用户输入验证码后调用 `/api/user/login/verify`；这种账号不创建 PAT（那需要再输一次验证码），保留可刷新的登录会话（`new_api_refresh` cookie）。只有通行密钥的账号改用浏览器登录。
     - Sub2API：登录令牌 + 刷新令牌（刷新令牌会轮换）；两步验证在客户端内完成。
   - 浏览器登录：客户端打开 `bridge_url?state=…`，用户在浏览器里确认后，桥接页跳转 `codenow://auth?state=…&uid=…&token=…`（站点包为 `codenow-<站点>://auth`），客户端校验 `state` 后保存会话。适用于开了验证码、通行密钥或第三方登录的站点。New API 桥接页在浏览器里完成安全验证并创建 PAT；Sub2API 桥接页把会话交给客户端后清除浏览器里的登录状态，避免两边共用一个会轮换的刷新令牌。
3. **账户与充值**：读取余额；充值时向中转站下单，拿到支付链接后用系统浏览器打开（易支付是表单提交，客户端会生成一个自动提交的本地页面），客户端轮询余额直到到账。也支持兑换码。
4. **选分组并同步**：只展示运营者标记为「支持 Codex」且用户有权使用的分组。点「同步」时：
   - 在用户账号下查找名为 `codenow-<分组>` 的密钥，没有就创建，然后取出完整密钥；
   - 备份 `~/.codex/config.toml`，写入 `[model_providers.codenow]`（站点地址、密钥、`wire_api = "responses"`），并把顶层 `model` / `model_provider` 指向它。用户的其他配置原样保留。
5. **一键启动**：关闭正在运行的 ChatGPT 桌面端，等它退出后重新打开，让 Codex 读到新配置。没安装就引导下载。

## 代码位置

```
crates/codenow-core/src/
  site.rs        站点配置结构、验签、从运营后台拉取
  relay/mod.rs   RelayAdapter 统一接口和数据结构
  relay/newapi.rs、relay/sub2api.rs   两种面板的实现（每个文件开头列了用到的接口）
  codex.rs       合并写入 / 移除 / 备份恢复 Codex 配置
  sync.rs        「同步」流程：确保分组密钥 → 写配置
  launcher.rs    macOS / Windows 重启 ChatGPT 桌面端
  relay/password_crypto.rs   New API 密码加密传输
  store.rs       会话存储接口 + 0600 文件实现

src-tauri/src/codenow/mod.rs   Tauri 命令 codenow_*，浏览器登录回调
src-tauri/src/codenow/session_store.rs   会话存系统钥匙串，失败时退回文件
src/codenow/                   界面：CodeNowApp + pages/*，i18n.ts（codenow 命名空间）
scripts/codenow-build.mjs      按站点打包
console/internal/              site（结构与校验）、store、signing、admins（管理员账号）、server（接口 + 管理页面）
```

## 安全边界

- **管理员密钥**：客户端和运营后台都不保存中转站的管理员密钥。所有中转站调用都以用户身份进行。
- **站点配置**：只接受运营后台私钥签名的配置。私钥在 `console` 数据目录的 `signing.key`，丢失后需要重新打包所有客户端，务必备份。
- **会话**：保存在系统钥匙串（服务名 `CodeNow`，账户名为站点 ID）；钥匙串不可用时退回数据目录下仅当前用户可读的 `session.json`。New API 的 PAT 只申请了个人资料、密钥、钱包相关权限。
- **运营后台**：管理员密码用 PBKDF2-SHA256（60 万次）存储；会话 cookie 带 HMAC 签名，每次请求都会确认管理员仍存在。只有 owner 能管理其他管理员。
- **自动更新**：只信任打包时传入的运营者公钥；没有公钥的包不检查更新。
- **Codex 配置文件**：含分组密钥，写入时设为仅当前用户可读。退出登录时可选择从配置中移除。
- **浏览器回调**：带随机 `state`，客户端只接受自己发起的那一次登录；桥接页需要用户点击确认才会授权。

## 两种面板的差异

| | New API | Sub2API |
| --- | --- | --- |
| 接口前缀 | `/api` | `/api/v1` |
| 响应格式 | `{success, message, data}` | `{code: 0, message, data}` |
| 登录凭证 | 个人访问令牌（长期）；两步验证账号为可刷新的登录会话 | 登录令牌（默认 24 小时）+ 刷新令牌 |
| 分组标识 | 分组名 | 数字分组 ID |
| 取完整密钥 | 列表里是掩码，需 `POST /api/token/{id}/key` | 列表直接返回 |
| 充值 | 易支付（表单）/ Stripe（链接）/ 兑换码 | 下单返回支付链接或二维码 / 兑换码 |
