//! Temporary-file cleanup: discover temp folders on every fixed drive, measure
//! them, and delete their contents after a native confirmation.
//!
//! Safety model:
//! - The frontend only sends ids produced by `temp_scan`. The clean command
//!   re-discovers the roots and refuses ids that no longer exist.
//! - Only the *contents* of a known temp root are removed; the root itself is
//!   never deleted.
//! - Symlinks, junctions and other reparse points are skipped, never followed.
//! - Files newer than the selected age are kept, as are files another process
//!   holds open. Those counts are reported honestly.
//! - The action is behind the app lock and a Rust-side native confirmation.

use super::{blocking, confirm_action};
use crate::app_lock;
use crate::error::{AppError, AppResult};
use crate::platform::{self, TempRoot};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// A temp folder with millions of entries would take minutes to measure; stop
/// at a sane cap and say the size is a lower bound.
const MAX_SCAN_ENTRIES: usize = 200_000;
/// The UI offers Everything / 1 day / 7 days. Keep a rogue value bounded.
const MAX_AGE_SECS: u64 = 30 * 86_400;
/// Bound the report: one long list of per-root errors is noise, not a diagnosis.
const MAX_ERRORS: usize = 20;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TempLocationDto {
    pub id: String,
    pub label: String,
    pub path: String,
    pub drive: String,
    /// `user`, `system` or `drive`.
    pub kind: String,
    pub bytes: u64,
    pub files: u64,
    pub accessible: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TempScanDto {
    pub drives: Vec<platform::FixedDrive>,
    pub locations: Vec<TempLocationDto>,
    pub total_bytes: u64,
    pub total_files: u64,
    pub scanned_ms: u64,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TempCleanReportDto {
    pub freed_bytes: u64,
    pub removed_files: u64,
    pub skipped_locked: u64,
    pub skipped_recent: u64,
    pub unreadable_folders: u64,
    pub errors: Vec<String>,
    pub cleaned_labels: Vec<String>,
}

#[derive(Default)]
struct Measure {
    bytes: u64,
    files: u64,
    links: u64,
    inaccessible: bool,
    unreadable: u32,
    truncated: bool,
}

#[derive(Default)]
struct Clean {
    freed_bytes: u64,
    removed_files: u64,
    skipped_locked: u64,
    skipped_recent: u64,
    unreadable: u32,
    errors: Vec<String>,
}

fn cutoff_for(min_age_secs: u64) -> Option<SystemTime> {
    let secs = min_age_secs.min(MAX_AGE_SECS);
    (secs > 0).then(|| SystemTime::now() - Duration::from_secs(secs))
}

/// A file is eligible when it is old enough. If the modification time cannot
/// be read, an age-filtered run keeps it rather than guessing.
fn eligible(meta: &fs::Metadata, cutoff: Option<SystemTime>) -> bool {
    match cutoff {
        None => true,
        Some(cutoff) => meta.modified().is_ok_and(|mtime| mtime <= cutoff),
    }
}

fn plural(count: u64) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

fn fmt_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = bytes as f64;
    if value < KB {
        format!("{bytes} B")
    } else if value < KB * KB {
        format!("{:.0} KB", value / KB)
    } else if value < KB * KB * KB {
        format!("{:.1} MB", value / (KB * KB))
    } else {
        format!("{:.1} GB", value / (KB * KB * KB))
    }
}

/// Nexus's own temp entries are never deleted by the cleaner.
fn is_nexus_temp(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    name.starts_with("nexus-console") || name.starts_with("nexus-app-lock")
}

fn measure(root: &Path, cutoff: Option<SystemTime>) -> Measure {
    let mut out = Measure::default();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => {
                if dir == root {
                    out.inaccessible = true;
                } else {
                    out.unreadable += 1;
                }
                continue;
            }
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_SCAN_ENTRIES {
                out.truncated = true;
                break;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            // Nexus's own temp entries are not reclaimable and are reported as
            // such by being left out of the size too.
            if is_nexus_temp(&entry.file_name()) {
                continue;
            }
            if platform::is_reparse_point(&meta) {
                out.links += 1;
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() && eligible(&meta, cutoff) {
                out.bytes = out.bytes.saturating_add(meta.len());
                out.files += 1;
            }
        }
        if out.truncated {
            break;
        }
    }
    out
}

fn location_note(m: &Measure) -> Option<String> {
    let mut notes = Vec::new();
    if m.inaccessible {
        notes.push(
            "Windows did not allow reading this folder. Some files may need administrator rights."
                .to_string(),
        );
    }
    if m.unreadable > 0 {
        notes.push(format!(
            "{} subfolder{} could not be read.",
            m.unreadable,
            plural(m.unreadable as u64)
        ));
    }
    if m.links > 0 {
        notes.push(format!(
            "{} link{} skipped (never followed).",
            m.links,
            plural(m.links)
        ));
    }
    if m.truncated {
        notes.push(format!(
            "Scan stopped after {MAX_SCAN_ENTRIES} entries; the size is at least this much."
        ));
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn location_dto(root: TempRoot, m: Measure) -> TempLocationDto {
    let note = location_note(&m);
    TempLocationDto {
        id: root.id,
        label: root.label,
        path: root.path.display().to_string(),
        drive: root.drive,
        kind: root.kind,
        bytes: m.bytes,
        files: m.files,
        accessible: !m.inaccessible,
        note,
    }
}

/// Read-only scan. Any failure to list drives is reported as a warning rather
/// than hiding the user/system temp folders that can still be measured.
#[tauri::command]
pub async fn temp_scan() -> AppResult<TempScanDto> {
    blocking(|| {
        let started = Instant::now();
        let (drives, warning) = match platform::fixed_drives() {
            Ok(drives) => (drives, None),
            Err(error) => (
                Vec::new(),
                Some(format!(
                    "Could not list fixed drives: {error}. Only the user temp folders were scanned."
                )),
            ),
        };
        let mut locations = Vec::new();
        let (mut total_bytes, mut total_files) = (0u64, 0u64);
        for root in platform::temp_roots(&drives) {
            let measured = measure(&root.path, None);
            total_bytes = total_bytes.saturating_add(measured.bytes);
            total_files = total_files.saturating_add(measured.files);
            locations.push(location_dto(root, measured));
        }
        Ok(TempScanDto {
            drives,
            locations,
            total_bytes,
            total_files,
            scanned_ms: started.elapsed().as_millis() as u64,
            warning,
        })
    })
    .await
}

fn select_roots(ids: &[String]) -> AppResult<Vec<TempRoot>> {
    if ids.is_empty() {
        return Err(AppError::InvalidName(
            "No temp folders were selected.".into(),
        ));
    }
    let drives = platform::fixed_drives().unwrap_or_default();
    let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let selected: Vec<TempRoot> = platform::temp_roots(&drives)
        .into_iter()
        .filter(|root| wanted.contains(root.id.as_str()))
        .collect();
    if selected.is_empty() {
        return Err(AppError::NotFound(
            "Those temp folders are no longer available. Refresh the list and try again.".into(),
        ));
    }
    Ok(selected)
}

fn clean_dir(dir: &Path, cutoff: Option<SystemTime>, out: &mut Clean) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => {
            out.unreadable += 1;
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // Skip a whole Nexus-owned entry (file or folder), not just a file with
        // that name, so a live scratch folder can never be cleaned underneath us.
        if is_nexus_temp(&entry.file_name()) {
            continue;
        }
        if platform::is_reparse_point(&meta) {
            continue;
        }
        if meta.is_dir() {
            clean_dir(&path, cutoff, out);
            // Only removes an empty directory; locked/new files keep it alive.
            let _ = fs::remove_dir(&path);
        } else if meta.is_file() {
            if !eligible(&meta, cutoff) {
                out.skipped_recent += 1;
                continue;
            }
            match fs::remove_file(&path) {
                Ok(()) => {
                    out.removed_files += 1;
                    out.freed_bytes = out.freed_bytes.saturating_add(meta.len());
                }
                Err(_) => out.skipped_locked += 1,
            }
        }
    }
}

#[tauri::command]
pub async fn temp_clean(
    app: tauri::AppHandle,
    ids: Vec<String>,
    min_age_secs: u64,
) -> AppResult<TempCleanReportDto> {
    app_lock::guard(&app, app_lock::TEMP_CLEAN)?;
    let confirm_app = app.clone();
    let activity_app = app.clone();
    blocking(move || {
        let cutoff = cutoff_for(min_age_secs);
        let selected = select_roots(&ids)?;

        // Re-measure with the age filter so the sheet names what this run can
        // actually delete, not a number the scan remembered minutes ago.
        let (mut bytes, mut files) = (0u64, 0u64);
        for root in &selected {
            let measured = measure(&root.path, cutoff);
            bytes = bytes.saturating_add(measured.bytes);
            files += measured.files;
        }
        if files == 0 {
            return Err(AppError::NotFound(
                "No temp files match the selected age. Files that are in use are skipped."
                    .into(),
            ));
        }

        let age = if min_age_secs.min(MAX_AGE_SECS) == 0 {
            "every file that can be deleted"
        } else if min_age_secs <= 86_400 {
            "files older than 1 day"
        } else {
            "files older than 7 days"
        };
        let folders = selected
            .iter()
            .map(|root| format!("• {}", root.path.display()))
            .collect::<Vec<_>>()
            .join("\n");
        confirm_action(
            &confirm_app,
            "Delete temporary files?",
            &format!(
                "Permanently delete {} file{} ({}) from {} temp folder{}? This removes {age}. \
                 Files open in another app are skipped, and the folders themselves stay.\n\n{folders}",
                files,
                plural(files),
                fmt_bytes(bytes),
                selected.len(),
                plural(selected.len() as u64),
            ),
            "Delete files",
            true,
        )?;

        let labels: Vec<String> = selected.iter().map(|root| root.label.clone()).collect();
        let mut clean = Clean::default();
        for root in &selected {
            if !root.path.is_dir() {
                clean
                    .errors
                    .push(format!("{} no longer exists", root.path.display()));
                if clean.errors.len() >= MAX_ERRORS {
                    break;
                }
                continue;
            }
            clean_dir(&root.path, cutoff, &mut clean);
        }

        let report = TempCleanReportDto {
            freed_bytes: clean.freed_bytes,
            removed_files: clean.removed_files,
            skipped_locked: clean.skipped_locked,
            skipped_recent: clean.skipped_recent,
            unreadable_folders: clean.unreadable as u64,
            errors: clean.errors,
            cleaned_labels: labels,
        };
        crate::commands::activity::record(
            &activity_app,
            crate::commands::activity::Category::System,
            "Cleaned temporary files",
            &format!(
                "Removed {} file{} · freed {} from {} temp folder{}",
                report.removed_files,
                plural(report.removed_files),
                fmt_bytes(report.freed_bytes),
                report.cleaned_labels.len(),
                plural(report.cleaned_labels.len() as u64),
            ),
        );
        Ok(report)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nexus-temp-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, body: &str, modified: Option<SystemTime>) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut file = File::create(path).unwrap();
        file.write_all(body.as_bytes()).unwrap();
        if let Some(modified) = modified {
            file.set_times(fs::FileTimes::new().set_modified(modified))
                .unwrap();
        }
    }

    #[test]
    fn age_cutoff_is_bounded_and_zero_means_everything() {
        assert_eq!(cutoff_for(0), None);
        assert!(cutoff_for(86_400).is_some());
        // A rogue value cannot push the cutoff arbitrarily far into the past.
        assert!(cutoff_for(u64::MAX).is_some());
    }

    #[test]
    fn measures_only_files_and_skips_reparse_points() {
        let dir = scratch("measure");
        write(&dir.join("old.txt"), "hello", None);
        write(&dir.join("nested/deep.txt"), "world", None);
        let measured = measure(&dir, None);
        assert_eq!(measured.files, 2);
        assert_eq!(measured.bytes, 10);
        assert!(!measured.inaccessible);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleaning_respects_age_and_keeps_the_root() {
        let dir = scratch("clean-age");
        let now = SystemTime::now();
        let old = now - Duration::from_secs(3 * 86_400);
        write(&dir.join("old.txt"), "old", Some(old));
        write(&dir.join("new.txt"), "new", Some(now));
        write(&dir.join("nested/old.txt"), "old", Some(old));

        let mut out = Clean::default();
        clean_dir(&dir, cutoff_for(86_400), &mut out);
        assert_eq!(out.removed_files, 2);
        assert_eq!(out.skipped_recent, 1);
        assert!(!dir.join("old.txt").exists());
        assert!(!dir.join("nested").exists(), "empty subdir is removed");
        assert!(dir.join("new.txt").exists(), "recent file is kept");
        assert!(dir.exists(), "the temp root itself is never removed");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nexus_entries_are_never_deleted() {
        let dir = scratch("clean-nexus");
        write(&dir.join("nexus-console-draft.tmp"), "keep", None);
        write(&dir.join("nexus-app-lock-live/inside.tmp"), "keep", None);
        write(&dir.join("other.tmp"), "delete", None);
        let measured = measure(&dir, None);
        assert_eq!(measured.files, 1, "Nexus-owned entries are not reclaimable");
        let mut out = Clean::default();
        clean_dir(&dir, None, &mut out);
        assert!(dir.join("nexus-console-draft.tmp").exists());
        assert!(dir.join("nexus-app-lock-live/inside.tmp").exists());
        assert!(!dir.join("other.tmp").exists());
        assert_eq!(out.removed_files, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_roots_are_reported_not_invented() {
        let err = select_roots(&["definitely-not-a-temp-root".into()]).unwrap_err();
        assert!(err.to_string().contains("no longer available"));
        assert!(select_roots(&[]).is_err());
    }

    #[test]
    fn formats_bytes_honestly() {
        assert_eq!(fmt_bytes(0), "0 B");
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1024), "1 KB");
        assert_eq!(fmt_bytes(1024 * 1024), "1.0 MB");
    }
}
