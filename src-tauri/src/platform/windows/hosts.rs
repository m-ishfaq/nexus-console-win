//! The Windows hosts file: read, parse, back up, write.
//!
//! `C:\Windows\System32\drivers\etc\hosts` is owned by Administrators, so a
//! write usually needs one UAC prompt. The order is always the same:
//!
//! 1. copy the current file into the app data folder (a backup the *user* owns),
//! 2. write the new text to a temp file,
//! 3. copy that temp file over the hosts file — elevated only if Windows refused
//!    the plain copy,
//! 4. re-read and compare, so "saved" is never claimed on a refused write.
//!
//! The original encoding is preserved on the way out: a UTF-8 hosts file stays
//! UTF-8, a UTF-16 one stays UTF-16, and a legacy ANSI file is re-encoded
//! byte-for-byte from the latin-1 view it was parsed as.

use super::elevate;
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Refuse anything absurd instead of handing it to an elevated copy.
const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8 {
        bom: bool,
    },
    Utf16Le,
    Utf16Be,
    /// Not valid UTF-8 — read as latin-1, which round-trips every byte.
    Latin1,
}

impl Encoding {
    fn label(self) -> &'static str {
        match self {
            Self::Utf8 { bom: true } => "utf-8-bom",
            Self::Utf8 { bom: false } => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Latin1 => "latin-1",
        }
    }
}

/// One active mapping line. Comment lines and blank lines never become entries —
/// the editor shows the raw text, the list is only a readable summary.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostsEntry {
    /// 1-based line number in the file.
    pub line: usize,
    pub ip: String,
    pub hostnames: Vec<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostsFileDto {
    pub path: String,
    pub content: String,
    pub encoding: String,
    pub entries: Vec<HostsEntry>,
    /// False when this build cannot rewrite the file safely (see `encode`).
    pub writable: bool,
    /// Why it is read-only, when it is.
    pub read_only_reason: Option<String>,
}

fn system_root() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()))
}

pub fn hosts_path() -> PathBuf {
    system_root().join(r"System32\drivers\etc\hosts")
}

/// A single address token: hex digits plus `.`/`:`/`%`/`-`, and at least one
/// digit. That separates an IPv4/IPv6 literal from a hostname, which always
/// contains a letter outside `a–f` or no digit at all.
fn looks_like_ip(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 64
        && token
            .chars()
            .all(|c| c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '%' | '-'))
        && token.contains(['.', ':'])
        && token.chars().any(|c| c.is_ascii_digit())
}

pub fn parse(text: &str) -> Vec<HostsEntry> {
    let mut entries = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        let (body, comment) = match line.split_once('#') {
            Some((body, comment)) => (body, Some(comment.trim())),
            None => (line, None),
        };
        let mut tokens = body.split_whitespace();
        let Some(ip) = tokens.next() else {
            continue;
        };
        if !looks_like_ip(ip) {
            continue;
        }
        let hostnames: Vec<String> = tokens.map(str::to_string).collect();
        if hostnames.is_empty() {
            continue;
        }
        entries.push(HostsEntry {
            line: index + 1,
            ip: ip.to_string(),
            hostnames,
            comment: comment.filter(|c| !c.is_empty()).map(str::to_string),
        });
    }
    entries
}

fn decode(bytes: &[u8]) -> (String, Encoding) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        if let Ok(text) = std::str::from_utf8(&bytes[3..]) {
            return (text.to_string(), Encoding::Utf8 { bom: true });
        }
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        return (String::from_utf16_lossy(&units), Encoding::Utf16Le);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_be_bytes(pair))
            .collect();
        return (String::from_utf16_lossy(&units), Encoding::Utf16Be);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), Encoding::Utf8 { bom: false }),
        Err(_) => (bytes.iter().map(|b| *b as char).collect(), Encoding::Latin1),
    }
}

/// Inverse of `decode`. Fails rather than silently rewriting bytes when a
/// character cannot exist in the file's original encoding.
fn encode(text: &str, encoding: Encoding) -> AppResult<Vec<u8>> {
    match encoding {
        Encoding::Utf8 { bom } => {
            let mut out = Vec::with_capacity(text.len() + 3);
            if bom {
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            }
            out.extend_from_slice(text.as_bytes());
            Ok(out)
        }
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            if encoding == Encoding::Utf16Le {
                out.extend_from_slice(&[0xFF, 0xFE]);
            } else {
                out.extend_from_slice(&[0xFE, 0xFF]);
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&match encoding {
                    Encoding::Utf16Le => unit.to_le_bytes(),
                    _ => unit.to_be_bytes(),
                });
            }
            Ok(out)
        }
        Encoding::Latin1 => text
            .chars()
            .map(|c| {
                u8::try_from(u32::from(c)).map_err(|_| {
                    AppError::Unsupported(format!(
                        "“{c}” does not exist in this file's ANSI encoding — the file is read-only here"
                    ))
                })
            })
            .collect(),
    }
}

pub fn read() -> AppResult<HostsFileDto> {
    let path = hosts_path();
    let bytes = std::fs::read(&path)
        .map_err(|e| AppError::Io(format!("cannot read {}: {e}", path.display())))?;
    let (content, encoding) = decode(&bytes);
    // Only an ANSI file with a character above U+00FF cannot be written back;
    // every other encoding round-trips. The save itself re-checks.
    let blocked = format!("this file is {}", encoding.label());
    let writable = match encoding {
        Encoding::Latin1 => content.chars().all(|c| u32::from(c) <= 0xFF),
        _ => true,
    };
    Ok(HostsFileDto {
        path: path.display().to_string(),
        entries: parse(&content),
        content,
        encoding: encoding.label().to_string(),
        writable,
        read_only_reason: (!writable)
            .then(|| format!("{blocked} and holds characters that encoding cannot represent")),
    })
}

/// Path of the backup written for the current content. Kept per-timestamp so
/// repeated edits never overwrite an earlier copy.
fn backup(current: &[u8], dir: &Path) -> AppResult<PathBuf> {
    std::fs::create_dir_all(dir)
        .map_err(|e| AppError::Io(format!("cannot create {}: {e}", dir.display())))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("hosts-backup-{stamp}"));
    std::fs::write(&path, current)
        .map_err(|e| AppError::Io(format!("cannot write backup {}: {e}", path.display())))?;
    Ok(path)
}

/// PowerShell single-quoted literal. The elevated script has no other input.
fn ps_quote(path: &Path) -> AppResult<String> {
    let text = path.display().to_string();
    if text.contains('\'') {
        return Err(AppError::InvalidName(format!(
            "path cannot contain a quote: {text}"
        )));
    }
    Ok(format!("'{text}'"))
}

/// Save `content`. Returns the backup path so the UI can tell the user where the
/// previous version went.
pub fn write(content: &str, backup_dir: &Path) -> AppResult<String> {
    if content.len() > MAX_BYTES {
        return Err(AppError::InvalidName(format!(
            "hosts file would be {} bytes — the limit is {MAX_BYTES}",
            content.len()
        )));
    }
    let path = hosts_path();
    let current = std::fs::read(&path)
        .map_err(|e| AppError::Io(format!("cannot read {}: {e}", path.display())))?;
    let (_, encoding) = decode(&current);

    // Windows needs CRLF; a stray bare LF is normalised rather than rejected.
    let normalised = content.replace("\r\n", "\n").replace('\n', "\r\n");
    let bytes = encode(&normalised, encoding)?;

    if bytes == current {
        return Ok("unchanged".into());
    }

    let backup_path = backup(&current, backup_dir)?;

    // Stage the new text next to the binary rather than in %TEMP%: an elevated
    // copy reads it, and a user-writable temp file is a needless trust hop.
    let staged = backup_dir.join(format!(
        "hosts-pending-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    std::fs::write(&staged, &bytes)
        .map_err(|e| AppError::Io(format!("cannot stage {}: {e}", staged.display())))?;

    // Straight copy first — works when Nexus itself is already elevated.
    let direct = std::fs::copy(&staged, &path).is_ok();
    if !direct {
        let script = format!(
            "Copy-Item -LiteralPath {} -Destination {} -Force; exit $LASTEXITCODE",
            ps_quote(&staged)?,
            ps_quote(&path)?
        );
        elevate::run_script(&script)?;
    }
    let _ = std::fs::remove_file(&staged);

    // "Saved" is only true if the file on disk actually matches.
    let after = std::fs::read(&path)
        .map_err(|e| AppError::Io(format!("cannot re-read {}: {e}", path.display())))?;
    if after != bytes {
        return Err(AppError::Forbidden(
            "Windows rejected the write — the hosts file is unchanged".into(),
        ));
    }
    Ok(backup_path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mappings_and_ignores_noise() {
        let text = "\
# Copyright (c) 1993-2009 Microsoft Corp.\r
\r
127.0.0.1       localhost\r
::1             localhost\r
10.0.0.5  api.local api  # staging box\r
# 1.2.3.4 disabled.example\r
not-an-ip      example.com\r
";
        let entries = parse(text);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].line, 3);
        assert_eq!(entries[0].ip, "127.0.0.1");
        assert_eq!(entries[0].hostnames, vec!["localhost"]);
        assert_eq!(entries[1].ip, "::1");
        assert_eq!(entries[2].ip, "10.0.0.5");
        assert_eq!(entries[2].hostnames, vec!["api.local", "api"]);
        assert_eq!(entries[2].comment.as_deref(), Some("staging box"));
    }

    #[test]
    fn an_ip_without_a_hostname_is_not_an_entry() {
        assert!(parse("127.0.0.1\n10.0.0.1 # only a comment\n").is_empty());
    }

    #[test]
    fn round_trips_every_encoding_it_reads() {
        let text = "127.0.0.1 localhost\r\n";
        for encoding in [
            Encoding::Utf8 { bom: false },
            Encoding::Utf8 { bom: true },
            Encoding::Utf16Le,
            Encoding::Utf16Be,
        ] {
            let bytes = encode(text, encoding).unwrap();
            let (decoded, detected) = decode(&bytes);
            assert_eq!(decoded, text, "{encoding:?}");
            assert_eq!(detected, encoding, "{encoding:?}");
        }
    }

    #[test]
    fn an_ansi_file_round_trips_its_non_ascii_bytes() {
        // Pure-ASCII bytes are valid UTF-8, so only a high byte makes the file
        // distinguishable as ANSI — and that is exactly the case that matters.
        let text = "127.0.0.1 café.local\r\n";
        let bytes = encode(text, Encoding::Latin1).unwrap();
        let (decoded, detected) = decode(&bytes);
        assert_eq!(decoded, text);
        assert_eq!(detected, Encoding::Latin1);
        assert_eq!(encode(&decoded, detected).unwrap(), bytes);
    }

    #[test]
    fn an_ansi_file_rejects_characters_it_cannot_hold() {
        assert!(encode("café", Encoding::Latin1).is_ok());
        assert!(matches!(
            encode("naïve ✓", Encoding::Latin1),
            Err(AppError::Unsupported(_))
        ));
    }

    #[test]
    fn decode_marks_invalid_utf8_as_latin1() {
        let (text, encoding) = decode(&[0x63, 0x61, 0x66, 0xE9]); // "café" in ANSI
        assert_eq!(text, "café");
        assert_eq!(encoding, Encoding::Latin1);
    }

    #[test]
    fn quoting_refuses_a_path_with_a_quote() {
        assert!(ps_quote(Path::new(r"C:\a'b")).is_err());
        assert_eq!(
            ps_quote(Path::new(r"C:\Windows\hosts")).unwrap(),
            r"'C:\Windows\hosts'"
        );
    }

    #[test]
    fn recognises_the_real_hosts_path() {
        assert!(hosts_path().ends_with(r"System32\drivers\etc\hosts"));
    }

    /// Reads this machine's actual hosts file. Read-only. Ignored in CI.
    #[test]
    #[ignore]
    fn reads_the_real_hosts_file() {
        let file = read().unwrap();
        println!(
            "{} ({}, writable: {}) — {} active mappings",
            file.path,
            file.encoding,
            file.writable,
            file.entries.len()
        );
        for entry in file.entries.iter().take(6) {
            println!(
                "  line {}: {} -> {:?}",
                entry.line, entry.ip, entry.hostnames
            );
        }
        assert!(file.path.to_lowercase().ends_with("hosts"));
    }
}
