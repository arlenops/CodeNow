//! New API (QuantumNous/new-api) adapter.
//!
//! Endpoints were checked against new-api `router/api-router.go` (Dec 2026):
//!
//! | step            | endpoint                                   |
//! |-----------------|--------------------------------------------|
//! | login           | `POST /api/user/login`                     |
//! | personal token  | `POST /api/user/access_tokens` (scoped PAT) |
//! | legacy token    | `GET  /api/user/token` (older versions, cookie session) |
//! | profile         | `GET  /api/user/self`, `GET /api/status` (quota_per_unit) |
//! | groups          | `GET  /api/user/self/groups`               |
//! | keys            | `GET  /api/token/search`, `POST /api/token/`, `POST /api/token/{id}/key` |
//! | top-up          | `POST /api/user/pay` (EasyPay), `POST /api/user/stripe/pay`, `POST /api/user/topup` (redeem) |
//!
//! Dashboard calls authenticate with `Authorization: Bearer <token>`; `New-Api-User`
//! is still sent because older versions require it.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use async_trait::async_trait;
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    trim_base, ApiKeyInfo, LoginInput, PayAction, Profile, RelayAdapter, RelayGroup, Session,
    SessionKind, TopupOrder,
};
use crate::site::PanelKind;
use crate::{CoreError, Result};

/// Scopes requested for the personal access token CodeNow mints after login.
pub const PAT_SCOPES: &[&str] = &[
    "profile:view",
    "api_key:view",
    "api_key:edit",
    "api_key:reveal",
    "wallet:view",
    "wallet:edit",
];
pub const PAT_NAME: &str = "CodeNow";

pub struct NewApiAdapter {
    base: String,
    http: reqwest::Client,
    quota_per_unit: OnceLock<f64>,
}

#[derive(Deserialize)]
struct Envelope<T> {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    message: String,
    data: Option<T>,
}

#[derive(Deserialize, Default)]
struct LoginData {
    access_token: Option<String>,
    access_expires_at: Option<i64>,
    user: Option<UserData>,
    // Older versions put the user fields directly in `data`.
    id: Option<i64>,
    username: Option<String>,
    #[serde(default)]
    require_2fa: bool,
}

#[derive(Deserialize)]
struct UserData {
    id: i64,
    #[serde(default)]
    username: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    quota: f64,
    #[serde(default)]
    used_quota: f64,
}

#[derive(Deserialize)]
struct GroupInfo {
    #[serde(default)]
    ratio: Value,
    #[serde(default)]
    desc: String,
}

#[derive(Deserialize)]
struct TokenItem {
    id: i64,
    name: String,
    #[serde(default)]
    group: String,
    #[serde(default)]
    status: i64,
}

impl NewApiAdapter {
    pub fn new(site_url: &str, http: reqwest::Client) -> Self {
        Self {
            base: trim_base(site_url),
            http,
            quota_per_unit: OnceLock::new(),
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http.request(method, format!("{}{}", self.base, path))
    }

    fn authed(&self, method: Method, path: &str, s: &Session) -> RequestBuilder {
        self.req(method, path)
            .bearer_auth(&s.access_token)
            .header("New-Api-User", s.user_id.to_string())
    }

    async fn send<T: DeserializeOwned>(&self, req: RequestBuilder) -> Result<T> {
        let env: Envelope<T> = read_json(req).await?;
        if !env.success {
            return Err(relay_error(env.message));
        }
        env.data
            .ok_or_else(|| CoreError::Invalid("response has no data".into()))
    }

    async fn send_unit(&self, req: RequestBuilder) -> Result<()> {
        let env: Envelope<Value> = read_json(req).await?;
        if env.success {
            Ok(())
        } else {
            Err(relay_error(env.message))
        }
    }

    async fn quota_per_unit(&self) -> Result<f64> {
        if let Some(v) = self.quota_per_unit.get() {
            return Ok(*v);
        }
        let status: Value = self.send(self.req(Method::GET, "/api/status")).await?;
        let qpu = status
            .get("quota_per_unit")
            .and_then(Value::as_f64)
            .filter(|v| *v > 0.0)
            .unwrap_or(500_000.0);
        let _ = self.quota_per_unit.set(qpu);
        Ok(qpu)
    }

    /// Modern versions: trade the short login token for a long-lived scoped PAT.
    async fn mint_personal_token(&self, login: &Session) -> Result<String> {
        let body = json!({ "name": PAT_NAME, "scopes": PAT_SCOPES, "expires_at": 0 });
        let data: Value = self
            .send(
                self.authed(Method::POST, "/api/user/access_tokens", login)
                    .json(&body),
            )
            .await?;
        data.get("token")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| CoreError::Invalid("access token missing in response".into()))
    }

    /// Older versions: a cookie session, then `GET /api/user/token` returns a legacy access token.
    async fn legacy_token(&self, cookie: &str, user_id: i64) -> Result<String> {
        self.send(
            self.req(Method::GET, "/api/user/token")
                .header(reqwest::header::COOKIE, cookie)
                .header("New-Api-User", user_id.to_string()),
        )
        .await
    }

    async fn find_key(
        &self,
        s: &Session,
        group: &str,
        key_name: &str,
    ) -> Result<Option<TokenItem>> {
        let data: Value = self
            .send(self.authed(Method::GET, "/api/token/search", s).query(&[
                ("keyword", key_name),
                ("p", "1"),
                ("size", "100"),
            ]))
            .await?;
        let items = match data {
            Value::Array(items) => items,
            Value::Object(mut map) => match map.remove("items") {
                Some(Value::Array(items)) => items,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        Ok(items
            .into_iter()
            .filter_map(|v| serde_json::from_value::<TokenItem>(v).ok())
            .find(|t| t.name == key_name && t.group == group && t.status == 1))
    }
}

#[async_trait]
impl RelayAdapter for NewApiAdapter {
    fn panel(&self) -> PanelKind {
        PanelKind::NewApi
    }

    async fn login(&self, input: LoginInput) -> Result<Session> {
        match input {
            LoginInput::Password { username, password } => {
                // TODO(verify): sites with PasswordLoginEncryptionEnabled expect
                // password_encrypted + encryption_key_id (GET /api/user/login/encryption-key).
                let resp = self
                    .req(Method::POST, "/api/user/login")
                    .json(&json!({ "username": username, "password": password }))
                    .send()
                    .await?;
                let cookie = session_cookie(resp.headers());
                let env: Envelope<LoginData> = parse_json(resp).await?;
                if !env.success {
                    return Err(relay_error(env.message));
                }
                let data = env.data.unwrap_or_default();
                if data.require_2fa {
                    return Err(CoreError::TwoFactorRequired { challenge: None });
                }
                let (user_id, name) = match (&data.user, data.id) {
                    (Some(u), _) => (u.id, u.username.clone()),
                    (None, Some(id)) => (id, data.username.clone().unwrap_or_default()),
                    (None, None) => {
                        return Err(CoreError::Invalid("login returned no user".into()))
                    }
                };

                if let Some(access_token) = data.access_token {
                    let login = Session {
                        panel: PanelKind::NewApi,
                        kind: SessionKind::LoginSession,
                        user_id,
                        username: name,
                        access_token,
                        refresh_token: None,
                        expires_at: data.access_expires_at.map(normalize_unix),
                    };
                    return match self.mint_personal_token(&login).await {
                        Ok(token) => Ok(Session {
                            kind: SessionKind::PersonalToken,
                            access_token: token,
                            expires_at: None,
                            ..login
                        }),
                        Err(e) => {
                            // Some sites require extra verification to mint a PAT; fall back to
                            // the short login token. The user logs in again when it expires.
                            log::warn!("new-api: could not mint personal token: {e}");
                            Ok(login)
                        }
                    };
                }

                let cookie = cookie.ok_or_else(|| {
                    CoreError::Invalid("login returned neither a token nor a session cookie".into())
                })?;
                let token = self.legacy_token(&cookie, user_id).await?;
                Ok(Session {
                    panel: PanelKind::NewApi,
                    kind: SessionKind::PersonalToken,
                    user_id,
                    username: name,
                    access_token: token,
                    refresh_token: None,
                    expires_at: None,
                })
            }
            // New API keeps the pending 2FA login in a cookie bound to the browser flow.
            LoginInput::TwoFactor { .. } => Err(CoreError::Unsupported(
                "two-factor login inside the client; use browser login",
            )),
            LoginInput::BrowserCallback {
                user_id,
                token,
                username,
                ..
            } => Ok(Session {
                panel: PanelKind::NewApi,
                kind: SessionKind::PersonalToken,
                user_id,
                username: username.unwrap_or_default(),
                access_token: token,
                refresh_token: None,
                expires_at: None,
            }),
        }
    }

    async fn refresh(&self, session: &Session) -> Result<Session> {
        match session.kind {
            SessionKind::PersonalToken => Ok(session.clone()),
            // TODO: /api/user/auth/refresh uses an origin-guarded cookie; log in again for now.
            SessionKind::LoginSession => Err(CoreError::Unauthorized),
        }
    }

    async fn profile(&self, s: &Session) -> Result<Profile> {
        let user: UserData = self
            .send(self.authed(Method::GET, "/api/user/self", s))
            .await?;
        let qpu = self.quota_per_unit().await?;
        Ok(Profile {
            user_id: user.id,
            username: user.username,
            display_name: user.display_name.filter(|n| !n.is_empty()),
            balance: user.quota / qpu,
            used: Some(user.used_quota / qpu),
        })
    }

    async fn list_groups(&self, s: &Session) -> Result<Vec<RelayGroup>> {
        let groups: BTreeMap<String, GroupInfo> = self
            .send(self.authed(Method::GET, "/api/user/self/groups", s))
            .await?;
        Ok(groups
            .into_iter()
            .map(|(name, info)| RelayGroup {
                id: name.clone(),
                name,
                description: Some(info.desc).filter(|d| !d.is_empty()),
                ratio: info.ratio.as_f64(),
            })
            .collect())
    }

    async fn ensure_group_key(
        &self,
        s: &Session,
        group: &str,
        key_name: &str,
    ) -> Result<ApiKeyInfo> {
        let item = match self.find_key(s, group, key_name).await? {
            Some(item) => item,
            None => {
                let body = json!({
                    "name": key_name,
                    "group": group,
                    "remain_quota": 0,
                    "unlimited_quota": true,
                    "expired_time": -1,
                });
                self.send_unit(self.authed(Method::POST, "/api/token/", s).json(&body))
                    .await?;
                // Create does not return the id; look the key up again.
                self.find_key(s, group, key_name)
                    .await?
                    .ok_or_else(|| CoreError::Relay("key was created but not found".into()))?
            }
        };
        // Lists only return masked keys; reveal the full key explicitly.
        let data: Value = self
            .send(self.authed(Method::POST, &format!("/api/token/{}/key", item.id), s))
            .await?;
        let key = data
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::Invalid("key missing in response".into()))?;
        let key = if key.starts_with("sk-") {
            key.to_string()
        } else {
            format!("sk-{key}")
        };
        Ok(ApiKeyInfo {
            id: item.id,
            name: item.name,
            key,
            group: item.group,
        })
    }

    async fn create_topup(&self, s: &Session, amount: u32, method: &str) -> Result<TopupOrder> {
        if method == "stripe" {
            let data: Value = self
                .send(
                    self.authed(Method::POST, "/api/user/stripe/pay", s)
                        .json(&json!({ "amount": amount, "payment_method": "stripe" })),
                )
                .await?;
            let url = data
                .get("pay_link")
                .and_then(Value::as_str)
                .ok_or_else(|| CoreError::Invalid("pay_link missing".into()))?;
            return Ok(TopupOrder {
                order_id: None,
                action: PayAction::OpenUrl { url: url.into() },
            });
        }

        // EasyPay answers `{message: "success", data: {form fields}, url}` (no `success` flag).
        let raw: Value = read_json(
            self.authed(Method::POST, "/api/user/pay", s)
                .json(&json!({ "amount": amount, "payment_method": method })),
        )
        .await?;
        let ok = raw.get("message").and_then(Value::as_str) == Some("success");
        let url = raw.get("url").and_then(Value::as_str);
        match (ok, url, raw.get("data")) {
            (true, Some(url), Some(Value::Object(fields))) => Ok(TopupOrder {
                order_id: fields.get("out_trade_no").map(value_to_string),
                action: PayAction::PostForm {
                    url: url.into(),
                    fields: fields
                        .iter()
                        .map(|(k, v)| (k.clone(), value_to_string(v)))
                        .collect(),
                },
            }),
            _ => Err(relay_error(
                raw.get("data")
                    .and_then(Value::as_str)
                    .or_else(|| raw.get("message").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_string(),
            )),
        }
    }

    async fn redeem(&self, s: &Session, code: &str) -> Result<()> {
        self.send_unit(
            self.authed(Method::POST, "/api/user/topup", s)
                .json(&json!({ "key": code })),
        )
        .await
    }
}

async fn read_json<T: DeserializeOwned>(req: RequestBuilder) -> Result<T> {
    parse_json(req.send().await?).await
}

async fn parse_json<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T> {
    let status = resp.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(CoreError::Unauthorized);
    }
    let bytes = resp.bytes().await?;
    match serde_json::from_slice(&bytes) {
        Ok(v) => Ok(v),
        Err(_) if !status.is_success() => Err(CoreError::Relay(format!("HTTP {status}"))),
        Err(e) => Err(e.into()),
    }
}

fn relay_error(message: String) -> CoreError {
    if message.is_empty() {
        CoreError::Relay("request failed".into())
    } else {
        CoreError::Relay(message)
    }
}

fn session_cookie(headers: &reqwest::header::HeaderMap) -> Option<String> {
    headers
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .find(|pair| pair.starts_with("session="))
        .map(str::to_string)
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Accept seconds or milliseconds.
fn normalize_unix(t: i64) -> i64 {
    if t > 10_000_000_000 {
        t / 1000
    } else {
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{body_partial_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn session() -> Session {
        Session {
            panel: PanelKind::NewApi,
            kind: SessionKind::PersonalToken,
            user_id: 7,
            username: "alice".into(),
            access_token: "pat-123".into(),
            refresh_token: None,
            expires_at: None,
        }
    }

    #[tokio::test]
    async fn login_mints_personal_token() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/user/login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true,
                "data": { "access_token": "short", "access_expires_at": 1_900_000_000,
                          "user": { "id": 7, "username": "alice" } }
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/user/access_tokens"))
            .and(header("authorization", "Bearer short"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "token": "pat-123" }
            })))
            .mount(&server)
            .await;

        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let s = adapter
            .login(LoginInput::Password {
                username: "alice".into(),
                password: "pw".into(),
            })
            .await
            .unwrap();
        assert_eq!(s.kind, SessionKind::PersonalToken);
        assert_eq!(s.access_token, "pat-123");
        assert_eq!(s.user_id, 7);
    }

    #[tokio::test]
    async fn ensure_key_creates_then_reveals() {
        let server = MockServer::start().await;
        // First search: nothing. After create: the key exists.
        Mock::given(method("GET"))
            .and(path("/api/token/search"))
            .and(query_param("keyword", "codenow-codex"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "items": [] }
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/token/"))
            .and(body_partial_json(
                json!({ "name": "codenow-codex", "group": "codex" }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "success": true })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/token/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true,
                "data": { "items": [ { "id": 42, "name": "codenow-codex", "group": "codex", "status": 1 } ] }
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/token/42/key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "key": "abc123" }
            })))
            .mount(&server)
            .await;

        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let key = adapter
            .ensure_group_key(&session(), "codex", "codenow-codex")
            .await
            .unwrap();
        assert_eq!(key.id, 42);
        assert_eq!(key.key, "sk-abc123");
    }

    #[tokio::test]
    async fn epay_topup_becomes_post_form() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/user/pay"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "success",
                "url": "https://pay.example.com/submit.php",
                "data": { "out_trade_no": "T1", "money": "10.00", "sign": "x" }
            })))
            .mount(&server)
            .await;
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let order = adapter
            .create_topup(&session(), 10, "alipay")
            .await
            .unwrap();
        assert_eq!(order.order_id.as_deref(), Some("T1"));
        match order.action {
            PayAction::PostForm { url, fields } => {
                assert_eq!(url, "https://pay.example.com/submit.php");
                assert_eq!(fields["money"], "10.00");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test]
    async fn profile_converts_quota_to_balance() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/user/self"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "id": 7, "username": "alice", "quota": 2_500_000, "used_quota": 500_000 }
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/status"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "quota_per_unit": 500000 }
            })))
            .mount(&server)
            .await;
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let p = adapter.profile(&session()).await.unwrap();
        assert_eq!(p.balance, 5.0);
        assert_eq!(p.used, Some(1.0));
    }

    #[tokio::test]
    async fn unauthorized_is_mapped() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/user/self/groups"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        assert!(matches!(
            adapter.list_groups(&session()).await,
            Err(CoreError::Unauthorized)
        ));
    }
}
