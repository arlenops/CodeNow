# 待验证事项与后续工作

## 上线前必须实测（需要真实环境，代码里做不了）

- [ ] **ChatGPT 桌面端首次使用 Codex 是否要求登录 ChatGPT 账号。** 如果必须，只能在客户端里做图文引导。
- [ ] **桌面端能否读到写在 config.toml 里的密钥**（`experimental_bearer_token`）。不行就把站点配置的 `codex.key_placement` 改成 `auth_json`。
- [ ] **启动器**：macOS 的应用名 `ChatGPT`、Windows 开始菜单名 `ChatGPT` 和进程名 `ChatGPT.exe` 是否正确（`crates/codenow-core/src/launcher.rs`）。
- [ ] **New API**（接口已按 QuantumNous/new-api 源码核对，并有模拟服务器测试）：
  - [ ] 真实站点上走一遍：密码登录 → 安全验证 → 创建 PAT；开了「密码加密传输」的站点；开了两步验证的账号。
  - [ ] 易支付返回字段、Stripe `pay_link` 在真实站点上的表现。
- [ ] **Sub2API**（接口已按 Wei-Shaw/sub2api 源码核对）：在真实站点上走一遍登录、刷新、充值；开了验证码的站点只能用浏览器登录。
- [ ] 各分组的上游渠道是否支持 `/v1/responses`。
- [ ] 系统钥匙串在 macOS / Windows 上的首次授权弹窗表现。

## 已完成

- [x] New API：创建 PAT 前先做安全验证（`POST /api/verify` 拿 `X-Security-Proof`）；修正了 PAT 权限名（`read` / `write` / `reveal`）；每次登录撤销旧的 CodeNow PAT，避免超过 20 个上限。
- [x] New API：密码加密传输（RSA-OAEP + AES-GCM 的 v2 格式，已和 new-api 的 Go 解密代码交叉验证）。
- [x] New API：客户端内两步验证（`flow_token` + `POST /api/user/login/verify`）。开了两步验证的账号保留可刷新的登录会话（刷新 cookie + `Origin` 校验），不再创建 PAT；只有通行密钥的账号提示改用浏览器登录。
- [x] 浏览器桥接页（New API）：按新版流程做安全验证后创建 PAT，支持加密密码。
- [x] Sub2API 浏览器登录：桥接页把会话交给客户端后清除浏览器里的登录状态，不再和客户端共用会轮换的刷新令牌；`totp_code` 去空格。
- [x] 会话存系统钥匙串（服务名 `CodeNow`，账户名为站点 ID）；钥匙串不可用时退回 0600 文件，旧文件自动迁移（`src-tauri/src/codenow/session_store.rs`）。
- [x] 充值二维码组件（`qrcode.react`）。
- [x] 界面接入 i18n（`src/codenow/i18n.ts`，中文 / 英文，设置页可切换）。
- [x] 运营后台：表单编辑器（保留 JSON 高级模式）、从站点导入分组、多管理员（owner / editor，PBKDF2 存储）、修改密码。
- [x] 数据目录与 CC Switch 分开：`~/.codenow`（站点包为 `~/.codenow-<站点>`），上游写死 `~/.cc-switch` 的地方统一改为 `config::APP_DIR_NAME`。
- [x] 托盘、托盘面板、窗口标题、开机自启名称使用软件名；单站点模式下托盘只保留「打开」和「退出」。
- [x] 自动更新：去掉 CC Switch 的公钥；站点包用 `scripts/codenow-build.mjs` 传入运营者自己的公钥，不传则关闭自动更新。
- [x] 每个站点独立的应用标识（`com.codenow.<站点>`）和深链接协议（`codenow-<站点>://`），同一台电脑可以装多个站点的客户端。
- [x] 上游的 GitHub Actions：删除同步 R2、stale、labeler、schema-version、赞助链接、CODEOWNERS；上游发布流程只允许手动干跑。

## 贴牌与发布（需要运营者自己的证书和素材）

- [ ] 图标（`src-tauri/icons/`）。
- [ ] macOS 签名与公证、Windows 代码签名证书。
- [ ] 生成自己的更新签名密钥（`pnpm tauri signer generate`），私钥只放在构建机或 CI 机密里。
- [ ] 站点包的发布流水线（目前用 `scripts/codenow-build.mjs` 在本地或自建 CI 上构建）。
