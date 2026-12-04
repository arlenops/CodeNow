//! Relay session in the OS keychain (macOS Keychain, Windows Credential Manager,
//! Linux Secret Service), reusing the keychain access cc-switch already ships for
//! Antigravity accounts.
//!
//! The 0600 JSON file is kept only as a fallback for machines without a usable
//! keychain (e.g. Linux without a Secret Service daemon), and a session saved there by
//! an earlier build is moved into the keychain on first load.

use codenow_core::relay::Session;
use codenow_core::store::{FileSessionStore, SessionStore};
use codenow_core::{CoreError, Result};

use crate::services::agy_account::keychain::{AgyLoginStore, SystemKeychain};

pub struct KeychainSessionStore {
    keychain: Box<dyn AgyLoginStore>,
    file: FileSessionStore,
}

impl KeychainSessionStore {
    /// `account` separates white-label builds for different sites on one machine.
    pub fn new(account: &'static str, file: FileSessionStore) -> Self {
        Self {
            keychain: Box::new(SystemKeychain::codenow(account)),
            file,
        }
    }

    #[cfg(test)]
    fn with_keychain(keychain: Box<dyn AgyLoginStore>, file: FileSessionStore) -> Self {
        Self { keychain, file }
    }
}

fn keychain_err(e: crate::error::AppError) -> CoreError {
    CoreError::Invalid(format!("keychain: {e}"))
}

impl SessionStore for KeychainSessionStore {
    fn load(&self) -> Result<Option<Session>> {
        // Allows the OS to ask the user to unlock the keychain.
        match self.keychain.read_for_switch() {
            Ok(Some(raw)) => Ok(serde_json::from_str(&raw).ok()),
            Ok(None) => {
                let Some(session) = self.file.load()? else {
                    return Ok(None);
                };
                // Migrate a session written by an earlier build (or by the fallback).
                match self.keychain.write(&serde_json::to_string(&session)?) {
                    Ok(()) => self.file.clear()?,
                    Err(e) => log::warn!("codenow: keychain write failed, keeping file: {e}"),
                }
                Ok(Some(session))
            }
            Err(e) => {
                log::warn!("codenow: keychain unavailable, using file store: {e}");
                self.file.load()
            }
        }
    }

    fn save(&self, session: &Session) -> Result<()> {
        match self.keychain.write(&serde_json::to_string(session)?) {
            Ok(()) => self.file.clear(),
            Err(e) => {
                log::warn!("codenow: keychain write failed, using file store: {e}");
                self.file.save(session)
            }
        }
    }

    fn clear(&self) -> Result<()> {
        let keychain = self.keychain.delete().map_err(keychain_err);
        self.file.clear()?;
        keychain
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use codenow_core::relay::SessionKind;
    use codenow_core::site::PanelKind;

    use super::*;
    use crate::error::AppError;

    #[derive(Default)]
    struct Stub {
        value: Mutex<Option<String>>,
        broken: bool,
    }

    impl AgyLoginStore for Stub {
        fn read(&self) -> std::result::Result<Option<String>, AppError> {
            if self.broken {
                return Err(AppError::Config("keychain unavailable".into()));
            }
            Ok(self.value.lock().unwrap().clone())
        }
        fn write(&self, value: &str) -> std::result::Result<(), AppError> {
            if self.broken {
                return Err(AppError::Config("keychain unavailable".into()));
            }
            *self.value.lock().unwrap() = Some(value.to_string());
            Ok(())
        }
        fn delete(&self) -> std::result::Result<(), AppError> {
            *self.value.lock().unwrap() = None;
            Ok(())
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

    #[test]
    fn saves_to_keychain_and_migrates_old_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.json");
        FileSessionStore::new(&path).save(&session()).unwrap();

        let store = KeychainSessionStore::with_keychain(
            Box::new(Stub::default()),
            FileSessionStore::new(&path),
        );
        assert_eq!(store.load().unwrap(), Some(session()));
        assert!(!path.exists(), "old file should be moved into the keychain");
        assert_eq!(store.load().unwrap(), Some(session()));
        store.clear().unwrap();
        assert_eq!(store.load().unwrap(), None);
    }

    #[test]
    fn falls_back_to_file_without_keychain() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.json");
        let store = KeychainSessionStore::with_keychain(
            Box::new(Stub {
                broken: true,
                ..Default::default()
            }),
            FileSessionStore::new(&path),
        );
        store.save(&session()).unwrap();
        assert!(path.exists());
        assert_eq!(store.load().unwrap(), Some(session()));
    }
}
