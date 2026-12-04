//! One interface over the relay panels CodeNow supports.
//!
//! Every call runs as the logged-in user. The panel's admin key never reaches the client.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::site::{PanelKind, SiteConfig};
use crate::Result;

pub mod newapi;
pub mod password_crypto;
pub mod sub2api;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    /// Long-lived personal access token (New API PAT, or one minted by the bridge page).
    PersonalToken,
    /// Short-lived login token, renewed with `refresh_token`.
    LoginSession,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub panel: PanelKind,
    pub kind: SessionKind,
    pub user_id: i64,
    pub username: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Unix seconds; `None` for tokens that do not expire.
    #[serde(default)]
    pub expires_at: Option<i64>,
}

impl Session {
    /// True when the token expires within `margin_secs`.
    pub fn expires_soon(&self, margin_secs: i64) -> bool {
        match self.expires_at {
            Some(at) => chrono::Utc::now().timestamp() + margin_secs >= at,
            None => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LoginInput {
    Password {
        username: String,
        password: String,
    },
    /// Second step after [`crate::CoreError::TwoFactorRequired`].
    TwoFactor {
        #[serde(default)]
        challenge: Option<String>,
        code: String,
    },
    /// Delivered by the bridge page through `codenow://auth?...` after a browser login.
    BrowserCallback {
        user_id: i64,
        token: String,
        #[serde(default)]
        username: Option<String>,
        /// Sub2API only: lets the client renew the browser's login token.
        #[serde(default)]
        refresh_token: Option<String>,
        /// Sub2API only: when `token` expires (unix seconds or milliseconds).
        #[serde(default)]
        expires_at: Option<i64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub user_id: i64,
    pub username: String,
    #[serde(default)]
    pub display_name: Option<String>,
    /// Balance in the site's display currency (USD on both panels by default).
    pub balance: f64,
    #[serde(default)]
    pub used: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelayGroup {
    /// Same meaning as [`crate::site::GroupPolicy::id`].
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Price multiplier; `None` when the panel reports it as "auto".
    #[serde(default)]
    pub ratio: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiKeyInfo {
    pub id: i64,
    pub name: String,
    /// Full key, e.g. `sk-...`. Only ever written to the local Codex config.
    pub key: String,
    pub group: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PayAction {
    /// Open this URL in the system browser.
    OpenUrl { url: String },
    /// Submit these fields to `url` (EasyPay style). The client writes a local
    /// auto-submitting HTML page and opens it in the system browser.
    PostForm {
        url: String,
        fields: BTreeMap<String, String>,
    },
    /// Show this content as a QR code inside the client.
    QrCode { content: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopupOrder {
    #[serde(default)]
    pub order_id: Option<String>,
    pub action: PayAction,
}

#[async_trait]
pub trait RelayAdapter: Send + Sync {
    fn panel(&self) -> PanelKind;

    async fn login(&self, input: LoginInput) -> Result<Session>;

    /// Renew a session close to expiry. Personal tokens are returned unchanged.
    async fn refresh(&self, session: &Session) -> Result<Session>;

    async fn profile(&self, session: &Session) -> Result<Profile>;

    async fn list_groups(&self, session: &Session) -> Result<Vec<RelayGroup>>;

    /// Find the user's key named `key_name` in `group`, creating it if missing,
    /// and return it with the full key revealed.
    async fn ensure_group_key(
        &self,
        session: &Session,
        group: &str,
        key_name: &str,
    ) -> Result<ApiKeyInfo>;

    async fn create_topup(
        &self,
        session: &Session,
        amount: u32,
        method: &str,
    ) -> Result<TopupOrder>;

    async fn redeem(&self, session: &Session, code: &str) -> Result<()>;
}

pub fn adapter_for(site: &SiteConfig, http: reqwest::Client) -> Box<dyn RelayAdapter> {
    match site.panel {
        PanelKind::NewApi => Box::new(newapi::NewApiAdapter::new(&site.site_url, http)),
        PanelKind::Sub2Api => Box::new(sub2api::Sub2ApiAdapter::new(&site.site_url, http)),
    }
}

/// Name of the key CodeNow keeps per group, so repeated syncs reuse one key.
pub fn key_name_for_group(group: &str) -> String {
    format!("codenow-{group}")
}

/// Accept unix seconds or milliseconds.
pub(crate) fn normalize_unix(t: i64) -> i64 {
    if t > 10_000_000_000 {
        t / 1000
    } else {
        t
    }
}

pub(crate) fn trim_base(url: &str) -> String {
    url.trim_end_matches('/').to_string()
}
