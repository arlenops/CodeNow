//! "Pick a group, press Sync": make sure the user has a key for the group on the
//! relay, then point Codex at the relay with that key and the group's default model.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::codex::{self, CodexPaths, CodexProfile};
use crate::relay::{key_name_for_group, RelayAdapter, Session};
use crate::site::SiteConfig;
use crate::{CoreError, Result};

#[derive(Debug, Clone, Serialize)]
pub struct SyncReport {
    pub group_id: String,
    pub group_name: String,
    pub model: String,
    pub key_name: String,
    pub key_masked: String,
    pub config_path: PathBuf,
    pub backup_path: Option<PathBuf>,
}

pub async fn sync_group(
    adapter: &dyn RelayAdapter,
    session: &Session,
    site: &SiteConfig,
    group_id: &str,
    paths: &CodexPaths,
    backup_dir: &Path,
) -> Result<SyncReport> {
    let policy = site
        .visible_groups()
        .find(|g| g.id == group_id)
        .ok_or_else(|| CoreError::Invalid(format!("group {group_id} is not offered for Codex")))?;

    let key_name = key_name_for_group(group_id);
    let key = adapter
        .ensure_group_key(session, group_id, &key_name)
        .await?;

    let profile = CodexProfile {
        provider_id: site.codex.provider_id.clone(),
        provider_name: site.display_name().to_string(),
        base_url: site.api_base_url.clone(),
        wire_api: site.codex.wire_api.clone(),
        model: policy.default_model.clone(),
        api_key: key.key.clone(),
        key_placement: site.codex.key_placement,
    };
    let report = codex::apply(paths, &profile, backup_dir)?;

    Ok(SyncReport {
        group_id: group_id.to_string(),
        group_name: policy.display_name.clone(),
        model: policy.default_model.clone(),
        key_name,
        key_masked: codex::mask_key(&key.key),
        config_path: report.config_path,
        backup_path: report.backup_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relay::{ApiKeyInfo, LoginInput, Profile, RelayGroup, SessionKind, TopupOrder};
    use crate::site::tests::sample_site;
    use crate::site::PanelKind;
    use async_trait::async_trait;

    struct FakeRelay;

    #[async_trait]
    impl RelayAdapter for FakeRelay {
        fn panel(&self) -> PanelKind {
            PanelKind::NewApi
        }
        async fn login(&self, _: LoginInput) -> Result<Session> {
            unimplemented!()
        }
        async fn refresh(&self, s: &Session) -> Result<Session> {
            Ok(s.clone())
        }
        async fn profile(&self, _: &Session) -> Result<Profile> {
            unimplemented!()
        }
        async fn list_groups(&self, _: &Session) -> Result<Vec<RelayGroup>> {
            Ok(vec![])
        }
        async fn ensure_group_key(
            &self,
            _: &Session,
            group: &str,
            name: &str,
        ) -> Result<ApiKeyInfo> {
            Ok(ApiKeyInfo {
                id: 1,
                name: name.into(),
                key: "sk-1234567890abcdef".into(),
                group: group.into(),
            })
        }
        async fn create_topup(&self, _: &Session, _: u32, _: &str) -> Result<TopupOrder> {
            unimplemented!()
        }
        async fn redeem(&self, _: &Session, _: &str) -> Result<()> {
            unimplemented!()
        }
    }

    fn session() -> Session {
        Session {
            panel: PanelKind::NewApi,
            kind: SessionKind::PersonalToken,
            user_id: 1,
            username: "a".into(),
            access_token: "t".into(),
            refresh_token: None,
            expires_at: None,
        }
    }

    #[tokio::test]
    async fn sync_writes_codex_config() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = CodexPaths {
            dir: tmp.path().join(".codex"),
        };
        let report = sync_group(
            &FakeRelay,
            &session(),
            &sample_site(),
            "codex",
            &paths,
            &tmp.path().join("b"),
        )
        .await
        .unwrap();
        assert_eq!(report.model, "gpt-5.5");
        assert_eq!(report.key_masked, "sk-123…cdef");
        let text = std::fs::read_to_string(paths.config()).unwrap();
        assert!(text.contains("model_provider = \"codenow\""));
        assert!(text.contains("base_url = \"https://relay.example.com/v1\""));
    }

    #[tokio::test]
    async fn refuses_groups_not_ready_for_codex() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = CodexPaths {
            dir: tmp.path().join(".codex"),
        };
        let err = sync_group(
            &FakeRelay,
            &session(),
            &sample_site(),
            "chat-only",
            &paths,
            tmp.path(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, CoreError::Invalid(_)));
    }
}
