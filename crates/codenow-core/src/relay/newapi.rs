//! New API (QuantumNous/new-api) adapter.
//!
//! Endpoints were checked against new-api `router/api-router.go` (Dec 2026):
//!
//! | step            | endpoint                                   |
//! |-----------------|--------------------------------------------|
//! | login           | `GET /api/user/login/encryption-key`, `POST /api/user/login` |
//! | 2FA             | `POST /api/user/login/verify` (`flow_token` + TOTP / backup code) |
//! | refresh         | `POST /api/user/auth/refresh` (`new_api_refresh` cookie + `Origin`) |
//! | personal token  | `POST /api/verify` (password proof) → `POST /api/user/access_tokens` |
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

use super::password_crypto::{encrypt_password, EncryptionKey};
use super::{
    normalize_unix, trim_base, ApiKeyInfo, LoginInput, PayAction, Profile, RelayAdapter,
    RelayGroup, Session, SessionKind, TopupOrder,
};
use crate::site::PanelKind;
use crate::{CoreError, Result};

/// Scopes requested for the personal access token CodeNow mints after login.
/// Action names follow new-api `service/access_token_scope.go` (`read` / `write` / `reveal`).
pub const PAT_SCOPES: &[&str] = &[
    "api_key:read",
    "api_key:reveal",
    "api_key:write",
    "profile:read",
    "wallet:read",
    "wallet:write",
];
const REFRESH_COOKIE: &str = "new_api_refresh";
const SCOPE_PAT_GENERATE: &str = "access_token.generate";
const SCOPE_PAT_REVOKE: &str = "access_token.revoke";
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
    // Login verification challenge (2FA / passkey), new-api `service.LoginChallenge`.
    #[serde(default)]
    require_verification: bool,
    flow_token: Option<String>,
    #[serde(default)]
    methods: Vec<VerificationMethod>,
}

#[derive(Deserialize)]
struct VerificationMethod {
    method: String,
    #[serde(default)]
    available: bool,
}

/// Login result before it becomes a [`Session`].
struct LoginOutcome {
    data: LoginData,
    refresh_cookie: Option<String>,
    legacy_cookie: Option<String>,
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

    /// The site's password-encryption key, or `None` when the feature is off or the
    /// version predates it.
    async fn encryption_key(&self) -> Option<EncryptionKey> {
        let resp = self
            .req(Method::GET, "/api/user/login/encryption-key")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let env: Envelope<Value> = resp.json().await.ok()?;
        let data = env.data?;
        if !env.success || data.get("enabled").and_then(Value::as_bool) != Some(true) {
            return None;
        }
        Some(EncryptionKey {
            kid: data.get("kid")?.as_str()?.to_string(),
            public_key_pem: data.get("public_key")?.as_str()?.to_string(),
        })
    }

    /// Adds `password`, or `password_encrypted` + `encryption_key_id`, to `body`.
    fn put_password(body: &mut Value, key: Option<&EncryptionKey>, password: &str) -> Result<()> {
        match key {
            Some(key) => {
                body["password_encrypted"] = json!(encrypt_password(key, password)?);
                body["encryption_key_id"] = json!(key.kid);
            }
            None => body["password"] = json!(password),
        }
        Ok(())
    }

    async fn post_login(&self, path: &str, body: &Value) -> Result<LoginOutcome> {
        let resp = self.req(Method::POST, path).json(body).send().await?;
        let refresh_cookie = cookie_value(resp.headers(), REFRESH_COOKIE);
        let legacy_cookie = cookie_value(resp.headers(), "session").map(|v| format!("session={v}"));
        let env: Envelope<LoginData> = parse_json(resp).await?;
        if !env.success {
            return Err(relay_error(env.message));
        }
        Ok(LoginOutcome {
            data: env.data.unwrap_or_default(),
            refresh_cookie,
            legacy_cookie,
        })
    }

    /// Turn a login response into a session. `password` is only known on the
    /// password path and is used to prove identity for minting a long-lived token.
    async fn finish_login(
        &self,
        outcome: LoginOutcome,
        password: Option<(&str, Option<&EncryptionKey>)>,
    ) -> Result<Session> {
        let data = outcome.data;
        if data.require_verification {
            let flow = data
                .flow_token
                .ok_or_else(|| CoreError::Invalid("verification without flow_token".into()))?;
            let totp = data
                .methods
                .iter()
                .any(|m| m.method == "2fa" && m.available);
            return if totp {
                Err(CoreError::TwoFactorRequired {
                    challenge: Some(flow),
                })
            } else {
                // Passkey-only accounts need a browser.
                Err(CoreError::Unsupported(
                    "this account verifies with a passkey; use browser login",
                ))
            };
        }
        if data.require_2fa {
            // Versions before login flows kept the pending 2FA state in a browser cookie.
            return Err(CoreError::Unsupported(
                "this site's two-factor login needs the browser; use browser login",
            ));
        }
        let (user_id, name) = match (&data.user, data.id) {
            (Some(u), _) => (u.id, u.username.clone()),
            (None, Some(id)) => (id, data.username.clone().unwrap_or_default()),
            (None, None) => return Err(CoreError::Invalid("login returned no user".into())),
        };

        let Some(access_token) = data.access_token else {
            let cookie = outcome.legacy_cookie.ok_or_else(|| {
                CoreError::Invalid("login returned neither a token nor a session cookie".into())
            })?;
            let token = self.legacy_token(&cookie, user_id).await?;
            return Ok(Session {
                panel: PanelKind::NewApi,
                kind: SessionKind::PersonalToken,
                user_id,
                username: name,
                access_token: token,
                refresh_token: None,
                expires_at: None,
            });
        };

        let login = Session {
            panel: PanelKind::NewApi,
            kind: SessionKind::LoginSession,
            user_id,
            username: name,
            access_token,
            refresh_token: outcome.refresh_cookie,
            expires_at: data.access_expires_at.map(normalize_unix),
        };
        let Some((password, key)) = password else {
            // 2FA accounts: minting a token would need a second one-time code, so keep the
            // login session and renew it with the refresh cookie.
            return Ok(login);
        };
        match self.mint_personal_token(&login, password, key).await {
            Ok(token) => Ok(Session {
                kind: SessionKind::PersonalToken,
                access_token: token,
                refresh_token: None,
                expires_at: None,
                ..login
            }),
            Err(e) => {
                log::warn!("new-api: could not mint personal token, keeping login session: {e}");
                Ok(login)
            }
        }
    }

    /// `POST /api/verify` with the password; returns a one-use proof for `scope`.
    async fn password_proof(
        &self,
        login: &Session,
        scope: &str,
        context: Value,
        password: &str,
        key: Option<&EncryptionKey>,
    ) -> Result<String> {
        let mut body = json!({ "method": "password", "scope": scope, "context": context });
        Self::put_password(&mut body, key, password)?;
        let data: Value = self
            .send(self.authed(Method::POST, "/api/verify", login).json(&body))
            .await?;
        data.get("proof_token")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| CoreError::Invalid("proof_token missing".into()))
    }

    /// Modern versions: trade the login session for a long-lived scoped PAT.
    /// Earlier CodeNow tokens are revoked first so repeated logins stay under the
    /// per-user limit (20).
    async fn mint_personal_token(
        &self,
        login: &Session,
        password: &str,
        key: Option<&EncryptionKey>,
    ) -> Result<String> {
        if let Err(e) = self.revoke_old_tokens(login, password, key).await {
            log::warn!("new-api: could not revoke earlier CodeNow tokens: {e}");
        }
        let context = json!({ "scopes": PAT_SCOPES, "expires_at": 0 });
        let proof = self
            .password_proof(login, SCOPE_PAT_GENERATE, context, password, key)
            .await?;
        let body = json!({ "name": PAT_NAME, "scopes": PAT_SCOPES, "expires_at": 0 });
        let data: Value = self
            .send(
                self.authed(Method::POST, "/api/user/access_tokens", login)
                    .header("X-Security-Proof", proof)
                    .json(&body),
            )
            .await?;
        data.get("token")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| CoreError::Invalid("access token missing in response".into()))
    }

    async fn revoke_old_tokens(
        &self,
        login: &Session,
        password: &str,
        key: Option<&EncryptionKey>,
    ) -> Result<()> {
        let data: Value = self
            .send(self.authed(Method::GET, "/api/user/access_tokens", login))
            .await?;
        let ids: Vec<i64> = data
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|t| t.get("name").and_then(Value::as_str) == Some(PAT_NAME))
            .filter_map(|t| t.get("id").and_then(Value::as_i64))
            .collect();
        for id in ids {
            let proof = self
                .password_proof(
                    login,
                    SCOPE_PAT_REVOKE,
                    json!({ "token_id": id }),
                    password,
                    key,
                )
                .await?;
            self.send_unit(
                self.authed(
                    Method::DELETE,
                    &format!("/api/user/access_tokens/{id}"),
                    login,
                )
                .header("X-Security-Proof", proof),
            )
            .await?;
        }
        Ok(())
    }

    /// Origin the refresh endpoint's CSRF guard expects (scheme://host[:port]).
    fn origin(&self) -> String {
        url::Url::parse(&self.base)
            .map(|u| u.origin().ascii_serialization())
            .unwrap_or_else(|_| self.base.clone())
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
                let key = self.encryption_key().await;
                let mut body = json!({ "username": username });
                Self::put_password(&mut body, key.as_ref(), &password)?;
                let outcome = self.post_login("/api/user/login", &body).await?;
                self.finish_login(outcome, Some((&password, key.as_ref())))
                    .await
            }
            LoginInput::TwoFactor { challenge, code } => {
                let flow = challenge.ok_or(CoreError::Unsupported(
                    "two-factor login without a challenge; use browser login",
                ))?;
                let body = json!({ "flow_token": flow, "method": "2fa", "code": code.trim() });
                let outcome = self.post_login("/api/user/login/verify", &body).await?;
                self.finish_login(outcome, None).await
            }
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
        if session.kind == SessionKind::PersonalToken {
            return Ok(session.clone());
        }
        let refresh = session
            .refresh_token
            .as_ref()
            .ok_or(CoreError::Unauthorized)?;
        // The endpoint is guarded by an Origin check meant for browsers; send the site's own.
        let resp = self
            .req(Method::POST, "/api/user/auth/refresh")
            .header(
                reqwest::header::COOKIE,
                format!("{REFRESH_COOKIE}={refresh}"),
            )
            .header(reqwest::header::ORIGIN, self.origin())
            .send()
            .await?;
        if resp.status() == StatusCode::FORBIDDEN {
            return Err(CoreError::Unauthorized);
        }
        let next_cookie = cookie_value(resp.headers(), REFRESH_COOKIE);
        let env: Envelope<LoginData> = parse_json(resp).await?;
        if !env.success {
            return Err(CoreError::Unauthorized);
        }
        let data = env.data.unwrap_or_default();
        let access_token = data.access_token.ok_or(CoreError::Unauthorized)?;
        Ok(Session {
            access_token,
            refresh_token: next_cookie.or_else(|| session.refresh_token.clone()),
            expires_at: data.access_expires_at.map(normalize_unix),
            ..session.clone()
        })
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

/// Value of the `name` cookie set by this response, if any (an empty value means "cleared").
fn cookie_value(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty())
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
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

    async fn mount_login(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path("/api/user/login"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header(
                        "set-cookie",
                        "new_api_refresh=sid1.secret; Path=/api/user/auth; HttpOnly",
                    )
                    .set_body_json(json!({
                        "success": true,
                        "data": { "access_token": "short", "access_expires_at": 1_900_000_000,
                                  "user": { "id": 7, "username": "alice" } }
                    })),
            )
            .mount(server)
            .await;
    }

    fn password(p: &str) -> LoginInput {
        LoginInput::Password {
            username: "alice".into(),
            password: p.into(),
        }
    }

    #[tokio::test]
    async fn login_mints_personal_token_with_password_proof() {
        let server = MockServer::start().await;
        mount_login(&server).await;
        // One earlier CodeNow token is revoked first; other tokens are left alone.
        Mock::given(method("GET"))
            .and(path("/api/user/access_tokens"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true,
                "data": { "items": [ { "id": 3, "name": "CodeNow" }, { "id": 4, "name": "mine" } ] }
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/verify"))
            .and(body_partial_json(json!({
                "method": "password", "scope": "access_token.revoke",
                "context": { "token_id": 3 }, "password": "pw"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "proof_token": "proof-revoke" }
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("DELETE"))
            .and(path("/api/user/access_tokens/3"))
            .and(header("x-security-proof", "proof-revoke"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "success": true })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/verify"))
            .and(body_partial_json(json!({
                "method": "password", "scope": "access_token.generate",
                "context": { "scopes": PAT_SCOPES, "expires_at": 0 }, "password": "pw"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "proof_token": "proof-gen" }
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/user/access_tokens"))
            .and(header("authorization", "Bearer short"))
            .and(header("x-security-proof", "proof-gen"))
            .and(body_partial_json(
                json!({ "name": "CodeNow", "scopes": PAT_SCOPES }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true, "data": { "token": "pat-123" }
            })))
            .mount(&server)
            .await;

        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let s = adapter.login(password("pw")).await.unwrap();
        assert_eq!(s.kind, SessionKind::PersonalToken);
        assert_eq!(s.access_token, "pat-123");
        assert_eq!(s.user_id, 7);
        assert_eq!(s.refresh_token, None);
    }

    #[tokio::test]
    async fn pat_failure_keeps_refreshable_login_session() {
        let server = MockServer::start().await;
        mount_login(&server).await;
        // No /api/verify etc. mounted: minting fails with 404.
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let s = adapter.login(password("pw")).await.unwrap();
        assert_eq!(s.kind, SessionKind::LoginSession);
        assert_eq!(s.access_token, "short");
        assert_eq!(s.refresh_token.as_deref(), Some("sid1.secret"));
        assert_eq!(s.expires_at, Some(1_900_000_000));
    }

    #[tokio::test]
    async fn encrypted_password_login() {
        use super::super::password_crypto::tests::{decrypt, test_key};
        let (private, key) = test_key();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/user/login/encryption-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true,
                "data": { "enabled": true, "kid": key.kid, "public_key": key.public_key_pem }
            })))
            .mount(&server)
            .await;
        mount_login(&server).await;
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        adapter.login(password("s3cret")).await.unwrap();

        let reqs = server.received_requests().await.unwrap();
        let login = reqs
            .iter()
            .find(|r| r.url.path() == "/api/user/login")
            .unwrap();
        let body: Value = serde_json::from_slice(&login.body).unwrap();
        assert!(body.get("password").is_none(), "plaintext password sent");
        assert_eq!(body["encryption_key_id"], key.kid.as_str());
        let env = body["password_encrypted"].as_str().unwrap();
        assert_eq!(decrypt(private, &key.kid, env), "s3cret");
    }

    #[tokio::test]
    async fn two_factor_challenge_then_verify() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/user/login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true,
                "data": { "require_verification": true, "flow_token": "flow-1", "expires_at": 0,
                          "methods": [ { "method": "2fa", "available": true } ] }
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/user/login/verify"))
            .and(body_partial_json(
                json!({ "flow_token": "flow-1", "method": "2fa", "code": "123456" }),
            ))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("set-cookie", "new_api_refresh=sid2.x; Path=/api/user/auth")
                    .set_body_json(json!({
                        "success": true,
                        "data": { "access_token": "short2", "access_expires_at": 1_900_000_000,
                                  "user": { "id": 7, "username": "alice" } }
                    })),
            )
            .mount(&server)
            .await;
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let challenge = match adapter.login(password("pw")).await {
            Err(CoreError::TwoFactorRequired { challenge }) => challenge,
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(challenge.as_deref(), Some("flow-1"));
        let s = adapter
            .login(LoginInput::TwoFactor {
                challenge,
                code: " 123456 ".into(),
            })
            .await
            .unwrap();
        assert_eq!(s.kind, SessionKind::LoginSession);
        assert_eq!(s.access_token, "short2");
        assert_eq!(s.refresh_token.as_deref(), Some("sid2.x"));
    }

    #[tokio::test]
    async fn passkey_only_account_is_sent_to_browser() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/user/login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true,
                "data": { "require_verification": true, "flow_token": "f",
                          "methods": [ { "method": "passkey", "available": true } ] }
            })))
            .mount(&server)
            .await;
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        assert!(matches!(
            adapter.login(password("pw")).await,
            Err(CoreError::Unsupported(_))
        ));
    }

    #[tokio::test]
    async fn refresh_uses_cookie_and_origin() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/user/auth/refresh"))
            .and(header("cookie", "new_api_refresh=sid1.secret"))
            .and(header("origin", server.uri().as_str()))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header(
                        "set-cookie",
                        "new_api_refresh=sid1.rotated; Path=/api/user/auth",
                    )
                    .set_body_json(json!({
                        "success": true,
                        "data": { "access_token": "fresh", "access_expires_at": 1_950_000_000 }
                    })),
            )
            .mount(&server)
            .await;
        let adapter = NewApiAdapter::new(&server.uri(), reqwest::Client::new());
        let old = Session {
            kind: SessionKind::LoginSession,
            access_token: "stale".into(),
            refresh_token: Some("sid1.secret".into()),
            expires_at: Some(1),
            ..session()
        };
        let s = adapter.refresh(&old).await.unwrap();
        assert_eq!(s.access_token, "fresh");
        assert_eq!(s.refresh_token.as_deref(), Some("sid1.rotated"));
        assert_eq!(s.expires_at, Some(1_950_000_000));
        assert_eq!(s.user_id, 7);
    }

    #[tokio::test]
    async fn refresh_without_cookie_is_unauthorized() {
        let adapter = NewApiAdapter::new("http://127.0.0.1:9", reqwest::Client::new());
        let old = Session {
            kind: SessionKind::LoginSession,
            ..session()
        };
        assert!(matches!(
            adapter.refresh(&old).await,
            Err(CoreError::Unauthorized)
        ));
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
