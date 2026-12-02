// The ONLY place Doctor filesystem locations live. Each location resolves per
// platform; macOS keeps its existing paths, Windows uses the native ones.

use std::path::PathBuf;

/// `HOME` on macOS, `USERPROFILE` on Windows (Git Bash sets HOME to a POSIX path,
/// which is not what Explorer-launched processes or Claude's encoding use).
pub fn home() -> Option<PathBuf> {
    let (primary, fallback) = if cfg!(windows) {
        ("USERPROFILE", "HOME")
    } else {
        ("HOME", "USERPROFILE")
    };
    std::env::var_os(primary)
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os(fallback).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

pub fn claude_projects_dir() -> Option<PathBuf> {
    home().map(|h| h.join(".claude").join("projects"))
}

pub fn claude_settings_file() -> Option<PathBuf> {
    home().map(|h| h.join(".claude").join("settings.json"))
}

/// `~/claude-history-archive/<project>/…` + INDEX.md on both platforms.
pub fn archive_root() -> Option<PathBuf> {
    home().map(|h| h.join("claude-history-archive"))
}

/// Stable VSCode only — Insiders/VSCodium variants when someone asks.
#[cfg(not(windows))]
pub fn vscode_user_dir() -> Option<PathBuf> {
    home().map(|h| h.join("Library/Application Support/Code/User"))
}

/// `%APPDATA%\Code\User` on Windows.
#[cfg(windows)]
pub fn vscode_user_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .map(|appdata| appdata.join("Code").join("User"))
        .or_else(|| home().map(|h| h.join("AppData/Roaming/Code/User")))
}

pub fn vscode_workspace_storage() -> Option<PathBuf> {
    vscode_user_dir().map(|d| d.join("workspaceStorage"))
}

pub fn vscode_global_state_db() -> Option<PathBuf> {
    vscode_user_dir().map(|d| d.join("globalStorage").join("state.vscdb"))
}

pub fn vscode_extensions_dir() -> Option<PathBuf> {
    home().map(|h| h.join(".vscode").join("extensions"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_discoverable() {
        assert!(home().is_some(), "no HOME/USERPROFILE on this machine");
    }

    #[test]
    fn claude_paths_are_under_home() {
        let home = home().unwrap();
        assert!(claude_projects_dir().unwrap().starts_with(&home));
        assert!(archive_root().unwrap().starts_with(&home));
    }
}
