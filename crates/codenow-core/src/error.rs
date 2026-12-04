use std::path::PathBuf;

pub type Result<T, E = CoreError> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),

    /// The relay answered but refused the request; the message is the relay's own.
    #[error("{0}")]
    Relay(String),

    /// Missing, expired or revoked session: the UI should send the user back to login.
    #[error("not logged in or the session has expired")]
    Unauthorized,

    /// Password was accepted, a one-time code is needed. `challenge` is passed back
    /// unchanged with the code (Sub2API's temp_token).
    #[error("two-factor code required")]
    TwoFactorRequired { challenge: Option<String> },

    #[error("not supported by this panel yet: {0}")]
    Unsupported(&'static str),

    #[error("site config signature is invalid")]
    BadSignature,

    #[error("invalid data: {0}")]
    Invalid(String),

    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("toml error: {0}")]
    Toml(#[from] toml_edit::TomlError),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

impl CoreError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    /// Stable machine-readable code for the frontend to branch on.
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::Http(_) => "network",
            CoreError::Relay(_) => "relay",
            CoreError::Unauthorized => "unauthorized",
            CoreError::TwoFactorRequired { .. } => "two_factor_required",
            CoreError::Unsupported(_) => "unsupported",
            CoreError::BadSignature => "bad_signature",
            CoreError::Invalid(_) => "invalid",
            CoreError::Io { .. } => "io",
            CoreError::Toml(_) => "toml",
            CoreError::Json(_) => "json",
        }
    }
}
