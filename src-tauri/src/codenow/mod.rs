//! CodeNow single-site mode: Tauri commands over `codenow-core`.
//!
//! Kept in its own module so the upstream cc-switch code stays untouched apart from
//! three hooks in `lib.rs` (module declaration, `manage`, command list) and one line in
//! `handle_deeplink_url` for the `codenow://auth` browser-login callback.

mod session_store;

use std::path::PathBuf;

use codenow_core::codex::{self, CodexPaths};
use codenow_core::launcher::{self, LaunchOutcome};
use codenow_core::relay::{
    adapter_for, LoginInput, PayAction, Profile, RelayAdapter, Session, SessionKind,
};
use codenow_core::site::{fetch_site_config, SignedSiteConfig, SiteConfig};
use codenow_core::store::{FileSessionStore, SessionStore};
use codenow_core::sync::{sync_group, SyncReport};
use codenow_core::CoreError;
use serde::Serialize;
use session_store::KeychainSessionStore;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

/// Baked in per operator by the console's build pipeline (see docs/codenow/BUILD.md).
const SITE_ID: Option<&str> = option_env!("CODENOW_SITE_ID");
const CONSOLE_URL: Option<&str> = option_env!("CODENOW_CONSOLE_URL");
const CONFIG_PUBKEY: Option<&str> = option_env!("CODENOW_CONFIG_PUBKEY");

/// Product name of this build (tray, login item). Set per site by build.rs.
pub const APP_NAME: &str = env!("CODENOW_APP_NAME");
/// False for `VITE_CODENOW_MODE=off` builds, which keep the full CC Switch UI and tray.
pub const SINGLE_SITE: bool = !cfg!(codenow_multi);
/// `codenow://auth` or `codenow-<site>://auth`, see build.rs.
pub const AUTH_CALLBACK_PREFIX: &str = concat!(env!("CODENOW_DEEPLINK_SCHEME"), "://auth");
pub const SESSION_CHANGED_EVENT: &str = "codenow://session-changed";

pub struct CodeNowState {
    http: reqwest::Client,
    site: Mutex<Option<SiteConfig>>,
    session: Mutex<Option<Session>>,
    pending_browser_login: Mutex<Option<String>>,
    store: KeychainSessionStore,
}

impl Default for CodeNowState {
    fn default() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("CodeNow/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        Self {
            http,
            site: Mutex::new(None),
            session: Mutex::new(None),
            pending_browser_login: Mutex::new(None),
            store: KeychainSessionStore::new(
                SITE_ID.unwrap_or("dev"),
                FileSessionStore::new(data_dir().join("session.json")),
            ),
        }
    }
}

/// Same directory as the rest of the app's data (`crate::config::APP_DIR_NAME`).
fn data_dir() -> PathBuf {
    crate::config::get_home_dir().join(crate::config::APP_DIR_NAME)
}

fn backup_dir() -> PathBuf {
    data_dir().join("codex-backups")
}

/// Error shape the frontend receives from every `codenow_*` command.
#[derive(Debug, Serialize)]
pub struct CmdError {
    code: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    challenge: Option<String>,
}

impl From<CoreError> for CmdError {
    fn from(e: CoreError) -> Self {
        let challenge = match &e {
            CoreError::TwoFactorRequired { challenge } => challenge.clone(),
            _ => None,
        };
        Self {
            code: e.code().into(),
            message: e.to_string(),
            challenge,
        }
    }
}

impl CmdError {
    fn other(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            challenge: None,
        }
    }
}

type CmdResult<T> = Result<T, CmdError>;

// ---------------------------------------------------------------- site config

/// Load the site config: console (verified) → cached signed copy → dev file.
async fn load_site(state: &CodeNowState) -> CmdResult<SiteConfig> {
    if let Some(site) = state.site.lock().await.clone() {
        return Ok(site);
    }
    let site = match (SITE_ID, CONSOLE_URL, CONFIG_PUBKEY) {
        (Some(site_id), Some(console), Some(pubkey)) => {
            let cache = data_dir().join("site.signed.json");
            match fetch_site_config(&state.http, console, site_id, pubkey).await {
                Ok(site) => site,
                Err(e) => {
                    log::warn!("codenow: console unreachable, using cached site config: {e}");
                    let bytes = std::fs::read(&cache).map_err(|_| CmdError::from(e))?;
                    let signed: SignedSiteConfig =
                        serde_json::from_slice(&bytes).map_err(CoreError::from)?;
                    signed.verify(pubkey)?
                }
            }
        }
        _ => dev_site()?,
    };
    *state.site.lock().await = Some(site.clone());
    Ok(site)
}

/// Unsigned config for local development only: `CODENOW_SITE_FILE=/path/site.json pnpm dev`.
fn dev_site() -> CmdResult<SiteConfig> {
    if !cfg!(debug_assertions) {
        return Err(CmdError::other(
            "not_configured",
            "this build has no site configured (CODENOW_SITE_ID / CODENOW_CONSOLE_URL / CODENOW_CONFIG_PUBKEY)",
        ));
    }
    let path = std::env::var("CODENOW_SITE_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| data_dir().join("site.dev.json"));
    let bytes = std::fs::read(&path).map_err(|e| CoreError::io(&path, e))?;
    let site: SiteConfig = serde_json::from_slice(&bytes).map_err(CoreError::from)?;
    site.validate()?;
    Ok(site)
}

async fn adapter(state: &CodeNowState) -> CmdResult<(SiteConfig, Box<dyn RelayAdapter>)> {
    let site = load_site(state).await?;
    let adapter = adapter_for(&site, state.http.clone());
    Ok((site, adapter))
}

// ---------------------------------------------------------------- session

/// Current session, renewed if close to expiry. `Unauthorized` sends the UI to login.
async fn current_session(state: &CodeNowState, adapter: &dyn RelayAdapter) -> CmdResult<Session> {
    let mut guard = state.session.lock().await;
    if guard.is_none() {
        *guard = state.store.load()?;
    }
    let session = guard.clone().ok_or(CoreError::Unauthorized)?;
    if session.panel != adapter.panel() {
        *guard = None;
        state.store.clear()?;
        return Err(CoreError::Unauthorized.into());
    }
    if session.kind == SessionKind::LoginSession && session.expires_soon(120) {
        match adapter.refresh(&session).await {
            Ok(next) => {
                state.store.save(&next)?;
                *guard = Some(next.clone());
                return Ok(next);
            }
            // Only a refused refresh ends the session; a network error (offline, site
            // down) keeps it, and the old token is used while it is still valid.
            Err(CoreError::Unauthorized) => {
                *guard = None;
                state.store.clear()?;
                return Err(CoreError::Unauthorized.into());
            }
            Err(e) if session.expires_soon(0) => return Err(e.into()),
            Err(e) => log::warn!("codenow: session refresh failed, keeping it: {e}"),
        }
    }
    Ok(session)
}

async fn set_session(state: &CodeNowState, session: Option<Session>) -> CmdResult<()> {
    match &session {
        Some(s) => state.store.save(s)?,
        None => state.store.clear()?,
    }
    *state.session.lock().await = session;
    Ok(())
}

/// Run a relay call; on `Unauthorized` drop the stored session so the UI shows login.
async fn with_session<T, F, Fut>(state: &CodeNowState, f: F) -> CmdResult<T>
where
    F: FnOnce(SiteConfig, Box<dyn RelayAdapter>, Session) -> Fut,
    Fut: std::future::Future<Output = Result<T, CoreError>>,
{
    let (site, adapter) = adapter(state).await?;
    let session = current_session(state, adapter.as_ref()).await?;
    match f(site, adapter, session).await {
        Err(CoreError::Unauthorized) => {
            set_session(state, None).await?;
            Err(CoreError::Unauthorized.into())
        }
        other => other.map_err(Into::into),
    }
}

#[derive(Debug, Serialize)]
pub struct SessionView {
    user_id: i64,
    username: String,
}

impl From<&Session> for SessionView {
    fn from(s: &Session) -> Self {
        Self {
            user_id: s.user_id,
            username: s.username.clone(),
        }
    }
}

// ---------------------------------------------------------------- commands

#[tauri::command]
pub async fn codenow_get_site(state: State<'_, CodeNowState>) -> CmdResult<SiteConfig> {
    load_site(&state).await
}

#[tauri::command]
pub async fn codenow_get_session(state: State<'_, CodeNowState>) -> CmdResult<Option<SessionView>> {
    let (_, adapter) = adapter(&state).await?;
    match current_session(&state, adapter.as_ref()).await {
        Ok(s) => Ok(Some(SessionView::from(&s))),
        Err(e) if e.code == "unauthorized" => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn codenow_login(
    state: State<'_, CodeNowState>,
    input: LoginInput,
) -> CmdResult<SessionView> {
    let (_, adapter) = adapter(&state).await?;
    let session = adapter.login(input).await?;
    let view = SessionView::from(&session);
    set_session(&state, Some(session)).await?;
    Ok(view)
}

/// Open the bridge page in the system browser; it comes back via `codenow://auth`.
#[tauri::command]
pub async fn codenow_begin_browser_login(
    app: AppHandle,
    state: State<'_, CodeNowState>,
) -> CmdResult<()> {
    let site = load_site(&state).await?;
    let bridge = site
        .login
        .bridge_url
        .clone()
        .ok_or_else(|| CmdError::other("not_configured", "no bridge_url in site config"))?;
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    *state.pending_browser_login.lock().await = Some(nonce.clone());
    let mut url =
        url::Url::parse(&bridge).map_err(|e| CmdError::other("invalid", e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("state", &nonce)
        .append_pair("callback", AUTH_CALLBACK_PREFIX);
    crate::host_open::open_url(&app, url.as_str()).map_err(|e| CmdError::other("open", e))
}

/// Called from `handle_deeplink_url` for
/// `codenow://auth?state=..&uid=..&token=..&username=..[&refresh=..&expires=..]` (see `bridge/`).
/// Returns true when the URL was ours.
pub fn handle_auth_callback(app: &AppHandle, url_str: &str) -> bool {
    if !url_str.starts_with(AUTH_CALLBACK_PREFIX) {
        return false;
    }
    let app = app.clone();
    let url_str = url_str.to_string();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<CodeNowState>();
        let result = complete_browser_login(&state, &url_str).await;
        if let Err(e) = &result {
            log::warn!("codenow: browser login failed: {}", e.message);
        }
        let _ = app.emit(SESSION_CHANGED_EVENT, result.is_ok());
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    });
    true
}

async fn complete_browser_login(state: &CodeNowState, url_str: &str) -> CmdResult<()> {
    let url = url::Url::parse(url_str).map_err(|e| CmdError::other("invalid", e.to_string()))?;
    let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
    let expected = state.pending_browser_login.lock().await.take();
    if expected.is_none() || q.get("state") != expected.as_ref() {
        return Err(CmdError::other("invalid", "login state mismatch"));
    }
    let user_id = q
        .get("uid")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| CmdError::other("invalid", "uid missing"))?;
    let token = q
        .get("token")
        .cloned()
        .ok_or_else(|| CmdError::other("invalid", "token missing"))?;
    let (_, adapter) = adapter(state).await?;
    let session = adapter
        .login(LoginInput::BrowserCallback {
            user_id,
            token,
            username: q.get("username").cloned(),
            refresh_token: q.get("refresh").cloned(),
            expires_at: q.get("expires").and_then(|v| v.parse().ok()),
        })
        .await?;
    // Validate the token before keeping it.
    adapter.profile(&session).await?;
    set_session(state, Some(session)).await
}

#[tauri::command]
pub async fn codenow_logout(
    state: State<'_, CodeNowState>,
    remove_codex_config: bool,
) -> CmdResult<()> {
    if remove_codex_config {
        let site = load_site(&state).await?;
        codex::unapply(
            &CodexPaths::detect(),
            &site.codex.provider_id,
            &backup_dir(),
        )?;
    }
    set_session(&state, None).await
}

#[tauri::command]
pub async fn codenow_profile(state: State<'_, CodeNowState>) -> CmdResult<Profile> {
    with_session(&state, |_, a, s| async move { a.profile(&s).await }).await
}

#[derive(Debug, Serialize)]
pub struct GroupView {
    id: String,
    display_name: String,
    description: Option<String>,
    default_model: String,
    ratio: Option<f64>,
}

/// Groups the operator offers for Codex that this user can actually use.
#[tauri::command]
pub async fn codenow_groups(state: State<'_, CodeNowState>) -> CmdResult<Vec<GroupView>> {
    with_session(&state, |site, a, s| async move {
        let usable = a.list_groups(&s).await?;
        Ok(site
            .visible_groups()
            .filter_map(|policy| {
                let relay = usable.iter().find(|g| g.id == policy.id)?;
                Some(GroupView {
                    id: policy.id.clone(),
                    display_name: policy.display_name.clone(),
                    description: policy.description.clone().or(relay.description.clone()),
                    default_model: policy.default_model.clone(),
                    ratio: relay.ratio,
                })
            })
            .collect())
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TopupView {
    /// Payment page opened in the system browser; poll the balance.
    Opened { order_id: Option<String> },
    /// Show `content` as a QR code.
    QrCode {
        order_id: Option<String>,
        content: String,
    },
}

#[tauri::command]
pub async fn codenow_create_topup(
    app: AppHandle,
    state: State<'_, CodeNowState>,
    amount: u32,
    method: String,
) -> CmdResult<TopupView> {
    let order = with_session(&state, |_, a, s| async move {
        a.create_topup(&s, amount, &method).await
    })
    .await?;
    match order.action {
        PayAction::OpenUrl { url } => {
            crate::host_open::open_url(&app, &url).map_err(|e| CmdError::other("open", e))?;
            Ok(TopupView::Opened {
                order_id: order.order_id,
            })
        }
        PayAction::PostForm { url, fields } => {
            let page = data_dir().join("pay.html");
            std::fs::create_dir_all(data_dir()).map_err(|e| CoreError::io(data_dir(), e))?;
            std::fs::write(&page, auto_submit_form(&url, &fields))
                .map_err(|e| CoreError::io(&page, e))?;
            crate::host_open::open_path(&app, &page).map_err(|e| CmdError::other("open", e))?;
            Ok(TopupView::Opened {
                order_id: order.order_id,
            })
        }
        PayAction::QrCode { content } => Ok(TopupView::QrCode {
            order_id: order.order_id,
            content,
        }),
    }
}

fn auto_submit_form(url: &str, fields: &std::collections::BTreeMap<String, String>) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
    let inputs: String = fields
        .iter()
        .map(|(k, v)| {
            format!(
                r#"<input type="hidden" name="{}" value="{}">"#,
                esc(k),
                esc(v)
            )
        })
        .collect();
    format!(
        r#"<!doctype html><meta charset="utf-8"><title>Redirecting to payment…</title>
<form id="f" method="post" action="{}">{}</form>
<script>document.getElementById("f").submit()</script>"#,
        esc(url),
        inputs
    )
}

#[tauri::command]
pub async fn codenow_redeem(state: State<'_, CodeNowState>, code: String) -> CmdResult<()> {
    with_session(&state, |_, a, s| async move { a.redeem(&s, &code).await }).await
}

#[tauri::command]
pub async fn codenow_sync(
    state: State<'_, CodeNowState>,
    group_id: String,
) -> CmdResult<SyncReport> {
    with_session(&state, |site, a, s| async move {
        sync_group(
            a.as_ref(),
            &s,
            &site,
            &group_id,
            &CodexPaths::detect(),
            &backup_dir(),
        )
        .await
    })
    .await
}

#[tauri::command]
pub async fn codenow_launch() -> CmdResult<LaunchOutcome> {
    Ok(launcher::restart_chatgpt().await?)
}

/// Whether this build trusts an updater key (scripts/codenow-build.mjs sets one only
/// when the operator passes `--updater-pubkey`).
fn updates_configured(app: &tauri::AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .is_some_and(|updater| {
            let pubkey = updater.get("pubkey").and_then(|v| v.as_str()).unwrap_or("");
            let endpoints = updater
                .get("endpoints")
                .and_then(|v| v.as_array())
                .map_or(0, Vec::len);
            !pubkey.trim().is_empty() && endpoints > 0
        })
}

#[tauri::command]
pub fn codenow_updates_configured(app: tauri::AppHandle) -> bool {
    updates_configured(&app)
}

/// Checks the operator's update feed; returns the newer version, if any. Installing
/// goes through the upstream `install_update_and_restart` command.
#[tauri::command]
pub async fn codenow_check_update(app: tauri::AppHandle) -> CmdResult<Option<String>> {
    if !updates_configured(&app) {
        return Ok(None);
    }
    let updater =
        crate::app_update::build_updater(&app).map_err(|e| CmdError::other("update", e))?;
    let update = updater
        .check()
        .await
        .map_err(|e| CmdError::other("update", e.to_string()))?;
    Ok(update.map(|u| u.version))
}

#[tauri::command]
pub async fn codenow_restore_codex() -> CmdResult<Option<String>> {
    let restored = codex::restore_latest_backup(&CodexPaths::detect(), &backup_dir())?;
    Ok(restored.map(|p| p.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pay_form_escapes_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("name".to_string(), "a\"><script>".to_string());
        let html = auto_submit_form("https://pay.example.com/submit.php", &fields);
        assert!(html.contains("a&quot;&gt;&lt;script&gt;"));
        assert!(!html.contains("a\"><script>"));
    }
}
