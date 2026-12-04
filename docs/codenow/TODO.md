# 待验证事项与后续工作

## 上线前必须实测

- [ ] **ChatGPT 桌面端首次使用 Codex 是否要求登录 ChatGPT 账号。** 如果必须，只能在客户端里做图文引导。
- [ ] **桌面端能否读到写在 config.toml 里的密钥**（`experimental_bearer_token`）。不行就把站点配置的 `codex.key_placement` 改成 `auth_json`。
- [ ] **启动器**：macOS 的应用名 `ChatGPT`、Windows 开始菜单名 `ChatGPT` 和进程名 `ChatGPT.exe` 是否正确（`crates/codenow-core/src/launcher.rs`）。
- [ ] **New API**：
  - [ ] 新版登录后创建 PAT（`POST /api/user/access_tokens`）是否需要额外安全验证；不需要的话会走长期令牌，需要的话目前会退回短期登录令牌。
  - [ ] 开启了「密码加密传输」的站点，登录需要 `password_encrypted` + `encryption_key_id`，尚未实现。
  - [ ] 客户端内两步验证登录尚未实现（New API 的待验证状态存在浏览器 cookie 里），目前提示改用浏览器登录。
  - [ ] 易支付返回字段、Stripe `pay_link` 在真实站点上的表现。
- [ ] **Sub2API**：用户端接口来自前端源码，没有官方文档，需要在真实站点上逐个验证；开了验证码的站点只能用浏览器登录。
- [ ] 各分组的上游渠道是否支持 `/v1/responses`。

## 框架里留下的 TODO

- [ ] 会话改存系统钥匙串（`crates/codenow-core/src/store.rs`）。
- [ ] 充值二维码目前显示为文本，需要接一个二维码组件（`src/codenow/pages/AccountPage.tsx`）。
- [ ] 界面文案目前直接写中文，后续接入 i18n。
- [ ] 运营后台的站点编辑是 JSON 文本框，后续做成表单；登录目前是单一管理员密码。
- [ ] Sub2API 浏览器登录目前共享浏览器的登录令牌，客户端刷新令牌后浏览器可能被登出；最好让桥接页为客户端单独签发会话。

## 贴牌与发布

- [ ] 自动更新：地址已指向本仓库 Releases，公钥仍是 CC Switch 的，需换成自己生成的（`src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`）。
- [ ] 数据目录与 CC Switch 分开：上游在多处写死了 `~/.cc-switch`（`config.rs`、`settings.rs`、`panic_hook.rs`、`services/backup_storage.rs`、`agy_config.rs` 等），需要统一改成独立目录。
- [ ] 托盘提示、开机自启名称等处仍是「CC Switch」（`tray.rs`、`auto_launch.rs`、`tray_panel.rs`）。
- [ ] 单站点模式下隐藏或精简托盘菜单里与多供应商相关的项。
- [ ] 图标、macOS 公证、Windows 代码签名。
- [ ] 上游的 GitHub Actions（发布、同步 R2、赞助链接、CODEOWNERS 等）会在本仓库触发，按需停用或修改。
