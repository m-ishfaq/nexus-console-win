//! Logical drives + shell hand-off for the Files page.
//!
//! Browsing itself is plain `std::fs` (see `commands/files.rs`); this module
//! owns the parts Windows does differently: enumerating every attached drive
//! and asking Explorer to reveal or open a path.

use super::ps;
use crate::error::{AppError, AppResult};
use crate::platform::LogicalDrive;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Every logical disk, including removable, network and optical drives. The
/// page shows them all so "attached" means attached, not only fixed disks.
const DRIVES_SCRIPT: &str = "\
$rows = @(Get-CimInstance Win32_LogicalDisk -ErrorAction SilentlyContinue | \
  ForEach-Object { [pscustomobject]@{ \
    letter = $_.DeviceID; \
    label = [string]$_.VolumeName; \
    type = [int]$_.DriveType; \
    fs = [string]$_.FileSystem; \
    total = [uint64]$_.Size; \
    free = [uint64]$_.FreeSpace; \
    ready = [bool]($null -ne $_.Size) \
  } })\n\
ConvertTo-Json -InputObject $rows -Compress -Depth 3";

fn normalize_letter(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches(['\\', '/']);
    let letter = trimmed.strip_suffix(':').unwrap_or(trimmed);
    let mut chars = letter.chars();
    let ch = chars.next()?;
    (chars.next().is_none() && ch.is_ascii_alphabetic())
        .then(|| format!("{}:", ch.to_ascii_uppercase()))
}

fn number(value: Option<&serde_json::Value>) -> u64 {
    value
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
        .unwrap_or(0)
}

fn drive_type_label(value: i64) -> &'static str {
    match value {
        2 => "removable",
        3 => "fixed",
        4 => "network",
        5 => "cdrom",
        6 => "ramdisk",
        _ => "unknown",
    }
}

fn parse_drives(value: &serde_json::Value) -> Vec<LogicalDrive> {
    let mut drives: Vec<LogicalDrive> = ps::as_array(value.clone())
        .into_iter()
        .filter_map(|row| {
            let letter = normalize_letter(row.get("letter")?.as_str()?)?;
            Some(LogicalDrive {
                letter,
                label: row
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                drive_type: drive_type_label(row.get("type").and_then(|v| v.as_i64()).unwrap_or(0))
                    .to_string(),
                file_system: row
                    .get("fs")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                total_bytes: number(row.get("total")),
                free_bytes: number(row.get("free")),
                // Older PowerShell builds may omit the field; a missing size is
                // the only reliable "no media" signal.
                ready: row
                    .get("ready")
                    .and_then(|v| v.as_bool())
                    .unwrap_or_else(|| row.get("total").is_some_and(|v| !v.is_null())),
            })
        })
        .collect();
    drives.sort_by(|a, b| a.letter.cmp(&b.letter));
    drives.dedup_by(|a, b| a.letter == b.letter);
    drives
}

pub fn logical_drives() -> AppResult<Vec<LogicalDrive>> {
    let raw = ps::run_json(DRIVES_SCRIPT)?;
    Ok(parse_drives(&raw))
}

/// Explorer needs the path as one argument; quotes are not possible in a
/// Windows file name, so a plain `format!` cannot break the selection switch.
fn explorer_target(path: &Path) -> PathBuf {
    path.to_path_buf()
}

pub fn reveal(path: &Path) -> AppResult<()> {
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "{} no longer exists.",
            path.display()
        )));
    }
    Command::new("explorer")
        .arg(format!("/select,{}", explorer_target(path).display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::Shell(format!("could not open Explorer: {e}")))
}

/// Start an interactive PowerShell in `path`. Unlike every background probe,
/// this one must keep its console window: hiding it would make the button do
/// nothing the user can see.
pub fn open_terminal(path: &Path) -> AppResult<()> {
    Command::new("powershell.exe")
        .arg("-NoExit")
        .current_dir(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::Shell(format!("could not open PowerShell: {e}")))
}

pub fn open(path: &Path) -> AppResult<()> {
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "{} no longer exists.",
            path.display()
        )));
    }
    Command::new("explorer")
        .arg(explorer_target(path))
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::Shell(format!("could not open Explorer: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_drive_letters() {
        assert_eq!(normalize_letter("C:"), Some("C:".into()));
        assert_eq!(normalize_letter("d"), Some("D:".into()));
        assert_eq!(normalize_letter(r"E:\"), Some("E:".into()));
        for bad in ["", "CC", "1", "C::", r"\\server\share"] {
            assert_eq!(normalize_letter(bad), None, "{bad}");
        }
    }

    #[test]
    fn parses_all_drive_types_and_sorts_them() {
        let raw = serde_json::json!([
            { "letter": "d:", "label": "Data", "type": 3, "fs": "NTFS", "total": 2_000, "free": 500, "ready": true },
            { "letter": "E:", "label": "USB", "type": 2, "fs": "FAT32", "total": "1000", "free": "250", "ready": true },
            { "letter": "F:", "label": "", "type": 5, "fs": "", "total": 0, "free": 0, "ready": false },
            { "letter": "Z:", "label": "Share", "type": 4, "fs": "NTFS", "total": 10, "free": 5, "ready": true },
            { "letter": "junk", "type": 3 }
        ]);
        let drives = parse_drives(&raw);
        assert_eq!(drives.len(), 4);
        assert_eq!(drives[0].letter, "D:");
        assert_eq!(drives[0].drive_type, "fixed");
        assert_eq!(drives[1].letter, "E:");
        assert_eq!(drives[1].drive_type, "removable");
        assert_eq!(drives[2].letter, "F:");
        assert_eq!(drives[2].drive_type, "cdrom");
        assert!(!drives[2].ready);
        assert_eq!(drives[3].letter, "Z:");
        assert_eq!(drives[3].drive_type, "network");
    }

    #[test]
    fn empty_drive_report_is_empty_not_an_error() {
        assert!(parse_drives(&serde_json::Value::Null).is_empty());
        assert!(parse_drives(&serde_json::json!([])).is_empty());
    }
}
