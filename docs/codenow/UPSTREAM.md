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
| `src-tauri/src/lib.rs` | `mod codenow;`；`handle_deeplink_url` 开头处理 `codenow://auth`；`app.manage(CodeNowState)`；注册 `codenow_*` 命令 |
| `src-tauri/tauri.conf.json` | `productName`、`identifier`、深链接协议改为 `codenow`（不再占用 `ccswitch://`，避免抢走用户自己装的 CC Switch 的链接）、更新地址指向本仓库 |
| `src/main.tsx` | 根据 `VITE_CODENOW_MODE` 渲染 `CodeNowApp` 或原版 `App` |
| `README.md` | 换成 CodeNow 的说明（上游的多语言 README 保持原样） |

新增挂钩时请更新这张表。
