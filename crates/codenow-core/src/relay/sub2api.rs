//! Sub2API (Wei-Shaw/sub2api) adapter.
//!
//! Sub2API documents no user-side REST API; these endpoints were read from its Vue
//! frontend (`frontend/src/api/*.ts`, Dec 2026). All live under `/api/v1` and wrap
//! results as `{ code: 0, message, data }`.
//!
//! | step     | endpoint |
//! |----------|----------|
//! | login    | `POST /auth/login` → tokens, or `{requires_2fa, temp_token}` then `POST /auth/login/2fa` |
//! | refresh  | `POST /auth/refresh` `{refresh_token}` |
//! | profile  | `GET  /auth/me` (balance in USD) |
//! | groups   | `GET  /groups/available` |
//! | keys     | `GET  /keys`, `POST /keys` `{name, group_id}` |
//! | top-up   | `POST /payment/orders` `{amount, payment_type, order_type: "balance"}`, `POST /redeem` |

use async_trait::async_trait;
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    normalize_unix, trim_base, ApiKeyInfo, LoginInput, PayAction, Profile, RelayAdapter,
    RelayGroup, Session, SessionKind, TopupOrder,
};
use crate::site::PanelKind;
use crate::{CoreError, Result};

pub struct Sub2ApiAdapter {
    api: String,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct Envelope<T> {
    code: Value,
    #[serde(default)]
    message: String,
    data: Option<T>,
}

#[derive(Deserialize)]
struct AuthData {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    user: Option<UserData>,
    #[serde(default)]
    requires_2fa: bool,
    temp_token: Option<String>,
}

#[derive(Deserialize)]
struct UserData {
    id: i64,
    #[serde(default)]
    username: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    balance: f64,
}

#[derive(Deserialize)]
struct GroupData {
    id: i64,
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    rate_multiplier: Option<f64>,
    #[serde(default)]
    status: Option<String>,
}

#[derive(Deserialize)]
struct KeyData {
    id: i64,
    name: String,
    key: String,
    group_id: Option<i64>,
    #[serde(default)]
    status: String,
}

impl Sub2ApiAdapter {
    pub fn new(site_url: &str, http: reqwest::Client) -> Self {
        Self {
            api: format!("{}/api/v1", trim_base(site_url)),
            http,
        }
    }

    fn req(&self, method: Method, path: &str) -> RequestBuilder {
        self.http.request(method, format!("{}{}", self.api, path))
    }

    fn authed(&self, method: Method, path: &str, s: &Session) -> RequestBuilder {
        self.req(method, path).bearer_auth(&s.access_token)
    }

    async fn send<T: DeserializeOwned>(&self, req: RequestBuilder) -> Result<T> {
        let resp = req.send().await?;
        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(CoreError::Unauthorized);
        }
        let bytes = resp.bytes().await?;
        let env: Envelope<T> = match serde_json::from_slice(&bytes) {
            Ok(env) => env,
            Err(_) if !status.is_success() => {
                return Err(CoreError::Relay(format!("HTTP {status}")))
            }
            Err(e) => return Err(e.into()),
        };
        if env.code != json!(0) {
            return Err(CoreError::Relay(if env.message.is_empty() {
                format!("request failed ({})", env.code)
            } else {
                env.message
            }));
        }
        env.data
            .ok_or_else(|| CoreError::Invalid("response has no data".into()))
    }

    fn session_from(&self, auth: AuthData, fallback_name: Option<String>) -> Result<Session> {
        let token = auth
            .access_token
            .ok_or_else(|| CoreError::Invalid("login returned no access token".into()))?;
        let user = auth.user;
        Ok(Session {
            panel: PanelKind::Sub2Api,
            kind: SessionKind::LoginSession,
            user_id: user.as_ref().map(|u| u.id).unwrap_or_default(),
            username: user
                .map(|u| {
                    if u.username.is_empty() {
                        u.email
                    } else {
                        u.username
                    }
                })
                .or(fallback_name)
                .unwrap_or_default(),
            access_token: token,
            refresh_token: auth.refresh_token,
            expires_at: auth
                .expires_in
                .map(|secs| chrono::Utc::now().timestamp() + secs),
        })
    }

    async fn list_keys(&self, s: &Session) -> Result<Vec<KeyData>> {
        let data: Value = self
            .send(
                self.authed(Method::GET, "/keys", s)
                    .query(&[("page", "1"), ("page_size", "100")]),
            )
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
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect())
    }
}

#[async_trait]
impl RelayAdapter for Sub2ApiAdapter {
    fn panel(&self) -> PanelKind {
        PanelKind::Sub2Api
    }

    async fn login(&self, input: LoginInput) -> Result<Session> {
        match input {
            LoginInput::Password { username, password } => {
                // TODO(verify): sites with Turnstile / Tencent captcha on login need browser login.
                let auth: AuthData = self
                    .send(
                        self.req(Method::POST, "/auth/login")
                            .json(&json!({ "email": username, "password": password })),
                    )
                    .await?;
                if auth.requires_2fa {
                    return Err(CoreError::TwoFactorRequired {
                        challenge: auth.temp_token,
                    });
                }
                self.session_from(auth, Some(username))
            }
            LoginInput::TwoFactor { challenge, code } => {
                let temp_token = challenge
                    .ok_or_else(|| CoreError::Invalid("missing two-factor challenge".into()))?;
                let auth: AuthData = self
                    .send(
                        self.req(Method::POST, "/auth/login/2fa")
                            .json(&json!({ "temp_token": temp_token, "totp_code": code.trim() })),
                    )
                    .await?;
                self.session_from(auth, None)
            }
            LoginInput::BrowserCallback {
                user_id,
                token,
                username,
                refresh_token,
                expires_at,
            } => Ok(Session {
                panel: PanelKind::Sub2Api,
                // The bridge hands over the browser's login tokens.
                kind: SessionKind::LoginSession,
                user_id,
                username: username.unwrap_or_default(),
                access_token: token,
                refresh_token,
                expires_at: expires_at.map(normalize_unix),
            }),
        }
    }

    async fn refresh(&self, session: &Session) -> Result<Session> {
        let refresh_token = session
            .refresh_token
            .as_deref()
            .ok_or(CoreError::Unauthorized)?;
        let auth: AuthData = self
            .send(
                self.req(Method::POST, "/auth/refresh")
                    .json(&json!({ "refresh_token": refresh_token })),
            )
            .await
            .map_err(|e| match e {
                CoreError::Relay(_) => CoreError::Unauthorized,
                other => other,
            })?;
        let mut next = self.session_from(auth, Some(session.username.clone()))?;
        next.user_id = session.user_id;
        if next.refresh_token.is_none() {
            next.refresh_token = session.refresh_token.clone();
        }
        Ok(next)
    }

    async fn profile(&self, s: &Session) -> Result<Profile> {
        let user: UserData = self.send(self.authed(Method::GET, "/auth/me", s)).await?;
        Ok(Profile {
            user_id: user.id,
            username: if user.username.is_empty() {
                user.email
            } else {
                user.username
            },
            display_name: None,
            balance: user.balance,
            used: None,
        })
    }

    async fn list_groups(&self, s: &Session) -> Result<Vec<RelayGroup>> {
        let groups: Vec<GroupData> = self
            .send(self.authed(Method::GET, "/groups/available", s))
            .await?;
        Ok(groups
            .into_iter()
            .filter(|g| g.status.as_deref().unwrap_or("active") == "active")
            .map(|g| RelayGroup {
                id: g.id.to_string(),
                name: g.name,
                description: g.description.filter(|d| !d.is_empty()),
                ratio: g.rate_multiplier,
            })
            .collect())
    }

    async fn ensure_group_key(
        &self,
        s: &Session,
        group: &str,
        key_name: &str,
    ) -> Result<ApiKeyInfo> {
        let group_id: i64 = group.parse().map_err(|_| {
            CoreError::Invalid(format!("Sub2API group id must be numeric: {group}"))
        })?;
        let existing =
            self.list_keys(s).await?.into_iter().find(|k| {
                k.name == key_name && k.group_id == Some(group_id) && k.status == "active"
            });
        let key = match existing {
            Some(k) => k,
            None => {
                self.send(
                    self.authed(Method::POST, "/keys", s)
                        .json(&json!({ "name": key_name, "group_id": group_id })),
                )
                .await?
            }
        };
        Ok(ApiKeyInfo {
            id: key.id,
            name: key.name,
            key: key.key,
            group: group.to_string(),
        })
    }

    async fn create_topup(&self, s: &Session, amount: u32, method: &str) -> Result<TopupOrder> {
        let data: Value = self
            .send(
                self.authed(Method::POST, "/payment/orders", s)
                    .json(&json!({
                        "amount": amount,
                        "payment_type": method,
                        "order_type": "balance",
                    })),
            )
            .await?;
        let order_id = data
            .get("out_trade_no")
            .or_else(|| data.get("order_id"))
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            });
        let pay_url = data
            .get("pay_url")
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty());
        let qr = data
            .get("qr_code")
            .and_then(Value::as_str)
            .filter(|q| !q.is_empty());
        let action = match (pay_url, qr) {
            (Some(url), _) => PayAction::OpenUrl { url: url.into() },
            (None, Some(content)) => PayAction::QrCode {
                content: content.into(),
            },
            // Stripe/Airwallex return a client_secret for an embedded widget.
            (None, None) => {
                return Err(CoreError::Unsupported(
                    "this payment method needs the web checkout",
                ))
            }
        };
        Ok(TopupOrder { order_id, action })
    }

    async fn redeem(&self, s: &Session, code: &str) -> Result<()> {
        let _: Value = self
            .send(
                self.authed(Method::POST, "/redeem", s)
                    .json(&json!({ "code": code })),
            )
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{body_partial_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn ok(data: Value) -> ResponseTemplate {
        ResponseTemplate::new(200)
            .set_body_json(json!({ "code": 0, "message": "ok", "data": data }))
    }

    #[tokio::test]
    async fn login_with_two_factor() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/v1/auth/login"))
            .respond_with(ok(json!({ "requires_2fa": true, "temp_token": "tmp" })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/v1/auth/login/2fa"))
            .and(body_partial_json(json!({ "temp_token": "tmp", "totp_code": "123456" })))
            .respond_with(ok(json!({
                "access_token": "jwt", "refresh_token": "r1", "expires_in": 86400, "token_type": "Bearer",
                "user": { "id": 3, "username": "bob", "email": "bob@example.com", "balance": 12.5 }
            })))
            .mount(&server)
            .await;

        let adapter = Sub2ApiAdapter::new(&server.uri(), reqwest::Client::new());
        let err = adapter
            .login(LoginInput::Password {
                username: "bob@example.com".into(),
                password: "pw".into(),
            })
            .await
            .unwrap_err();
        let challenge = match err {
            CoreError::TwoFactorRequired { challenge } => challenge,
            other => panic!("unexpected {other:?}"),
        };
        let s = adapter
            .login(LoginInput::TwoFactor {
                challenge,
                code: "123456".into(),
            })
            .await
            .unwrap();
        assert_eq!(s.user_id, 3);
        assert_eq!(s.refresh_token.as_deref(), Some("r1"));
        assert!(!s.expires_soon(60));
    }

    #[tokio::test]
    async fn ensure_key_reuses_existing() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/keys"))
            .and(header("authorization", "Bearer jwt"))
            .respond_with(ok(json!({ "items": [
                { "id": 9, "name": "codenow-5", "key": "sk-live", "group_id": 5, "status": "active" }
            ], "total": 1 })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/v1/keys"))
            .respond_with(ok(json!({})))
            .expect(0)
            .mount(&server)
            .await;

        let adapter = Sub2ApiAdapter::new(&server.uri(), reqwest::Client::new());
        let session = Session {
            panel: PanelKind::Sub2Api,
            kind: SessionKind::LoginSession,
            user_id: 3,
            username: "bob".into(),
            access_token: "jwt".into(),
            refresh_token: None,
            expires_at: None,
        };
        let key = adapter
            .ensure_group_key(&session, "5", "codenow-5")
            .await
            .unwrap();
        assert_eq!(key.key, "sk-live");
    }

    #[tokio::test]
    async fn relay_error_message_surfaces() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/v1/redeem"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "code": "REDEEM_CODE_USED", "message": "code already used"
            })))
            .mount(&server)
            .await;
        let adapter = Sub2ApiAdapter::new(&server.uri(), reqwest::Client::new());
        let session = Session {
            panel: PanelKind::Sub2Api,
            kind: SessionKind::LoginSession,
            user_id: 3,
            username: "bob".into(),
            access_token: "jwt".into(),
            refresh_token: None,
            expires_at: None,
        };
        match adapter.redeem(&session, "X").await {
            Err(CoreError::Relay(m)) => assert_eq!(m, "code already used"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
