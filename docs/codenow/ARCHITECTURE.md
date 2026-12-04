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
   - 账号密码：客户端直接调用中转站登录接口。New API 登录后会再创建一个长期有效、权限受限的个人访问令牌（PAT）；Sub2API 使用登录令牌 + 刷新令牌。
   - 浏览器登录：客户端打开 `bridge_url?state=…`，用户在浏览器里确认后，桥接页跳转 `codenow://auth?state=…&uid=…&token=…`，客户端校验 `state` 后保存会话。适用于开了验证码、两步验证或第三方登录的站点。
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
  store.rs       会话存储（目前是 0600 权限的文件，计划换成系统钥匙串）

src-tauri/src/codenow/mod.rs   Tauri 命令 codenow_*，浏览器登录回调
src/codenow/                   界面：CodeNowApp + pages/*
console/internal/              site（结构与校验）、store、signing、server（接口 + 管理页面）
```

## 安全边界

- **管理员密钥**：客户端和运营后台都不保存中转站的管理员密钥。所有中转站调用都以用户身份进行。
- **站点配置**：只接受运营后台私钥签名的配置。私钥在 `console` 数据目录的 `signing.key`，丢失后需要重新打包所有客户端，务必备份。
- **会话**：保存在 `~/.codenow/session.json`（仅当前用户可读）。New API 的 PAT 只申请了个人资料、密钥、钱包相关权限。
- **Codex 配置文件**：含分组密钥，写入时设为仅当前用户可读。退出登录时可选择从配置中移除。
- **浏览器回调**：带随机 `state`，客户端只接受自己发起的那一次登录；桥接页需要用户点击确认才会授权。

## 两种面板的差异

| | New API | Sub2API |
| --- | --- | --- |
| 接口前缀 | `/api` | `/api/v1` |
| 响应格式 | `{success, message, data}` | `{code: 0, message, data}` |
| 登录凭证 | 个人访问令牌（长期） | 登录令牌（默认 24 小时）+ 刷新令牌 |
| 分组标识 | 分组名 | 数字分组 ID |
| 取完整密钥 | 列表里是掩码，需 `POST /api/token/{id}/key` | 列表直接返回 |
| 充值 | 易支付（表单）/ Stripe（链接）/ 兑换码 | 下单返回支付链接或二维码 / 兑换码 |
