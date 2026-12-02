//! Minimal PowerShell bridge.
//!
//! Only fixed scripts written in this crate ever reach the shell — no frontend
//! string is interpolated into a script. Anything user-supplied is validated
//! before it is used as a process/service name (see `services`).

use crate::error::{AppError, AppResult};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Force UTF-8 out so non-ASCII process names don't arrive as mojibake.
const PREAMBLE: &str =
    "$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; ";

/// Windows flag: allocate the child's console **without a window**. It only works
/// when *we* create the process — see `hidden_shell` for why that matters.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Store/MSIX PowerShell (and other packaged CLIs) are reachable only through an
/// "app execution alias" under `%LOCALAPPDATA%\Microsoft\WindowsApps`. Launching
/// an alias lets the MSIX activation shim create the real process, which ignores
/// `CREATE_NO_WINDOW` — every background call then flashes a visible console
/// window, and closing that window aborts the query. Anything under WindowsApps
/// is therefore never used for the hidden bridge.
fn is_app_alias(path: &Path) -> bool {
    path.to_string_lossy()
        .to_ascii_lowercase()
        .contains(r"\windowsapps")
}

/// A pwsh.exe that lives on a real path (MSI/zip install), never an alias.
fn real_pwsh() -> Option<String> {
    const INSTALLED: [&str; 3] = [
        r"C:\Program Files\PowerShell\7\pwsh.exe",
        r"C:\Program Files\PowerShell\7-preview\pwsh.exe",
        r"C:\Program Files\PowerShell\6\pwsh.exe",
    ];
    for candidate in INSTALLED {
        if Path::new(candidate).is_file() {
            return Some(candidate.to_string());
        }
    }
    std::env::var("PATH")
        .ok()?
        .split(';')
        .filter(|dir| !dir.trim().is_empty())
        .map(|dir| PathBuf::from(dir.trim()).join("pwsh.exe"))
        .find(|candidate| !is_app_alias(candidate) && candidate.is_file())
        .map(|candidate| candidate.display().to_string())
}

/// Absolute Windows PowerShell path — never a bare name, which can itself resolve
/// to an app execution alias.
fn windows_powershell() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    if exe.is_file() {
        exe.display().to_string()
    } else {
        "powershell.exe".to_string()
    }
}

/// Shell for the hidden bridge: a real pwsh when installed, else Windows
/// PowerShell. Deliberately excludes app-execution aliases so `CREATE_NO_WINDOW`
/// is honoured and no console window ever appears.
fn hidden_shell() -> String {
    real_pwsh().unwrap_or_else(windows_powershell)
}

/// Create a PowerShell process invisible to the user.
/// Uses Windows CREATE_NO_WINDOW flag to prevent console window creation.
/// Does NOT apply to interactive terminal/ConPTY processes.
fn invoke(script: &str) -> AppResult<std::process::Output> {
    let full = format!("{PREAMBLE}{script}");
    let mut cmd = Command::new(hidden_shell());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &full,
    ]);
    cmd.output()
        .map_err(|e| AppError::Shell(format!("powershell could not start: {e}")))
}

/// Run a fixed PowerShell script and return stdout.
pub fn run(script: &str) -> AppResult<String> {
    let out = invoke(script)?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err.trim();
        return Err(AppError::Shell(if msg.is_empty() {
            "PowerShell command failed".to_string()
        } else {
            msg.to_string()
        }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Run a fixed script and keep the exit code and stderr, for callers that must
/// tell "the user declined" apart from "Windows refused" (UAC elevation).
pub fn run_status(script: &str) -> AppResult<(i32, String, String)> {
    let out = invoke(script)?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// Run a fixed script that emits JSON and parse it.
pub fn run_json(script: &str) -> AppResult<serde_json::Value> {
    let out = run(script)?;
    let text = out.trim();
    if text.is_empty() {
        return Ok(serde_json::Value::Null);
    }
    serde_json::from_str(text)
        .map_err(|e| AppError::Parse(format!("unexpected PowerShell output: {e}")))
}

/// `ConvertTo-Json` collapses a one-element array into a bare object; normalise.
pub fn as_array(value: serde_json::Value) -> Vec<serde_json::Value> {
    match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Null => Vec::new(),
        other => vec![other],
    }
}

/// Shell for an interactive ConPTY terminal. Unlike the hidden bridge this may
/// use a Store pwsh alias: the session is user-initiated and hosted in a
/// pseudo-console, not a stray window.
pub fn shell() -> String {
    if let Some(pwsh) = real_pwsh() {
        return pwsh;
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            let candidate = PathBuf::from(dir.trim()).join("pwsh.exe");
            if candidate.is_file() {
                return candidate.display().to_string();
            }
        }
    }
    windows_powershell()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn array_normalisation() {
        assert_eq!(as_array(serde_json::Value::Null).len(), 0);
        assert_eq!(as_array(serde_json::json!({ "a": 1 })).len(), 1);
        assert_eq!(as_array(serde_json::json!([1, 2])).len(), 2);
    }

    #[test]
    fn app_execution_aliases_are_recognised() {
        assert!(is_app_alias(Path::new(
            r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\pwsh.exe"
        )));
        assert!(!is_app_alias(Path::new(
            r"C:\Program Files\PowerShell\7\pwsh.exe"
        )));
        assert!(!is_app_alias(Path::new(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
        )));
    }

    #[test]
    fn hidden_shell_is_never_an_alias() {
        assert!(!is_app_alias(Path::new(&hidden_shell())));
    }
}
