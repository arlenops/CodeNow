# 跟进上游 CC Switch

本仓库保留了 CC Switch 的完整提交历史，可以直接合并上游更新：

```bash
git remote add upstream https://github.com/farion1231/cc-switch.git   # 只需一次
git fetch upstream
git merge upstream/main
```

基线：CC Switch v4.0.47（`fa00460c`）。

## 对上游文件的改动

CodeNow 的代码集中在新目录里（`crates/`、`console/`、`bridge/`、`src/codenow/`、`src-tauri/src/codenow/`、`docs/codenow/`），对上游文件只做了下面几处挂钩。合并冲突时保留这些改动即可。

| 文件 | 改动 |
| --- | --- |
| `src-tauri/Cargo.toml` | 依赖 `codenow-core` |
| `src-tauri/src/lib.rs` | `mod codenow;`；`handle_deeplink_url` 开头处理 `codenow://auth`；`app.manage(CodeNowState)` 并设置主窗口标题；注册 `codenow_*` 命令（含 `codenow_check_update`，安装复用上游的 `install_update_and_restart`） |
| `src-tauri/tauri.conf.json` | `productName`、`identifier`、深链接协议改为 `codenow`（不再占用 `ccswitch://`，避免抢走用户自己装的 CC Switch 的链接）、更新地址指向本仓库 |
| `src/main.tsx` | 根据 `VITE_CODENOW_MODE` 渲染 `CodeNowApp` 或原版 `App` |
| `src-tauri/build.rs` | `codenow_build_env()`：派生 `CODENOW_APP_NAME`、`CODENOW_APP_DIR_NAME`、`CODENOW_DEEPLINK_SCHEME` 和 `codenow_multi` cfg |
| `src-tauri/src/config.rs` | `APP_DIR_NAME` 常量 |
| 上游多处 `.join(".cc-switch")` | 改为 `.join(crate::config::APP_DIR_NAME)`（`config.rs`、`settings.rs`、`panic_hook.rs`、`services/backup_storage.rs`、`agy_config.rs` 等，合并后用 `grep -rn '".cc-switch"' src-tauri/src` 检查有没有新增） |
| `src-tauri/src/services/agy_account/keychain.rs` | `SystemKeychain::codenow()` |
| `src-tauri/src/tray.rs` | `brand()` 把「CC Switch」换成软件名；`build_menu_model_with(.., single_site)` 精简单站点菜单（测试里两者都不生效，上游测试照常通过） |
| `src-tauri/src/tray_panel.rs`、`auto_launch.rs`、`tauri.windows.conf.json` | 窗口标题 / 开机自启名称用软件名 |
| `src-tauri/tauri.conf.json` | 另外：去掉 CC Switch 的更新公钥、`createUpdaterArtifacts: false` |
| `package.json` | 依赖 `qrcode.react` |
| `knip.json` | 忽略 `console/**` 和不再被工作流引用的两个上游脚本 |
| `tests/config/localeParity.test.ts` | `src/codenow/` 下的键对照 `src/codenow/locales.ts` 检查；新增中英文键一致的测试 |
| `README_*.md`、`tests/config/readmeParity.test.ts` | 已删除（上游各语言 README 介绍的是 CC Switch）；`ci.yml` 去掉 README Parity 任务 |
| `.github/` | 删除 `sync-r2`、`stale`、`labeler`、`schema-version` 工作流和 `FUNDING.yml`、`CODEOWNERS`；`release.yml` 第一个 job 加了 `if`（只在上游仓库或手动时运行） |
| `README.md` | 换成 CodeNow 的说明 |

新增挂钩时请更新这张表。
