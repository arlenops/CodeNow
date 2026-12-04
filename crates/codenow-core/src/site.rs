//! Site config: everything the operator sets in the console for one relay site.
//!
//! The console serves it as a [`SignedSiteConfig`]: the JSON bytes (base64) plus an
//! Ed25519 signature over those exact bytes. The client ships with the console's public
//! key baked in, so a tampered or spoofed config (pointing users at a phishing relay)
//! is rejected.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::codex::KeyPlacement;
use crate::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelKind {
    NewApi,
    Sub2Api,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteConfig {
    pub site_id: String,
    /// Display name of the relay site.
    pub name: String,
    pub panel: PanelKind,
    /// Web origin of the panel, e.g. `https://relay.example.com`. Panel APIs hang off it.
    pub site_url: String,
    /// OpenAI-compatible base URL written into Codex, e.g. `https://relay.example.com/v1`.
    pub api_base_url: String,
    #[serde(default)]
    pub brand: Brand,
    #[serde(default)]
    pub login: LoginPolicy,
    /// Groups the operator exposes in the client, in display order.
    #[serde(default)]
    pub groups: Vec<GroupPolicy>,
    #[serde(default)]
    pub topup: TopupPolicy,
    #[serde(default)]
    pub notice: Option<String>,
    #[serde(default)]
    pub codex: CodexPolicy,
    /// Increases on every save in the console; the client ignores older configs.
    #[serde(default)]
    pub version: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Brand {
    #[serde(default)]
    pub app_name: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub primary_color: Option<String>,
    #[serde(default)]
    pub support_url: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginMode {
    /// Username/password form inside the client.
    #[default]
    Password,
    /// System browser + bridge page + `codenow://auth` callback (captcha, 2FA, OAuth sites).
    Browser,
    Both,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LoginPolicy {
    #[serde(default)]
    pub mode: LoginMode,
    /// Bridge page on the relay's own origin, see `bridge/` in the repo.
    #[serde(default)]
    pub bridge_url: Option<String>,
    #[serde(default)]
    pub register_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupPolicy {
    /// Group identifier on the panel: the group name on New API, the numeric id on Sub2API.
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Model written to Codex when this group is synced.
    pub default_model: String,
    /// Upstream channels of this group serve `/v1/responses`. Only these are shown.
    #[serde(default)]
    pub codex_ready: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TopupPolicy {
    /// Panel payment method ids, e.g. `alipay`, `wxpay`, `stripe`.
    #[serde(default)]
    pub methods: Vec<String>,
    /// Preset amounts shown as buttons, in the panel's top-up unit.
    #[serde(default)]
    pub amounts: Vec<u32>,
    #[serde(default)]
    pub redeem_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodexPolicy {
    /// Key under `[model_providers]` that CodeNow owns.
    #[serde(default = "default_provider_id")]
    pub provider_id: String,
    #[serde(default)]
    pub key_placement: KeyPlacement,
    #[serde(default = "default_wire_api")]
    pub wire_api: String,
}

impl Default for CodexPolicy {
    fn default() -> Self {
        Self {
            provider_id: default_provider_id(),
            key_placement: KeyPlacement::default(),
            wire_api: default_wire_api(),
        }
    }
}

fn default_provider_id() -> String {
    "codenow".into()
}

fn default_wire_api() -> String {
    "responses".into()
}

impl SiteConfig {
    pub fn display_name(&self) -> &str {
        self.brand.app_name.as_deref().unwrap_or(&self.name)
    }

    /// Groups the client should list: exposed by the operator and able to serve Codex.
    pub fn visible_groups(&self) -> impl Iterator<Item = &GroupPolicy> {
        self.groups.iter().filter(|g| g.codex_ready)
    }

    pub fn group(&self, id: &str) -> Option<&GroupPolicy> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn validate(&self) -> Result<()> {
        for (field, value) in [
            ("site_url", &self.site_url),
            ("api_base_url", &self.api_base_url),
        ] {
            let url =
                url::Url::parse(value).map_err(|e| CoreError::Invalid(format!("{field}: {e}")))?;
            let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
            if url.scheme() != "https" && !local {
                return Err(CoreError::Invalid(format!("{field} must use https")));
            }
        }
        if self.codex.provider_id.is_empty()
            || !self
                .codex
                .provider_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(CoreError::Invalid("codex.provider_id".into()));
        }
        Ok(())
    }
}

/// Wire format served by the console at `GET /api/public/sites/{site_id}/config`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedSiteConfig {
    /// Base64 of the UTF-8 JSON of [`SiteConfig`].
    pub payload: String,
    /// Base64 Ed25519 signature over the decoded payload bytes.
    pub signature: String,
    #[serde(default)]
    pub key_id: Option<String>,
}

impl SignedSiteConfig {
    /// `public_key` is the raw 32-byte Ed25519 key, base64-encoded.
    pub fn verify(&self, public_key: &str) -> Result<SiteConfig> {
        let key = B64
            .decode(public_key.trim())
            .map_err(|_| CoreError::BadSignature)?;
        let payload = B64
            .decode(&self.payload)
            .map_err(|_| CoreError::BadSignature)?;
        let signature = B64
            .decode(&self.signature)
            .map_err(|_| CoreError::BadSignature)?;
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
            .verify(&payload, &signature)
            .map_err(|_| CoreError::BadSignature)?;
        let config: SiteConfig = serde_json::from_slice(&payload)?;
        config.validate()?;
        Ok(config)
    }
}

/// Fetch and verify the site config from the console.
pub async fn fetch_site_config(
    http: &reqwest::Client,
    console_url: &str,
    site_id: &str,
    public_key: &str,
) -> Result<SiteConfig> {
    let url = format!(
        "{}/api/public/sites/{}/config",
        console_url.trim_end_matches('/'),
        site_id
    );
    let signed: SignedSiteConfig = http
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let config = signed.verify(public_key)?;
    if config.site_id != site_id {
        return Err(CoreError::Invalid("site_id mismatch".into()));
    }
    Ok(config)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    pub fn sample_site() -> SiteConfig {
        SiteConfig {
            site_id: "demo".into(),
            name: "Demo Relay".into(),
            panel: PanelKind::NewApi,
            site_url: "https://relay.example.com".into(),
            api_base_url: "https://relay.example.com/v1".into(),
            brand: Brand {
                app_name: Some("Demo CodeNow".into()),
                ..Default::default()
            },
            login: LoginPolicy::default(),
            groups: vec![
                GroupPolicy {
                    id: "codex".into(),
                    display_name: "Codex".into(),
                    description: None,
                    default_model: "gpt-5.5".into(),
                    codex_ready: true,
                },
                GroupPolicy {
                    id: "chat-only".into(),
                    display_name: "Chat".into(),
                    description: None,
                    default_model: "gpt-4o".into(),
                    codex_ready: false,
                },
            ],
            topup: TopupPolicy::default(),
            notice: None,
            codex: CodexPolicy::default(),
            version: 1,
        }
    }

    fn sign(config: &SiteConfig) -> (SignedSiteConfig, String) {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let payload = serde_json::to_vec(config).unwrap();
        let signed = SignedSiteConfig {
            payload: B64.encode(&payload),
            signature: B64.encode(pair.sign(&payload).as_ref()),
            key_id: None,
        };
        (signed, B64.encode(pair.public_key().as_ref()))
    }

    #[test]
    fn verifies_a_signed_config() {
        let (signed, pk) = sign(&sample_site());
        let config = signed.verify(&pk).unwrap();
        assert_eq!(config, sample_site());
        assert_eq!(config.visible_groups().count(), 1);
        assert_eq!(config.display_name(), "Demo CodeNow");
    }

    #[test]
    fn rejects_tampered_payload() {
        let (mut signed, pk) = sign(&sample_site());
        let mut evil = sample_site();
        evil.api_base_url = "https://phish.example.com/v1".into();
        signed.payload = B64.encode(serde_json::to_vec(&evil).unwrap());
        assert!(matches!(signed.verify(&pk), Err(CoreError::BadSignature)));
    }

    /// Signed by the Go console (console/internal/server TestSignedFixture):
    /// proves the two implementations agree on payload, signature and JSON shape.
    #[test]
    fn verifies_console_fixture() {
        let raw = include_str!("../../../console/testdata/signed_site.json");
        let fixture: serde_json::Value = serde_json::from_str(raw).unwrap();
        let signed: SignedSiteConfig =
            serde_json::from_value(fixture["signed"].clone()).unwrap();
        let config = signed
            .verify(fixture["public_key"].as_str().unwrap())
            .unwrap();
        assert_eq!(config.site_id, "demo");
        assert_eq!(config.panel, PanelKind::NewApi);
        assert_eq!(config.codex, CodexPolicy::default());
        assert_eq!(config.visible_groups().count(), 1);
        assert_eq!(config.topup.amounts, vec![10, 50]);
    }

    #[test]
    fn rejects_plain_http() {
        let mut site = sample_site();
        site.site_url = "http://relay.example.com".into();
        assert!(site.validate().is_err());
        site.site_url = "http://localhost:3000".into();
        assert!(site.validate().is_ok());
    }
}
