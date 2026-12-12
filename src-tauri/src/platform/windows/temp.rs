//! Fixed-drive and temporary-folder discovery for the Temp files page.
//!
//! This module only *finds* roots. Measuring and deleting happen in
//! `commands/temp.rs`, where every path is re-checked against this list; the
//! frontend never supplies a path, only an id.

use super::ps;
use crate::error::AppResult;
use crate::platform::{FixedDrive, TempRoot};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// `DriveType=3` keeps fixed local disks and excludes removable/network drives.
/// One hidden, fixed PowerShell call; nothing here is interpolated from the UI.
const DRIVES_SCRIPT: &str = "\
$rows = @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' -ErrorAction SilentlyContinue | \
  ForEach-Object { [pscustomobject]@{ \
    letter = $_.DeviceID; \
    label = [string]$_.VolumeName; \
    total = [uint64]$_.Size; \
    free = [uint64]$_.FreeSpace \
  } })\n\
ConvertTo-Json -InputObject $rows -Compress -Depth 3";

/// `C:` / `c` / `C:\` → `C:`. Anything else is not a drive letter.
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

fn parse_drives(value: &serde_json::Value) -> Vec<FixedDrive> {
    let mut drives: Vec<FixedDrive> = ps::as_array(value.clone())
        .into_iter()
        .filter_map(|row| {
            let letter = normalize_letter(row.get("letter")?.as_str()?)?;
            Some(FixedDrive {
                letter,
                label: row
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                total_bytes: number(row.get("total")),
                free_bytes: number(row.get("free")),
            })
        })
        .collect();
    drives.sort_by(|a, b| a.letter.cmp(&b.letter));
    drives.dedup_by(|a, b| a.letter == b.letter);
    drives
}

pub fn fixed_drives() -> AppResult<Vec<FixedDrive>> {
    let raw = ps::run_json(DRIVES_SCRIPT)?;
    Ok(parse_drives(&raw))
}

/// `C:\Users\me\AppData\Local\Temp` → `C:`.
fn drive_of(path: &Path) -> String {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        format!("{}:", (bytes[0] as char).to_ascii_uppercase())
    } else {
        String::new()
    }
}

fn add_root(
    roots: &mut Vec<TempRoot>,
    seen: &mut HashSet<String>,
    id: String,
    label: String,
    path: PathBuf,
    kind: &str,
) {
    if !path.is_dir() {
        return;
    }
    let key = path
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase();
    if key.is_empty() || !seen.insert(key) {
        return;
    }
    roots.push(TempRoot {
        id,
        label,
        drive: drive_of(&path),
        path,
        kind: kind.to_string(),
    });
}

/// The temp folders Windows and common dev setups actually use:
/// `%TEMP%`, `%LOCALAPPDATA%\Temp`, `%SystemRoot%\Temp`, and `Temp` / `tmp` at
/// the root of every fixed drive. Missing folders are skipped, and aliases of
/// the same path are de-duplicated case-insensitively.
pub fn temp_roots(drives: &[FixedDrive]) -> Vec<TempRoot> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    add_root(
        &mut roots,
        &mut seen,
        "user-temp".into(),
        "Your temp folder".into(),
        std::env::temp_dir(),
        "user",
    );
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        add_root(
            &mut roots,
            &mut seen,
            "local-temp".into(),
            "Local app temp".into(),
            PathBuf::from(local).join("Temp"),
            "user",
        );
    }
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        add_root(
            &mut roots,
            &mut seen,
            "system-temp".into(),
            "Windows temp".into(),
            PathBuf::from(system_root).join("Temp"),
            "system",
        );
    }

    let mut letters: Vec<String> = drives.iter().map(|d| d.letter.clone()).collect();
    if letters.is_empty() {
        // PowerShell could not enumerate drives (or reported none): still try
        // the system drive's own Temp/tmp folders.
        let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        if let Some(letter) = normalize_letter(&system_drive) {
            letters.push(letter);
        }
    }
    for letter in letters {
        let root = PathBuf::from(format!("{letter}\\"));
        let stem = letter.trim_end_matches(':').to_string();
        for folder in ["Temp", "tmp"] {
            add_root(
                &mut roots,
                &mut seen,
                format!("drive-{stem}-{folder}"),
                format!("{folder} on {letter}"),
                root.join(folder),
                "drive",
            );
        }
    }

    roots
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
    fn parses_and_sorts_fixed_drives() {
        let raw = serde_json::json!([
            { "letter": "d:", "label": "Data", "total": 2_000, "free": 500 },
            { "letter": "C:", "label": null, "total": "1000", "free": "250" },
            { "letter": "junk", "total": 1, "free": 1 }
        ]);
        let drives = parse_drives(&raw);
        assert_eq!(drives.len(), 2);
        assert_eq!(drives[0].letter, "C:");
        assert_eq!(drives[0].label, "");
        assert_eq!(drives[0].total_bytes, 1000);
        assert_eq!(drives[0].free_bytes, 250);
        assert_eq!(drives[1].letter, "D:");
        assert_eq!(drives[1].label, "Data");
    }

    #[test]
    fn empty_drive_report_is_empty_not_an_error() {
        assert!(parse_drives(&serde_json::Value::Null).is_empty());
        assert!(parse_drives(&serde_json::json!([])).is_empty());
    }

    #[test]
    fn extracts_the_drive_from_a_path() {
        assert_eq!(drive_of(Path::new(r"C:\Users\me\AppData\Local\Temp")), "C:");
        assert_eq!(drive_of(Path::new(r"d:\temp")), "D:");
        assert_eq!(drive_of(Path::new(r"\\server\share\temp")), "");
    }
}
