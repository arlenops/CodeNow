//! Writing CodeNow's provider into the user-level Codex config.
//!
//! The ChatGPT desktop app's Codex mode, the Codex CLI and the IDE extension all read
//! `~/.codex/config.toml`. Only the user-level file honours `model_provider` /
//! `model_providers`, and desktop apps do not see shell `export`s, so the key is written
//! into the file itself rather than referenced through `env_key`.
//!
//! Edits go through `toml_edit`, so the user's own settings, MCP servers and comments
//! survive. CodeNow only owns `[model_providers.<provider_id>]` plus the top-level
//! `model` / `model_provider` keys while its provider is active.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{value, DocumentMut, Item, Table};

use crate::{CoreError, Result};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyPlacement {
    /// `experimental_bearer_token` inside the provider table. Leaves `auth.json`
    /// (and any ChatGPT sign-in stored there) untouched.
    #[default]
    BearerToken,
    /// `requires_openai_auth = true` + `OPENAI_API_KEY` in `auth.json` (cc-switch's layout).
    AuthJson,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodexProfile {
    pub provider_id: String,
    pub provider_name: String,
    pub base_url: String,
    pub wire_api: String,
    pub model: String,
    pub api_key: String,
    pub key_placement: KeyPlacement,
}

#[derive(Debug, Clone)]
pub struct CodexPaths {
    pub dir: PathBuf,
}

impl CodexPaths {
    /// `$CODEX_HOME`, else `~/.codex`.
    pub fn detect() -> Self {
        let dir = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))
            .unwrap_or_else(|| PathBuf::from(".codex"));
        Self { dir }
    }

    pub fn config(&self) -> PathBuf {
        self.dir.join("config.toml")
    }

    pub fn auth(&self) -> PathBuf {
        self.dir.join("auth.json")
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    pub config_path: PathBuf,
    pub backup_path: Option<PathBuf>,
}

/// Return `existing` with CodeNow's provider set as the active one.
pub fn render_config(existing: &str, p: &CodexProfile) -> Result<String> {
    let mut doc: DocumentMut = existing.parse()?;
    doc["model"] = value(&p.model);
    doc["model_provider"] = value(&p.provider_id);

    if !doc.contains_key("model_providers") {
        let mut providers = Table::new();
        providers.set_implicit(true);
        doc["model_providers"] = Item::Table(providers);
    }
    let providers = doc["model_providers"].as_table_mut().ok_or_else(|| {
        CoreError::Invalid("model_providers in config.toml is not a table".into())
    })?;

    let mut t = Table::new();
    t["name"] = value(&p.provider_name);
    t["base_url"] = value(&p.base_url);
    t["wire_api"] = value(&p.wire_api);
    match p.key_placement {
        KeyPlacement::BearerToken => t["experimental_bearer_token"] = value(&p.api_key),
        KeyPlacement::AuthJson => t["requires_openai_auth"] = value(true),
    }
    providers.insert(&p.provider_id, Item::Table(t));
    Ok(doc.to_string())
}

/// Return `existing` without CodeNow's provider. If it was active, the top-level
/// `model` / `model_provider` are removed too so Codex falls back to its defaults.
pub fn remove_profile(existing: &str, provider_id: &str) -> Result<String> {
    let mut doc: DocumentMut = existing.parse()?;
    if let Some(providers) = doc.get_mut("model_providers").and_then(Item::as_table_mut) {
        providers.remove(provider_id);
        if providers.is_empty() {
            doc.remove("model_providers");
        }
    }
    if doc.get("model_provider").and_then(Item::as_str) == Some(provider_id) {
        doc.remove("model_provider");
        doc.remove("model");
    }
    Ok(doc.to_string())
}

/// Back up and rewrite the Codex config (and `auth.json` for [`KeyPlacement::AuthJson`]).
pub fn apply(paths: &CodexPaths, p: &CodexProfile, backup_dir: &Path) -> Result<ApplyReport> {
    let config_path = paths.config();
    let existing = read_or_empty(&config_path)?;
    let backup_path = backup(&config_path, backup_dir, "config", "toml")?;
    let rendered = render_config(&existing, p)?;
    write_private(&config_path, rendered.as_bytes())?;

    if p.key_placement == KeyPlacement::AuthJson {
        let auth_path = paths.auth();
        let mut auth: serde_json::Value = match read_or_empty(&auth_path)? {
            s if s.trim().is_empty() => serde_json::json!({}),
            s => serde_json::from_str(&s)?,
        };
        backup(&auth_path, backup_dir, "auth", "json")?;
        auth["OPENAI_API_KEY"] = serde_json::Value::String(p.api_key.clone());
        write_private(&auth_path, serde_json::to_string_pretty(&auth)?.as_bytes())?;
    }

    Ok(ApplyReport {
        config_path,
        backup_path,
    })
}

/// Remove CodeNow's provider from the Codex config (used on logout).
pub fn unapply(paths: &CodexPaths, provider_id: &str, backup_dir: &Path) -> Result<()> {
    let config_path = paths.config();
    if !config_path.exists() {
        return Ok(());
    }
    let existing = read_or_empty(&config_path)?;
    backup(&config_path, backup_dir, "config", "toml")?;
    write_private(
        &config_path,
        remove_profile(&existing, provider_id)?.as_bytes(),
    )
}

/// Put back the most recent `config.toml` backup. Returns the backup used.
pub fn restore_latest_backup(paths: &CodexPaths, backup_dir: &Path) -> Result<Option<PathBuf>> {
    let mut backups: Vec<PathBuf> = match fs::read_dir(backup_dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("config-") && n.ends_with(".toml"))
            })
            .collect(),
        Err(_) => return Ok(None),
    };
    backups.sort();
    let Some(latest) = backups.pop() else {
        return Ok(None);
    };
    let bytes = fs::read(&latest).map_err(|e| CoreError::io(&latest, e))?;
    write_private(&paths.config(), &bytes)?;
    Ok(Some(latest))
}

/// `sk-abc…wxyz`, for showing which key is in use without exposing it.
pub fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 10 {
        return "*".repeat(chars.len());
    }
    let head: String = chars[..6].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

fn read_or_empty(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(CoreError::io(path, e)),
    }
}

fn backup(path: &Path, backup_dir: &Path, stem: &str, ext: &str) -> Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    fs::create_dir_all(backup_dir).map_err(|e| CoreError::io(backup_dir, e))?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%.3fZ");
    let target = backup_dir.join(format!("{stem}-{stamp}.{ext}"));
    fs::copy(path, &target).map_err(|e| CoreError::io(&target, e))?;
    Ok(Some(target))
}

/// Write through a temp file in the same directory, then rename; 0600 on Unix
/// because the file holds an API key.
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| CoreError::Invalid(format!("no parent dir for {}", path.display())))?;
    fs::create_dir_all(dir).map_err(|e| CoreError::io(dir, e))?;
    let tmp = path.with_extension("codenow.tmp");
    fs::write(&tmp, bytes).map_err(|e| CoreError::io(&tmp, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))
            .map_err(|e| CoreError::io(&tmp, e))?;
    }
    fs::rename(&tmp, path).map_err(|e| CoreError::io(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(placement: KeyPlacement) -> CodexProfile {
        CodexProfile {
            provider_id: "codenow".into(),
            provider_name: "Demo Relay".into(),
            base_url: "https://relay.example.com/v1".into(),
            wire_api: "responses".into(),
            model: "gpt-5.5".into(),
            api_key: "sk-secret".into(),
            key_placement: placement,
        }
    }

    const USER_CONFIG: &str = r#"# my settings
model = "o3"
approval_policy = "on-request"

[mcp_servers.docs]
command = "npx"
args = ["-y", "docs-mcp"]

[model_providers.other]
name = "Other"
base_url = "https://other.example.com/v1"
"#;

    #[test]
    fn render_keeps_user_settings() {
        let out = render_config(USER_CONFIG, &profile(KeyPlacement::BearerToken)).unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["model"].as_str(), Some("gpt-5.5"));
        assert_eq!(doc["model_provider"].as_str(), Some("codenow"));
        assert_eq!(doc["approval_policy"].as_str(), Some("on-request"));
        assert_eq!(doc["mcp_servers"]["docs"]["command"].as_str(), Some("npx"));
        assert_eq!(
            doc["model_providers"]["other"]["name"].as_str(),
            Some("Other")
        );
        let ours = &doc["model_providers"]["codenow"];
        assert_eq!(
            ours["base_url"].as_str(),
            Some("https://relay.example.com/v1")
        );
        assert_eq!(
            ours["experimental_bearer_token"].as_str(),
            Some("sk-secret")
        );
        assert!(out.starts_with("# my settings"));
        // Top-level keys must stay above every table or TOML would nest them.
        assert!(out.find("model_provider =").unwrap() < out.find("[mcp_servers.docs]").unwrap());
    }

    #[test]
    fn render_into_empty_file() {
        let out = render_config("", &profile(KeyPlacement::AuthJson)).unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(
            doc["model_providers"]["codenow"]["requires_openai_auth"].as_bool(),
            Some(true)
        );
        assert!(doc["model_providers"]["codenow"]
            .get("experimental_bearer_token")
            .is_none());
    }

    #[test]
    fn switching_placement_drops_the_old_key() {
        let first = render_config("", &profile(KeyPlacement::BearerToken)).unwrap();
        let second = render_config(&first, &profile(KeyPlacement::AuthJson)).unwrap();
        assert!(!second.contains("sk-secret"));
    }

    #[test]
    fn remove_restores_defaults() {
        let applied = render_config(USER_CONFIG, &profile(KeyPlacement::BearerToken)).unwrap();
        let removed = remove_profile(&applied, "codenow").unwrap();
        let doc: DocumentMut = removed.parse().unwrap();
        assert!(doc.get("model_provider").is_none());
        assert!(doc["model_providers"].get("codenow").is_none());
        assert!(doc["model_providers"].get("other").is_some());
        assert!(doc.get("mcp_servers").is_some());
    }

    #[test]
    fn apply_backs_up_and_restores() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = CodexPaths {
            dir: tmp.path().join(".codex"),
        };
        let backups = tmp.path().join("backups");
        fs::create_dir_all(&paths.dir).unwrap();
        fs::write(paths.config(), USER_CONFIG).unwrap();

        let report = apply(&paths, &profile(KeyPlacement::AuthJson), &backups).unwrap();
        assert!(report.backup_path.is_some());
        let auth: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(paths.auth()).unwrap()).unwrap();
        assert_eq!(auth["OPENAI_API_KEY"], "sk-secret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(paths.config()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        restore_latest_backup(&paths, &backups).unwrap().unwrap();
        assert_eq!(fs::read_to_string(paths.config()).unwrap(), USER_CONFIG);
    }

    #[test]
    fn masks_keys() {
        assert_eq!(mask_key("sk-abcdefghijklmnop"), "sk-abc…mnop");
        assert_eq!(mask_key("short"), "*****");
    }
}
