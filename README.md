# CodeNow

**中转站专属的 Codex 桌面客户端。** 小白用户装好就能用：在软件里登录、充值、选分组，点一下「同步」自动创建该分组的密钥并写入本机 Codex 配置，再点「一键启动」打开 ChatGPT 桌面端开始写代码。

CodeNow 基于开源项目 [CC Switch](https://github.com/farion1231/cc-switch)（MIT）二次开发，同时适配 [New API](https://github.com/QuantumNous/new-api) 和 [Sub2API](https://github.com/Wei-Shaw/sub2api) 两种中转站面板。

> 当前状态：**框架阶段**。核心逻辑、界面骨架和运营后台已经能跑通测试，但还没有在真实站点和真实 ChatGPT 桌面端上做端到端验证，见 [待验证事项](docs/codenow/TODO.md)。

## 仓库结构

| 目录 | 内容 |
| --- | --- |
| `crates/codenow-core/` | 客户端核心（Rust，不依赖界面）：站点配置验签、New API / Sub2API 适配器、写入 Codex 配置、重启 ChatGPT 桌面端 |
| `src-tauri/src/codenow/` | 把核心逻辑暴露给界面的 Tauri 命令，以及浏览器登录回调 `codenow://auth` |
| `src/codenow/` | 单站点模式界面：登录、分组与同步、账户与充值、启动、设置 |
| `console/` | 运营后台（Go，零依赖）：管理站点配置，签名后下发给客户端 |
| `bridge/` | 浏览器登录桥接页，部署在中转站自己的域名下 |
| `docs/codenow/` | 架构、站点配置字段、打包、跟进上游的说明 |
| 其余目录 | CC Switch 上游代码，尽量不改，方便合并上游更新 |

## 工作方式

```
运营后台 ──签名的站点配置──▶ 客户端 ──用户身份调用──▶ 中转站（New API / Sub2API）
                               │
                               ├─ 写入 ~/.codex/config.toml
                               └─ 重启 ChatGPT 桌面端 ──模型请求──▶ 中转站
```

- 中转站的管理员密钥**不进客户端，也不进运营后台**。登录、建密钥、充值都用用户自己的身份完成。
- 站点配置用 Ed25519 签名，公钥在打包时写进客户端，防止被篡改成钓鱼站点。
- 写 Codex 配置前自动备份，只改 CodeNow 自己的 provider，用户原有的设置和 MCP 服务器都会保留。

详见 [架构说明](docs/codenow/ARCHITECTURE.md)。

## 本地开发

```bash
# 1. 客户端核心（不需要 Tauri 依赖）
cd crates/codenow-core && cargo test

# 2. 运营后台
cd console && CODENOW_ADMIN_PASSWORD='至少12位的密码' go run .
#   首次启动用这个密码创建管理员 admin（之后可在后台改密码、加管理员）
#   打开 http://localhost:8080 新建站点

# 3. 客户端（需要 Tauri 的系统依赖，见 CC Switch 的开发文档）
pnpm install
cp docs/codenow/site.example.json ~/.codenow/site.dev.json   # 改成你的测试站点
pnpm dev
#   设置 VITE_CODENOW_MODE=off 可切回 CC Switch 原版界面
```

开发版在没有配置运营后台时，会读取 `~/.codenow/site.dev.json`（或 `CODENOW_SITE_FILE` 指定的文件）作为站点配置，不验签。正式版必须从运营后台获取签名配置，用 `node scripts/codenow-build.mjs --site <站点> --console <地址>` 打包，详见 [BUILD.md](docs/codenow/BUILD.md)。

## 文档

- [架构说明](docs/codenow/ARCHITECTURE.md)
- [站点配置字段](docs/codenow/SITE-CONFIG.md)
- [为站点打包客户端](docs/codenow/BUILD.md)
- [待验证事项与后续工作](docs/codenow/TODO.md)
- [浏览器登录桥接页部署](bridge/README.md)
- [运营后台部署](console/README.md)
- [跟进上游 CC Switch](docs/codenow/UPSTREAM.md)
- [待验证事项与后续工作](docs/codenow/TODO.md)

## 许可

MIT。CC Switch 部分版权归原作者所有，见 [LICENSE](LICENSE)。
