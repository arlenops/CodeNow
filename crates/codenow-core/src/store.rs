//! Where the relay session lives between launches.
//!
//! TODO: replace [`FileSessionStore`] with the OS keychain (macOS Keychain, Windows
//! Credential Manager, Secret Service on Linux) before release. The trait keeps the
//! rest of the code independent of that choice.

use std::fs;
use std::path::PathBuf;

use crate::relay::Session;
use crate::{CoreError, Result};

pub trait SessionStore: Send + Sync {
    fn load(&self) -> Result<Option<Session>>;
    fn save(&self, session: &Session) -> Result<()>;
    fn clear(&self) -> Result<()>;
}

/// JSON file readable only by the current user (0600 on Unix).
pub struct FileSessionStore {
    path: PathBuf,
}

impl FileSessionStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl SessionStore for FileSessionStore {
    fn load(&self) -> Result<Option<Session>> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(CoreError::io(&self.path, e)),
        }
    }

    fn save(&self, session: &Session) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| CoreError::io(dir, e))?;
        }
        fs::write(&self.path, serde_json::to_vec(session)?)
            .map_err(|e| CoreError::io(&self.path, e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600))
                .map_err(|e| CoreError::io(&self.path, e))?;
        }
        Ok(())
    }

    fn clear(&self) -> Result<()> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(CoreError::io(&self.path, e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relay::SessionKind;
    use crate::site::PanelKind;

    #[test]
    fn round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = FileSessionStore::new(tmp.path().join("session.json"));
        assert!(store.load().unwrap().is_none());
        let s = Session {
            panel: PanelKind::NewApi,
            kind: SessionKind::PersonalToken,
            user_id: 1,
            username: "a".into(),
            access_token: "t".into(),
            refresh_token: None,
            expires_at: None,
        };
        store.save(&s).unwrap();
        assert_eq!(store.load().unwrap(), Some(s));
        store.clear().unwrap();
        assert!(store.load().unwrap().is_none());
    }
}
