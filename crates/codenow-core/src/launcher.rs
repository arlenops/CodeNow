//! Restart the ChatGPT desktop app so Codex re-reads `~/.codex/config.toml`
//! (the app only reads it at startup).
//!
//! TODO(verify on real machines): the macOS bundle name and the Windows Start-menu
//! entry / process name of the ChatGPT desktop app.

use std::time::Duration;

use serde::Serialize;
use tokio::process::Command;

use crate::Result;

pub const DOWNLOAD_URL: &str = "https://openai.com/chatgpt/download/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LaunchOutcome {
    Started,
    Restarted,
    NotInstalled {
        download_url: String,
    },
    /// No ChatGPT desktop app on this OS (Linux); Codex CLI still picks up the config.
    Unsupported,
}

/// Quit the app if it is running, wait for it to exit, then start it.
pub async fn restart_chatgpt() -> Result<LaunchOutcome> {
    platform::restart().await
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
async fn run(cmd: &mut Command) -> Option<std::process::Output> {
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: do not flash a console window.
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output().await.ok()
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
async fn wait_until<F, Fut>(mut done: F, timeout: Duration) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let step = Duration::from_millis(250);
    let mut waited = Duration::ZERO;
    while waited < timeout {
        if done().await {
            return true;
        }
        tokio::time::sleep(step).await;
        waited += step;
    }
    done().await
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::path::PathBuf;

    const APP_NAME: &str = "ChatGPT";

    fn installed() -> bool {
        let mut candidates = vec![PathBuf::from(format!("/Applications/{APP_NAME}.app"))];
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(format!("Applications/{APP_NAME}.app")));
        }
        candidates.iter().any(|p| p.exists())
    }

    async fn running() -> bool {
        run(Command::new("pgrep").args(["-x", APP_NAME]))
            .await
            .is_some_and(|o| o.status.success())
    }

    pub async fn restart() -> Result<LaunchOutcome> {
        if !installed() {
            return Ok(LaunchOutcome::NotInstalled {
                download_url: DOWNLOAD_URL.into(),
            });
        }
        let was_running = running().await;
        if was_running {
            let script = format!("tell application \"{APP_NAME}\" to quit");
            run(Command::new("osascript").args(["-e", &script])).await;
            if !wait_until(|| async { !running().await }, Duration::from_secs(10)).await {
                run(Command::new("pkill").args(["-x", APP_NAME])).await;
                wait_until(|| async { !running().await }, Duration::from_secs(3)).await;
            }
        }
        run(Command::new("open").args(["-a", APP_NAME])).await;
        Ok(if was_running {
            LaunchOutcome::Restarted
        } else {
            LaunchOutcome::Started
        })
    }
}

#[cfg(windows)]
mod platform {
    use super::*;

    const PROCESS: &str = "ChatGPT.exe";
    const START_MENU_NAME: &str = "ChatGPT";

    /// Store (MSIX) apps are started through their AppUserModelID.
    async fn app_id() -> Option<String> {
        let script = format!(
            "(Get-StartApps | Where-Object {{ $_.Name -eq '{START_MENU_NAME}' }} | Select-Object -First 1).AppID"
        );
        let out = run(Command::new("powershell").args(["-NoProfile", "-Command", &script])).await?;
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!id.is_empty()).then_some(id)
    }

    async fn running() -> bool {
        let filter = format!("IMAGENAME eq {PROCESS}");
        run(Command::new("tasklist").args(["/FI", &filter, "/NH"]))
            .await
            .is_some_and(|o| String::from_utf8_lossy(&o.stdout).contains(PROCESS))
    }

    pub async fn restart() -> Result<LaunchOutcome> {
        let Some(app_id) = app_id().await else {
            return Ok(LaunchOutcome::NotInstalled {
                download_url: DOWNLOAD_URL.into(),
            });
        };
        let was_running = running().await;
        if was_running {
            run(Command::new("taskkill").args(["/IM", PROCESS, "/T"])).await;
            if !wait_until(|| async { !running().await }, Duration::from_secs(10)).await {
                run(Command::new("taskkill").args(["/IM", PROCESS, "/T", "/F"])).await;
                wait_until(|| async { !running().await }, Duration::from_secs(3)).await;
            }
        }
        run(Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{app_id}"))).await;
        Ok(if was_running {
            LaunchOutcome::Restarted
        } else {
            LaunchOutcome::Started
        })
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::*;

    pub async fn restart() -> Result<LaunchOutcome> {
        Ok(LaunchOutcome::Unsupported)
    }
}
