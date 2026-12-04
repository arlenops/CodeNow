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

## 2. 打包（推荐用脚本）

```bash
pnpm install
node scripts/codenow-build.mjs --site myrelay --console https://console.example.com \
  --pubkey 6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=
```

脚本会：

1. 用 `--pubkey`（不传则从运营后台的 `/api/public/pubkey` 取，并提示你固定下来）校验站点已发布配置的签名。
2. 生成 Tauri 配置覆盖文件 `src-tauri/target/codenow/<站点>.tauri.json`：
   - `productName`：`--name`，否则用站点配置的 `brand.app_name` / `name`；
   - `identifier`：`com.codenow.<站点>`；
   - 深链接协议：`codenow-<站点>`（浏览器登录回调 `codenow-<站点>://auth`，桥接页已兼容）；
   - 自动更新：见下文。
3. 设置 `CODENOW_SITE_ID`、`CODENOW_CONSOLE_URL`、`CODENOW_CONFIG_PUBKEY`、`CODENOW_APP_NAME`，执行 `pnpm tauri build --config <覆盖文件>`。`--` 之后的参数原样传给 `tauri build`（如 `-- --target universal-apple-darwin`）。

`--dry-run` 只做校验并打印参数，不编译。

编译时 `src-tauri/build.rs` 根据 `CODENOW_SITE_ID` 派生：

| | 未设置站点（开发） | 站点包 |
| --- | --- | --- |
| 数据目录 | `~/.codenow` | `~/.codenow-<站点>` |
| 深链接协议 | `codenow` | `codenow-<站点>`（可用 `CODENOW_DEEPLINK_SCHEME` 覆盖） |
| 钥匙串账户 | `dev` | `<站点>` |

三个 `CODENOW_*` 站点变量由 `src-tauri/src/codenow/mod.rs` 的 `option_env!` 读取。缺任何一个时，正式版会提示「未配置站点」，开发版会改读 `~/.codenow/site.dev.json`。

也可以不用脚本，手动 `export` 这些变量后 `pnpm build`，但应用标识和深链接协议需要自己改。

## 3. 自动更新

仓库里的 `tauri.conf.json` 不带任何更新公钥，默认不检查更新。要给站点包开自动更新：

```bash
pnpm tauri signer generate -w ~/.tauri/myrelay.key     # 只需一次，私钥妥善保管，不要提交
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/myrelay.key)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=...
node scripts/codenow-build.mjs --site myrelay --console https://console.example.com --pubkey ... \
  --updater-pubkey "$(cat ~/.tauri/myrelay.key.pub)" \
  --updater-endpoint https://downloads.example.com/myrelay/latest.json
```

没有设置私钥时脚本会拒绝生成更新包。`latest.json` 的格式见 Tauri updater 文档，可参考 `scripts/generate-download-manifest.mjs`。

## 4. 发布前还需要

- 图标：替换 `src-tauri/icons/`。
- 代码签名：macOS 签名与公证、Windows 签名证书（按 Tauri 文档设置 `APPLE_*` / Windows 证书环境变量）。
- 上游的 `.github/workflows/release.yml` 是 CC Switch 的发布流程，本仓库只允许手动干跑，不要用它发布站点包。
