//! Persistent project logs: where a project's run output is written, plus the
//! two actions the Output panel offers (reveal the file, export a copy).
//!
//! The file name is derived from the project folder — basename plus a short
//! stable hash of the full path — so two checkouts with the same folder name
//! never share a log, and nothing from the path can escape the logs directory.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};

const LOGS_DIR: &str = "logs";

/// FNV-1a over the full path. Stable across runs (unlike `DefaultHasher`).
fn path_hash(path: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in path.to_lowercase().bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// A last path segment that is just a drive root (`C:`), not a folder name.
fn is_drive_root(segment: &str) -> bool {
    let bytes = segment.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// `<safe-basename>-<hash>.log`. Only ASCII letters, digits, dot, dash and
/// underscore survive in the basename; everything else becomes `-`.
///
/// Splits on both separators, so a Windows path is named the same when this
/// runs on macOS (and vice versa) instead of the whole path becoming the name.
pub fn log_file_name(folder: &str) -> String {
    let base = folder
        .rsplit(['/', '\\'])
        .find(|segment| !segment.is_empty() && !is_drive_root(segment))
        .unwrap_or("project");
    let mut safe: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    safe = safe.trim_matches(['-', '.']).to_string();
    if safe.is_empty() {
        safe = "project".into();
    }
    let safe: String = safe.chars().take(60).collect();
    format!("{safe}-{:08x}.log", path_hash(folder))
}

fn logs_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(LOGS_DIR))
        .map_err(|e| AppError::Io(format!("no app data folder: {e}")))
}

pub fn log_path(app: &AppHandle, folder: &str) -> AppResult<PathBuf> {
    Ok(logs_dir(app)?.join(log_file_name(folder)))
}

/// The log file for this project, checked to be inside the logs directory.
fn existing_log(app: &AppHandle, folder: &str) -> AppResult<PathBuf> {
    let path = log_path(app, folder)?;
    if !path.is_file() {
        return Err(AppError::NotFound(
            "This project has not written a log yet — start it once.".into(),
        ));
    }
    Ok(path)
}

/// Open the logs folder with the project's log selected. The path is computed
/// here from the project folder, never supplied by the UI.
#[tauri::command]
pub async fn project_log_reveal(app: AppHandle, path: String) -> AppResult<()> {
    let log = existing_log(&app, &path)?;
    #[cfg(windows)]
    {
        crate::commands::hidden_command("explorer")
            .arg(format!("/select,{}", log.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| AppError::Shell(format!("could not open Explorer: {e}")))
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(&log)
            .spawn()
            .map(|_| ())
            .map_err(|e| AppError::Shell(format!("could not open Finder: {e}")))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = log;
        Err(AppError::Unsupported(
            "revealing a log file is only wired up on Windows and macOS".into(),
        ))
    }
}

/// Copy the project's log to a file the user picks. `Ok(None)` means the save
/// dialog was cancelled — not an error.
#[tauri::command]
pub async fn project_log_export(app: AppHandle, path: String) -> AppResult<Option<String>> {
    let log = existing_log(&app, &path)?;
    let default_name = log_file_name(&path);
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Export project log")
            .set_file_name(&default_name)
            .add_filter("Log", &["log", "txt"])
            .blocking_save_file()
            .and_then(|file| file.into_path().ok());
        let Some(target) = picked else {
            return Ok(None);
        };
        std::fs::copy(&log, &target).map_err(|e| {
            AppError::Io(format!("could not write {}: {e}", target.to_string_lossy()))
        })?;
        Ok(Some(target.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| AppError::Shell(format!("export task failed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_names_are_safe_stable_and_unique_per_path() {
        let name = log_file_name(r"C:\Users\me\My Projects\shop");
        assert!(name.starts_with("shop-"), "{name}");
        assert!(name.ends_with(".log"));
        assert!(name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')));
        assert_eq!(name, log_file_name(r"C:\Users\me\My Projects\shop"));
        // Same folder name, different path → different log.
        assert_ne!(name, log_file_name(r"D:\work\shop"));
        // Nothing in a hostile folder name can create a path segment.
        let hostile = log_file_name(r"C:\x\..\..\windows\system32");
        assert!(!hostile.contains(".."), "{hostile}");
        assert!(!hostile.contains('/') && !hostile.contains('\\'));
    }

    #[test]
    fn empty_names_still_produce_a_file() {
        assert!(log_file_name("").starts_with("project-"));
        assert!(log_file_name("C:\\").starts_with("project-"));
    }
}
