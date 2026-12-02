//! Per-action UAC elevation for SCM services (decision D-007).
//!
//! The unelevated attempt is always tried first; this module runs *only* the one
//! operation that Windows refused, in a single elevated PowerShell child. The app
//! never asks for administrator rights at launch, and never keeps an elevated
//! process around afterwards.
//!
//! Command text is built from a fixed template plus a validated service name, and
//! is handed to the elevated shell as `-EncodedCommand` (UTF-16LE base64) so the
//! shell cannot re-parse it into more than one statement.

use super::services;
use crate::error::{AppError, AppResult};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
}

impl ServiceAction {
    pub fn parse(raw: &str) -> AppResult<Self> {
        match raw {
            "start" => Ok(Self::Start),
            "stop" => Ok(Self::Stop),
            "restart" => Ok(Self::Restart),
            other => Err(AppError::InvalidName(format!(
                "unknown service action: {other}"
            ))),
        }
    }

    fn desired_running(self) -> bool {
        !matches!(self, Self::Stop)
    }

    /// Fixed script run inside the elevated shell. `name` is already validated
    /// (no quotes, backticks or semicolons), so `'name'` cannot break out.
    fn elevated_script(self, name: &str) -> String {
        match self {
            Self::Start => format!("& sc.exe start '{name}'; exit $LASTEXITCODE"),
            Self::Stop => format!("& sc.exe stop '{name}'; exit $LASTEXITCODE"),
            Self::Restart => format!(
                "& sc.exe stop '{name}'; Start-Sleep -Milliseconds 1500; \
                 & sc.exe start '{name}'; exit $LASTEXITCODE"
            ),
        }
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// UTF-16LE bytes → base64, the encoding `powershell -EncodedCommand` expects.
/// Hand-rolled to keep this crate dependency-free; the alphabet and padding are
/// covered by tests.
fn utf16le_base64(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b1 = chunk[0] as u32;
        let b2 = *chunk.get(1).unwrap_or(&0) as u32;
        let b3 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b1 << 16) | (b2 << 8) | b3;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// The non-elevated half: one `Start-Process -Verb RunAs`, which is what actually
/// raises the UAC prompt. Its exit code is the elevated command's.
fn launch_script(encoded: &str) -> String {
    format!(
        "$ErrorActionPreference = 'Stop'\n\
         try {{\n\
           $args = @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-EncodedCommand','{encoded}')\n\
           $p = Start-Process -FilePath 'powershell.exe' -ArgumentList $args -Verb RunAs -Wait -PassThru -WindowStyle Hidden\n\
           exit $p.ExitCode\n\
         }} catch {{\n\
           [Console]::Error.WriteLine($_.Exception.Message)\n\
           exit 1\n\
         }}"
    )
}

/// Run one already-fixed script through a single UAC prompt. `script` is built
/// by the calling platform module and may only contain validated literals
/// (paths/names it produced itself) — never frontend input.
pub fn run_script(script: &str) -> AppResult<()> {
    let encoded = utf16le_base64(script);
    let (code, _stdout, stderr) = super::ps::run_status(&launch_script(&encoded))?;
    if cancelled(&stderr) {
        return Err(AppError::Forbidden(
            "administrator approval was cancelled".into(),
        ));
    }
    match code {
        0 => Ok(()),
        5 => Err(AppError::Forbidden(
            "Windows still denied this change after approval".into(),
        )),
        other => Err(AppError::Shell(format!(
            "the elevated command failed (exit {other})"
        ))),
    }
}

fn cancelled(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    lower.contains("canceled") || lower.contains("cancelled") || stderr.contains("取消")
}

/// Poll the service until it reaches the requested state. The elevated console is
/// hidden, so the *state* is the success signal — not `sc.exe`'s exit code, which
/// is non-zero for harmless "already running" (1056) and "already stopped" (1062).
fn confirm(name: &str, desired_running: bool) -> AppResult<()> {
    for _ in 0..10 {
        match services::is_running(name) {
            Some(running) if running == desired_running => return Ok(()),
            Some(_) => std::thread::sleep(Duration::from_millis(300)),
            None => {
                return Err(AppError::NotFound(format!(
                    "service not found: {name} (administrator rights only apply to SCM services)"
                )))
            }
        }
    }
    Err(AppError::Shell(format!(
        "service '{name}' did not reach the requested state"
    )))
}

/// Run `action` for `name` through a single UAC prompt and confirm the result.
pub fn run(action: ServiceAction, name: &str) -> AppResult<()> {
    services::validate_service_name(name)?;
    let encoded = utf16le_base64(&action.elevated_script(name));
    let (code, _stdout, stderr) = super::ps::run_status(&launch_script(&encoded))?;

    if cancelled(&stderr) {
        return Err(AppError::Forbidden(
            "administrator approval was cancelled".into(),
        ));
    }

    let failure = match code {
        0 => None,
        5 => Some(AppError::Forbidden(
            "Windows still denied this change after approval".into(),
        )),
        1060 => Some(AppError::NotFound(format!("service not found: {name}"))),
        _ => None,
    };
    if let Some(err) = failure {
        // The service may still have reached the wanted state despite the code.
        if confirm(name, action.desired_running()).is_ok() {
            return Ok(());
        }
        return Err(err);
    }

    confirm(name, action.desired_running())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_powershell_encoding() {
        // Reference values produced by [Convert]::ToBase64String on UTF-16LE bytes.
        assert_eq!(utf16le_base64("A"), "QQA=");
        assert_eq!(utf16le_base64("AB"), "QQBCAA==");
        assert_eq!(utf16le_base64("sc"), "cwBjAA==");
    }

    #[test]
    fn scripts_only_contain_the_validated_name() {
        let script = ServiceAction::Start.elevated_script("MySQL80");
        assert_eq!(script, "& sc.exe start 'MySQL80'; exit $LASTEXITCODE");
        let restart = ServiceAction::Restart.elevated_script("redis");
        assert!(restart.starts_with("& sc.exe stop 'redis';"));
        assert!(restart.ends_with("& sc.exe start 'redis'; exit $LASTEXITCODE"));
    }

    #[test]
    fn unknown_actions_are_rejected() {
        assert!(ServiceAction::parse("start").is_ok());
        assert!(ServiceAction::parse("stop").is_ok());
        assert!(ServiceAction::parse("restart").is_ok());
        assert!(matches!(
            ServiceAction::parse("delete"),
            Err(AppError::InvalidName(_))
        ));
    }

    #[test]
    fn recognises_a_declined_uac_prompt() {
        assert!(cancelled(
            "This command cannot be run due to the error: The operation was canceled by the user."
        ));
        assert!(cancelled("The operation was cancelled by the user."));
        assert!(!cancelled("Access is denied"));
    }

    #[test]
    fn a_generic_elevated_script_is_encoded_not_interpolated() {
        let encoded = utf16le_base64("Copy-Item -LiteralPath 'C:\\a' -Force");
        let script = launch_script(&encoded);
        assert!(!script.contains("Copy-Item"));
        assert_eq!(script.matches("-Verb RunAs").count(), 1);
    }

    #[test]
    fn launch_script_uses_encoded_command_and_a_single_runas() {
        let script = launch_script("QQA=");
        assert_eq!(script.matches("-Verb RunAs").count(), 1);
        assert!(script.contains("'-EncodedCommand','QQA='"));
        assert!(!script.contains("sc.exe"));
    }
}
