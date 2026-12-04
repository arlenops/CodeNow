//! CodeNow core.
//!
//! Everything the white-label client does that is not UI lives here, so it can be
//! tested without Tauri:
//!
//! - [`site`]: the operator's site config, fetched from the console and verified with Ed25519.
//! - [`relay`]: one [`relay::RelayAdapter`] trait with a New API and a Sub2API implementation.
//! - [`codex`]: merging our provider into `~/.codex/config.toml` without touching anything else.
//! - [`sync`]: "pick a group, press Sync" — ensure the group key exists, then write Codex config.
//! - [`launcher`]: restart the ChatGPT desktop app so Codex re-reads its config.
//! - [`store`]: where the user's relay session is kept between launches.

pub mod codex;
pub mod error;
pub mod launcher;
pub mod relay;
pub mod site;
pub mod store;
pub mod sync;

pub use error::{CoreError, Result};
