# 浏览器登录桥接页

站点开了人机验证、两步验证或第三方登录时，客户端无法直接用账号密码登录，需要借助浏览器：

1. 客户端打开 `bridge_url?state=<随机值>&callback=codenow://auth`；
2. 用户在浏览器里确认（没登录就先去站点登录）；
3. 桥接页拿到登录凭证，跳转 `codenow://auth?state=…&uid=…&token=…`；
4. 客户端校验 `state`，验证令牌后保存会话。

桥接页必须和中转站**同一个域名**，才能读取浏览器里的登录状态。

| 面板 | 文件 | 拿凭证的方式 |
| --- | --- | --- |
| New API | `newapi.html` | 用刷新 cookie 换登录令牌，再创建一个受限权限的个人访问令牌；旧版本退回 `GET /api/user/token` |
| Sub2API | `sub2api.html` | 读取浏览器里保存的登录令牌和刷新令牌 |

## 部署（nginx 示例）

```nginx
location = /codenow-bridge.html {
    alias /opt/codenow/bridge/newapi.html;   # Sub2API 换成 sub2api.html
    add_header Cache-Control "no-store";
}
```

然后在运营后台把站点的 `login.bridge_url` 设为 `https://你的域名/codenow-bridge.html`，`login.mode` 设为 `browser` 或 `both`。
