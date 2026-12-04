# 为站点打包客户端

每个站点一个专属安装包。打包时通过环境变量写入三个值，运行时客户端只认这个站点、只信这把公钥。

## 1. 在运营后台拿到构建参数

在后台选中站点，点「构建参数」，会得到：

```
CODENOW_SITE_ID=myrelay
CODENOW_CONSOLE_URL=https://console.example.com
CODENOW_CONFIG_PUBKEY=6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=
```

也可以调用 `GET /api/admin/sites/{id}/build-env`（需要登录）或 `GET /api/public/pubkey`。

## 2. 打包

```bash
export CODENOW_SITE_ID=myrelay
export CODENOW_CONSOLE_URL=https://console.example.com
export CODENOW_CONFIG_PUBKEY=...
pnpm install
pnpm build
```

这三个变量由 `src-tauri/src/codenow/mod.rs` 里的 `option_env!` 在编译时读取。缺任何一个时，正式版会提示「未配置站点」，开发版会改读 `~/.codenow/site.dev.json`。

## 3. 贴牌（发布前必须处理）

以下几项目前还是框架状态，见 [TODO.md](TODO.md)：

- 软件名、图标：`src-tauri/tauri.conf.json` 的 `productName`（已改为 CodeNow）、`src-tauri/icons/`；每个站点可以在打包前替换。
- 应用标识：`identifier` 已改为 `com.codenow.desktop`。同一台电脑装多个站点的客户端时，需要按站点区分（如 `com.codenow.myrelay`）。
- 自动更新：`plugins.updater.endpoints` 已改为本仓库的 GitHub Releases，但 `pubkey` 仍是 CC Switch 的。发布前用 `pnpm tauri signer generate` 生成自己的密钥，替换 `pubkey`，并用私钥签名发布包；否则客户端会拒绝安装更新。
- 代码签名：macOS 公证、Windows 签名证书。
- 数据目录：上游代码的数据仍在 `~/.cc-switch`，和用户自己装的 CC Switch 共用，需要改成独立目录。
