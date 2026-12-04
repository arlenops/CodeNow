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
| `CODENOW_ADMIN_PASSWORD` | 管理员密码，至少 12 位 | 必填 |
| `CODENOW_PUBLIC_URL` | 后台对外的 https 地址，会写进客户端 | `http://localhost:8080` |
| `CODENOW_ADDR` | 监听地址 | `:8080` |
| `CODENOW_DATA_DIR` | 数据目录（`sites.json`、`signing.key`） | `./data` |

首次启动会生成签名私钥 `data/signing.key`。**一定要备份**：客户端打包时写入了对应公钥，私钥丢了就得重新打包所有客户端。

正式部署请放在 HTTPS 反向代理后面。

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
| POST | `/api/admin/login` | `{password}`，成功后写入会话 cookie |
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
