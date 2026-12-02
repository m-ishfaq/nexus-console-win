//! Windows Subsystem for Linux, driven through `wsl.exe`.
//!
//! Three things make this less trivial than it looks:
//!   1. `wsl.exe` writes **UTF-16LE**, not UTF-8 — reading it as a String gives
//!      NUL-interleaved garbage, so the bytes are decoded explicitly.
//!   2. Its header text is localized, so rows are parsed positionally from the
//!      last two columns (version, state) and the rest of the line is the name.
//!   3. A distro name is user data that ends up in an argument list, so it is
//!      validated against a strict character set — never passed through raw.

use crate::commands::hidden_command;
use crate::commands::wsl::{WslDistroDto, WslStatusDto};
use crate::error::{AppError, AppResult};
use std::process::Output;

/// `wsl.exe` emits UTF-16LE. Detect it from the BOM or from the NUL holes that
/// every ASCII character leaves behind.
fn decode_output(bytes: &[u8]) -> String {
    let body = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
    let utf16 = bytes.starts_with(&[0xFF, 0xFE])
        || (body.len() >= 4 && body[0] != 0 && body[1] == 0 && body[2] != 0 && body[3] == 0);
    if utf16 {
        let (pairs, _) = body.as_chunks::<2>();
        let units: Vec<u16> = pairs
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(body).into_owned()
    }
    .replace('\0', "")
}

fn failure_message(output: &Output) -> String {
    let stderr = decode_output(&output.stderr);
    let stdout = decode_output(&output.stdout);
    let text = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let text = text.trim();
    if text.is_empty() {
        format!("wsl.exe exited with {}.", output.status)
    } else {
        text.lines().take(4).collect::<Vec<_>>().join(" ")
    }
}

/// Distro names may contain spaces and dots, never leading dashes — a name must
/// not be able to turn into a `wsl.exe` flag.
fn validate_distro_name(name: &str) -> AppResult<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidName("No distro name given.".into()));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::InvalidName(
            "A distro name cannot start with “-”.".into(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
    {
        return Err(AppError::InvalidName(format!(
            "“{trimmed}” is not a valid WSL distro name."
        )));
    }
    Ok(())
}

/// Split a table row into its columns. WSL pads columns with two or more
/// spaces, while a *single* space is part of a value — that distinction is what
/// keeps a distro called "My Dev Box" whole and a localized state like
/// "En cours" in one piece.
fn columns(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut current = String::new();
    let mut spaces = 0usize;
    for ch in line.chars() {
        if ch.is_whitespace() {
            spaces += 1;
            if spaces >= 2 && !current.is_empty() {
                cols.push(std::mem::take(&mut current));
            }
            continue;
        }
        if spaces == 1 && !current.is_empty() {
            current.push(' ');
        }
        spaces = 0;
        current.push(ch);
    }
    if !current.is_empty() {
        cols.push(current);
    }
    cols
}

/// Parse `wsl --list --verbose`. The first non-empty line is the header in
/// whatever language Windows is set to, so rows are recognized by their shape
/// (`[*] NAME  STATE  VERSION`) rather than by matching the header text.
fn parse_distro_list(text: &str) -> Vec<WslDistroDto> {
    let mut distros = Vec::new();
    for line in text.lines().skip_while(|l| l.trim().is_empty()) {
        if line.trim().is_empty() {
            continue;
        }
        let is_default = line.trim_start().starts_with('*');
        let body = line.trim().trim_start_matches('*').trim_start();
        let cols = columns(body);
        if cols.len() < 3 {
            continue;
        }
        // Header rows (in any language) have no numeric version.
        let Some(version) = cols[2].trim().parse::<u32>().ok() else {
            continue;
        };
        let name = cols[0].trim().to_string();
        if name.is_empty() {
            continue;
        }
        distros.push(WslDistroDto {
            name,
            state: cols[1].trim().to_string(),
            version: Some(version),
            is_default,
        });
    }
    distros
}

/// First `x.y[.z…]` token in `wsl --version`, which is otherwise localized.
fn parse_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|token| token.trim_matches(|c: char| !c.is_ascii_digit() && c != '.'))
        .find(|token| {
            token.contains('.')
                && token.starts_with(|c: char| c.is_ascii_digit())
                && token.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
        .map(|token| token.to_string())
}

fn wsl_binary() -> Option<std::path::PathBuf> {
    crate::commands::on_path(&["wsl.exe"])
}

pub fn status() -> AppResult<WslStatusDto> {
    let Some(_bin) = wsl_binary() else {
        return Ok(WslStatusDto {
            cli_available: false,
            version: None,
            distros: Vec::new(),
            error: None,
        });
    };

    let list = hidden_command("wsl.exe")
        .args(["--list", "--verbose"])
        .output()
        .map_err(|e| AppError::Shell(format!("Could not run wsl.exe: {e}")))?;

    let version = if list.status.success() {
        hidden_command("wsl.exe")
            .arg("--version")
            .output()
            .ok()
            .map(|out| decode_output(&out.stdout))
            .and_then(|text| parse_version(&text))
    } else {
        None
    };

    if !list.status.success() {
        return Ok(WslStatusDto {
            cli_available: true,
            version,
            distros: Vec::new(),
            error: Some(failure_message(&list)),
        });
    }

    let distros = parse_distro_list(&decode_output(&list.stdout));
    Ok(WslStatusDto {
        cli_available: true,
        version,
        distros,
        error: None,
    })
}

/// Launching a shell inside a distro is what makes WSL mark it Running, so a
/// short-lived `true` is the honest "start" primitive (no fake daemon state).
pub fn start_distro(name: &str) -> AppResult<()> {
    validate_distro_name(name)?;
    let output = hidden_command("wsl.exe")
        .args(["--distribution", name.trim(), "--exec", "/bin/true"])
        .output()
        .map_err(|e| AppError::Shell(format!("Could not run wsl.exe: {e}")))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(AppError::Shell(failure_message(&output)))
    }
}

/// The PTY is a Windows console, so a WSL session is `wsl.exe -d <name>`.
/// Returns the program + args for `pty.rs`, which validates names the same way.
pub fn terminal_command(name: &str) -> AppResult<(String, Vec<String>)> {
    validate_distro_name(name)?;
    Ok((
        "wsl.exe".into(),
        vec!["--distribution".into(), name.trim().into()],
    ))
}

pub fn terminate_distro(name: &str) -> AppResult<()> {
    validate_distro_name(name)?;
    let output = hidden_command("wsl.exe")
        .args(["--terminate", name.trim()])
        .output()
        .map_err(|e| AppError::Shell(format!("Could not run wsl.exe: {e}")))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(AppError::Shell(failure_message(&output)))
    }
}

pub fn shutdown() -> AppResult<()> {
    let output = hidden_command("wsl.exe")
        .arg("--shutdown")
        .output()
        .map_err(|e| AppError::Shell(format!("Could not run wsl.exe: {e}")))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(AppError::Shell(failure_message(&output)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf16le_with_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "Ubuntu\r\n".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_output(&bytes), "Ubuntu\r\n");
    }

    #[test]
    fn decodes_utf16le_without_bom_and_plain_utf8() {
        let mut bytes = Vec::new();
        for unit in "WSL".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_output(&bytes), "WSL");
        assert_eq!(decode_output(b"WSL\r\n"), "WSL\r\n");
    }

    #[test]
    fn parses_localized_header_and_rows() {
        let text = "  NAME            STATE           VERSION\n\
                    * Ubuntu-22.04    Running         2\n\
                      Debian          Stopped         1\n\
                      My Dev Box      Running         2\n";
        let distros = parse_distro_list(text);
        assert_eq!(distros.len(), 3);
        assert_eq!(distros[0].name, "Ubuntu-22.04");
        assert_eq!(distros[0].state, "Running");
        assert_eq!(distros[0].version, Some(2));
        assert!(distros[0].is_default);
        assert_eq!(distros[1].state, "Stopped");
        assert_eq!(distros[2].name, "My Dev Box");
        assert!(!distros[2].is_default);
    }

    #[test]
    fn localized_header_is_ignored_without_matching_english() {
        let text = "  NOM             ÉTAT            VERSION\n\
                      Ubuntu          En cours        2\n";
        let distros = parse_distro_list(text);
        assert_eq!(distros.len(), 1);
        assert_eq!(distros[0].name, "Ubuntu");
        // A two-word localized state stays in its own column.
        assert_eq!(distros[0].state, "En cours");
    }

    #[test]
    fn parses_version_out_of_localized_output() {
        let text = "WSL Version: 2.3.26.0\r\nKernel Version: 5.15.153.1-2\r\n";
        assert_eq!(parse_version(text).as_deref(), Some("2.3.26.0"));
    }

    #[test]
    fn rejects_flag_like_distro_names() {
        assert!(validate_distro_name("--shutdown").is_err());
        assert!(validate_distro_name("").is_err());
        assert!(validate_distro_name("a;b").is_err());
        assert!(validate_distro_name("My Dev Box").is_ok());
        assert!(validate_distro_name("Ubuntu-22.04").is_ok());
    }
}
