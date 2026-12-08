# CodeNow 运营后台

运营者在这里配置站点，客户端从这里拉取**签名过**的站点配置。只用 Go 标准库，编译出来是一个二进制。

## 运行

```bash
CODENOW_ADMIN_PASSWORD='至少12位的密码' \
CODENOW_PUBLIC_URL='https://console.example.com' \
go run .
```

| 环境变量 | 说明 | 默认 |
| --- | --- | --- |
| `CODENOW_ADMIN_PASSWORD` | **首次启动**时创建的所有者账号的密码，至少 12 位。之后在后台里管理账号，这个变量会被忽略 | 首次必填 |
| `CODENOW_ADMIN_USER` | 首次启动时创建的所有者用户名 | `admin` |
| `CODENOW_PUBLIC_URL` | 后台对外的 https 地址，会写进客户端 | `http://localhost:8080` |
| `CODENOW_ADDR` | 监听地址 | `:8080` |
| `CODENOW_DATA_DIR` | 数据目录（`sites.json`、`admins.json`、`signing.key`） | `./data` |
| `CODENOW_TRUST_PROXY` | 设为 `1` 表示部署在反向代理后面，登录限流按 `X-Forwarded-For` 的最后一项识别来源 IP。直接对外暴露时不要设置 | 不设置 |

首次启动会生成签名私钥 `data/signing.key`。**一定要备份**：客户端打包时写入了对应公钥，私钥丢了就得重新打包所有客户端。

正式部署请放在 HTTPS 反向代理后面。

## 管理员

- 后台支持多个管理员：**所有者**（owner）可以增删管理员、改角色；**编辑**（editor）只能管理站点。至少保留一个所有者。
- 账号存在 `data/admins.json`，密码用 PBKDF2-SHA256（60 万轮）加盐哈希。
- 每个人可以在右上角「修改密码」。删除某个管理员后，对方已登录的会话立即失效。后台重启后所有人需要重新登录。
- 登录限流：同一用户名或同一来源 IP 在 15 分钟内输错 10 次，会暂时拒绝登录（返回 429），到时间自动解除。
- 忘记所有者密码：停掉后台，删除 `data/admins.json`，用新的 `CODENOW_ADMIN_PASSWORD` 重新启动即可（站点和签名密钥不受影响）。

## 编辑站点

站点用表单编辑（基本信息、品牌、登录、分组、充值、公告、Codex）。New API 站点可以点「从站点导入」拉取公开分组列表，再填默认模型并勾选支持 Codex 的分组。「JSON（高级）」页签可以直接改原始配置，两边会互相同步。

## Docker

```bash
docker build -t codenow-console .
docker run -d -p 8080:8080 -v codenow-data:/data \
  -e CODENOW_ADMIN_PASSWORD='...' -e CODENOW_PUBLIC_URL='https://console.example.com' \
  codenow-console
```

## 接口

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/public/sites/{id}/config` | 签名的站点配置（客户端调用） |
| GET | `/api/public/pubkey` | 签名公钥 |
| POST | `/api/admin/login` | `{username, password}`，成功后写入会话 cookie（不传 `username` 时按 `admin`） |
| GET | `/api/admin/me` | 当前登录的管理员和签名密钥 ID |
| POST | `/api/admin/password` | 修改自己的密码 `{current, new}` |
| GET | `/api/admin/admins` | 管理员列表（仅所有者） |
| PUT / DELETE | `/api/admin/admins/{name}` | 新建或修改 `{password?, role?}` / 删除（仅所有者） |
| GET | `/api/admin/sites` | 站点列表 |
| GET / PUT / DELETE | `/api/admin/sites/{id}` | 查看 / 保存（版本号自动 +1）/ 删除 |
| POST | `/api/admin/sites/{id}/probe` | 检测站点连通性；New API 会返回公开的分组列表 |
| GET | `/api/admin/sites/{id}/build-env` | 打包这个站点客户端所需的环境变量 |

## 测试

```bash
go test ./...
# 修改了站点配置结构后，重新生成跨语言测试用的签名样例：
go test ./internal/server -run TestSignedFixture -update
```
