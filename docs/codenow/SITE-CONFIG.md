# 站点配置字段

运营后台里编辑的就是这份 JSON（`site_id` 和 `version` 由后台管理）。完整示例见 [site.example.json](site.example.json)。

客户端（`crates/codenow-core/src/site.rs`）和运营后台（`console/internal/site/site.go`）各有一份结构定义，**改字段时两边要一起改**，`console/testdata/signed_site.json` 的跨语言测试会帮你发现不一致。

| 字段 | 说明 |
| --- | --- |
| `site_id` | 站点 ID，小写字母、数字和 `-`，打包时写进客户端 |
| `name` | 中转站名称 |
| `panel` | `new_api` 或 `sub2_api` |
| `site_url` | 面板网址，如 `https://relay.example.com`，必须是 https |
| `api_base_url` | 写进 Codex 的接口地址，一般是 `site_url` + `/v1` |
| `brand.app_name` | 客户端显示的软件名，不填用 `name` |
| `brand.logo_url` / `primary_color` / `support_url` | Logo、主题色（预留）、客服链接 |
| `login.mode` | `password`（软件内账号密码）、`browser`（浏览器登录）、`both` |
| `login.bridge_url` | 浏览器登录桥接页地址，`browser` / `both` 时必填，见 [bridge/README.md](../../bridge/README.md) |
| `login.register_url` | 注册页链接 |
| `groups[].id` | New API 填分组名；Sub2API 填数字分组 ID |
| `groups[].display_name` / `description` | 客户端里显示的名称和说明 |
| `groups[].default_model` | 同步这个分组时写进 Codex 的模型名 |
| `groups[].codex_ready` | 这个分组的上游渠道支持 `/v1/responses` 才设为 `true`，否则客户端不显示 |
| `topup.methods` | 支付方式 ID，与面板一致：New API 如 `alipay`、`wxpay`、`stripe`；Sub2API 如 `alipay`、`wxpay`、`easypay` |
| `topup.amounts` | 预设充值金额按钮 |
| `topup.redeem_enabled` | 是否显示兑换码入口 |
| `notice` | 客户端顶部公告 |
| `codex.provider_id` | 写进 `[model_providers.<id>]` 的名字，默认 `codenow` |
| `codex.key_placement` | `bearer_token`（默认，密钥写在 config.toml，不动 auth.json）或 `auth_json`（cc-switch 的写法） |
| `codex.wire_api` | 默认 `responses` |
| `version` | 每次保存自动加 1 |
