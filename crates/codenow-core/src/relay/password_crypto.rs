//! New API "password encryption in transit" (`PasswordLoginEncryptionEnabled`).
//!
//! Mirrors new-api `common/password_crypto.go` (`DecryptPassword`, v2 envelope):
//!
//! ```text
//! v2.<b64 RSA-OAEP-SHA256(aes_key, label="password-v2")>.<b64 nonce(12)>.<b64 AES-256-GCM(password, aad="password-v2:<kid>")>
//! ```
//!
//! The public key and its id come from `GET /api/user/login/encryption-key`.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};
use rsa::pkcs8::DecodePublicKey;
use rsa::{Oaep, RsaPublicKey};
use sha2::Sha256;

use crate::{CoreError, Result};

const WRAP_LABEL: &str = "password-v2";

/// The site's active password-encryption key.
#[derive(Debug, Clone)]
pub struct EncryptionKey {
    pub kid: String,
    pub public_key_pem: String,
}

pub fn encrypt_password(key: &EncryptionKey, password: &str) -> Result<String> {
    let public = RsaPublicKey::from_public_key_pem(&key.public_key_pem)
        .map_err(|e| CoreError::Invalid(format!("password encryption key: {e}")))?;
    let rng = SystemRandom::new();

    let mut aes_key = [0u8; 32];
    let mut nonce = [0u8; 12];
    rng.fill(&mut aes_key)
        .and_then(|_| rng.fill(&mut nonce))
        .map_err(|_| CoreError::Invalid("system random unavailable".into()))?;

    let wrapped = public
        .encrypt(
            &mut rand::rngs::OsRng,
            Oaep::new_with_label::<Sha256, _>(WRAP_LABEL),
            &aes_key,
        )
        .map_err(|e| CoreError::Invalid(format!("password encryption: {e}")))?;

    let sealing = LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &aes_key)
            .map_err(|_| CoreError::Invalid("aes key".into()))?,
    );
    // ring appends the tag, matching Go's gcm.Seal / gcm.Open layout.
    let mut sealed = password.as_bytes().to_vec();
    sealing
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(format!("{WRAP_LABEL}:{}", key.kid)),
            &mut sealed,
        )
        .map_err(|_| CoreError::Invalid("password encryption failed".into()))?;

    Ok(format!(
        "v2.{}.{}.{}",
        B64.encode(wrapped),
        B64.encode(nonce),
        B64.encode(sealed)
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rsa::pkcs8::EncodePublicKey;
    use rsa::RsaPrivateKey;

    /// One 2048-bit key per test binary: generating it is slow in debug builds.
    pub(crate) fn test_key() -> &'static (RsaPrivateKey, EncryptionKey) {
        static KEY: std::sync::OnceLock<(RsaPrivateKey, EncryptionKey)> =
            std::sync::OnceLock::new();
        KEY.get_or_init(|| {
            let private = RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048).unwrap();
            let pem = private
                .to_public_key()
                .to_public_key_pem(rsa::pkcs8::LineEnding::LF)
                .unwrap();
            (
                private,
                EncryptionKey {
                    kid: "kid-1".into(),
                    public_key_pem: pem,
                },
            )
        })
    }

    /// Same steps as new-api `DecryptPassword` for the v2 envelope.
    pub(crate) fn decrypt(private: &RsaPrivateKey, kid: &str, envelope: &str) -> String {
        let parts: Vec<&str> = envelope.split('.').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], "v2");
        let wrapped = B64.decode(parts[1]).unwrap();
        let nonce: [u8; 12] = B64.decode(parts[2]).unwrap().try_into().unwrap();
        let mut sealed = B64.decode(parts[3]).unwrap();
        let aes_key = private
            .decrypt(Oaep::new_with_label::<Sha256, _>(WRAP_LABEL), &wrapped)
            .unwrap();
        let opening = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &aes_key).unwrap());
        let plain = opening
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(format!("{WRAP_LABEL}:{kid}")),
                &mut sealed,
            )
            .unwrap();
        String::from_utf8(plain.to_vec()).unwrap()
    }

    #[test]
    fn round_trip_matches_server_format() {
        let (private, key) = test_key();
        let env = encrypt_password(key, "pässwörd-长密码").unwrap();
        assert!(env.starts_with("v2."));
        assert_eq!(decrypt(private, &key.kid, &env), "pässwörd-长密码");
    }

    #[test]
    fn wrong_kid_fails_to_open() {
        let (private, key) = test_key();
        let env = encrypt_password(key, "pw").unwrap();
        let result = std::panic::catch_unwind(|| decrypt(private, "other", &env));
        assert!(result.is_err());
    }
}
