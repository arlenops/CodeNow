# 浏览器登录桥接页

站点开了人机验证、两步验证或第三方登录时，客户端无法直接用账号密码登录，需要借助浏览器：

1. 客户端打开 `bridge_url?state=<随机值>&callback=codenow://auth`；
2. 用户在浏览器里确认（没登录就先去站点登录）；
3. 桥接页拿到登录凭证，跳转 `codenow://auth?state=…&uid=…&token=…`；
4. 客户端校验 `state`，验证令牌后保存会话。

桥接页必须和中转站**同一个域名**，才能读取浏览器里的登录状态。

| 面板 | 文件 | 拿凭证的方式 |
| --- | --- | --- |
| New API | `newapi.html` | 用刷新 cookie 换登录令牌；用户在页面上输入两步验证码（未开两步验证则输入密码）完成安全验证后，创建一个受限权限的个人访问令牌；旧版本退回 `GET /api/user/token` |
| Sub2API | `sub2api.html` | 把浏览器里的登录会话（登录令牌、刷新令牌、过期时间）交给客户端，**然后本浏览器退出登录**。Sub2API 的刷新令牌每次刷新都会轮换，两边共用会互相挤掉，且它没有给已登录用户另发会话的接口 |

## 部署（nginx 示例）

```nginx
location = /codenow-bridge.html {
    alias /opt/codenow/bridge/newapi.html;   # Sub2API 换成 sub2api.html
    add_header Cache-Control "no-store";
}
```

然后在运营后台把站点的 `login.bridge_url` 设为 `https://你的域名/codenow-bridge.html`，`login.mode` 设为 `browser` 或 `both`。

## 注意

- New API 每个用户最多 20 个访问令牌。客户端账号密码登录时会先删掉旧的 `CodeNow` 令牌再创建；浏览器登录没有密码，不会清理，令牌多了可以在站点「个人设置 → 访问令牌」里手动删除。
- 只设置了通行密钥或只用第三方登录的 New API 账号无法完成安全验证，需要先设置密码或两步验证。
