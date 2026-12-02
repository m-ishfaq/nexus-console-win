//! Dashboard metrics. One snapshot per call — the frontend polls it on the
//! Dashboard tab only, so nothing here runs while the user is elsewhere.

use crate::error::{AppError, AppResult};
use crate::platform::SystemMetrics;

#[tauri::command]
pub async fn get_system_metrics() -> AppResult<SystemMetrics> {
    tauri::async_runtime::spawn_blocking(collect)
        .await
        .map_err(|e| AppError::Io(format!("metrics task failed: {e}")))?
}

/// Open a web address in the user's own browser instead of navigating the app's
/// webview away from the console (which would strand the user with no back
/// button). Only plain http(s) links are accepted: this crosses the IPC
/// boundary into a shell, so nothing else may ever reach it.
#[tauri::command]
pub async fn open_external_url(url: String) -> AppResult<()> {
    let url = validated_web_url(&url)?.to_string();
    tauri::async_runtime::spawn_blocking(move || open_in_default_browser(&url))
        .await
        .map_err(|e| AppError::Shell(format!("browser task failed: {e}")))?
}

fn validated_web_url(url: &str) -> AppResult<&str> {
    let trimmed = url.trim();
    let is_web = trimmed.starts_with("https://") || trimmed.starts_with("http://");
    // `cmd /C start` is a shell beneath the spawn, so anything that could be
    // read as another command, a quote or a newline is refused outright.
    let unsafe_char = |c: char| {
        c.is_whitespace() || c.is_control() || matches!(c, '"' | '&' | '|' | '<' | '>' | '^')
    };
    if !is_web || trimmed.len() > 2048 || trimmed.chars().any(unsafe_char) {
        return Err(AppError::InvalidName(format!(
            "not a web address: {trimmed}"
        )));
    }
    Ok(trimmed)
}

#[cfg(windows)]
fn open_in_default_browser(url: &str) -> AppResult<()> {
    crate::commands::hidden_command("cmd")
        .args(["/C", "start", "", url])
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::Shell(format!("could not open the browser: {e}")))
}

#[cfg(not(windows))]
fn open_in_default_browser(url: &str) -> AppResult<()> {
    std::process::Command::new("open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::Shell(format!("could not open the browser: {e}")))
}

fn collect() -> AppResult<SystemMetrics> {
    #[cfg(windows)]
    {
        crate::platform::windows::metrics::collect()
    }
    #[cfg(unix)]
    {
        Ok(crate::platform::unix::system_metrics())
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(AppError::NotFound("unsupported platform".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_opened() {
        assert_eq!(
            validated_web_url(" https://example.com/profile ").unwrap(),
            "https://example.com/profile"
        );
        assert!(validated_web_url("http://127.0.0.1:8080").is_ok());
        assert!(validated_web_url("file:///C:/Windows").is_err());
        assert!(validated_web_url("javascript:alert(1)").is_err());
        assert!(validated_web_url("https://example.com/?a=1&b=2").is_err());
        assert!(validated_web_url("https://example.com/\ncalc").is_err());
        assert!(validated_web_url("").is_err());
    }
}
