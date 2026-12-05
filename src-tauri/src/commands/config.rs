//! Configuration snapshots: one timestamped JSON file holding the exact text of
//! the small files Nexus owns (settings, projects, managed services, sessions and
//! startup profiles). Restoring always takes a fresh snapshot first and asks in a
//! native dialog, so a restore can itself be undone.
//!
//! Nothing is fetched from the frontend: the files on disk are the truth, and a
//! snapshot of stale Redux state would be a lie.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult};

/// Only files this app writes and that represent user configuration. Activity
/// logs and caches are deliberately left out — a backup should be small and
/// restorable, not a copy of everything the app has ever seen.
const FILES: &[&str] = &[
    "settings.json",
    "projects.json",
    "services.json",
    "sessions.json",
    "profiles.json",
];
const PREFIX: &str = "config";
const KEPT: usize = 10;
const VERSION: u32 = 1;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotFileDto {
    pub name: String,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigSnapshotDto {
    pub path: String,
    pub created_ms: i64,
    pub files: Vec<SnapshotFileDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigRestoreDto {
    pub restored: Vec<String>,
    /// Entries in the snapshot that this version does not restore.
    pub skipped: Vec<String>,
    /// The snapshot taken just before the restore, so it can be undone.
    pub safety_backup: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    version: u32,
    created_ms: i64,
    files: BTreeMap<String, String>,
}

fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| AppError::Io(format!("no app data folder: {e}")))
}

fn backups_dir(app: &AppHandle) -> AppResult<PathBuf> {
    let dir = data_dir(app)?.join("backups");
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::Io(format!("cannot create {}: {e}", dir.display())))?;
    Ok(dir)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// `config-<epoch millis>.json`, and nothing else, is a snapshot of ours.
fn is_snapshot_name(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
}

/// Write through a temp file and rename, so a crash mid-write cannot leave a
/// half-written settings file behind.
fn write_atomic(path: &Path, text: &str) -> AppResult<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .map_err(|e| AppError::Io(format!("cannot write {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        AppError::Io(format!("cannot replace {}: {e}", path.display()))
    })
}

fn snapshot_dto(path: &Path, snapshot: &Snapshot) -> ConfigSnapshotDto {
    ConfigSnapshotDto {
        path: path.to_string_lossy().into_owned(),
        created_ms: snapshot.created_ms,
        files: snapshot
            .files
            .iter()
            .map(|(name, text)| SnapshotFileDto {
                name: name.clone(),
                bytes: text.len() as u64,
            })
            .collect(),
    }
}

fn read_snapshot(path: &Path) -> AppResult<Snapshot> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| AppError::Io(format!("cannot read {}: {e}", path.display())))?;
    let snapshot: Snapshot = serde_json::from_str(&text)
        .map_err(|e| AppError::Parse(format!("that snapshot is not readable: {e}")))?;
    if snapshot.version != VERSION {
        return Err(AppError::InvalidName(format!(
            "that snapshot was written by a different version ({}), not {VERSION}",
            snapshot.version
        )));
    }
    Ok(snapshot)
}

fn write_snapshot(app: &AppHandle) -> AppResult<ConfigSnapshotDto> {
    let dir = data_dir(app)?;
    let mut files = BTreeMap::new();
    for name in FILES {
        let path = dir.join(name);
        if let Ok(text) = std::fs::read_to_string(&path) {
            files.insert((*name).to_string(), text);
        }
    }
    if files.is_empty() {
        return Err(AppError::NotFound(
            "Nexus has no saved configuration to back up yet".into(),
        ));
    }

    let snapshot = Snapshot {
        version: VERSION,
        created_ms: now_ms(),
        files,
    };
    let json = serde_json::to_string_pretty(&snapshot)
        .map_err(|e| AppError::Io(format!("cannot encode the snapshot: {e}")))?;
    let backups = backups_dir(app)?;
    let path = backups.join(format!("{PREFIX}-{}.json", snapshot.created_ms));
    write_atomic(&path, &json)?;
    prune(&backups);
    Ok(snapshot_dto(&path, &snapshot))
}

/// The epoch-millis part of a snapshot file name, for numeric ordering.
fn snapshot_ms(path: &Path) -> u128 {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| stem.strip_prefix(PREFIX))
        .and_then(|stem| stem.strip_prefix('-'))
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0)
}

/// Newest ten snapshots stay; older ones go. Anything in the folder that is not
/// one of ours is never deleted.
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut snapshots: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_snapshot_name)
        })
        .collect();
    snapshots.sort_by_key(|path| snapshot_ms(path));
    while snapshots.len() > KEPT {
        let oldest = snapshots.remove(0);
        let _ = std::fs::remove_file(oldest);
    }
}

/// A snapshot path is accepted only when it names one of our files *inside* the
/// backups folder. The frontend never gets to pick a path that reaches anywhere
/// else on the machine, and `.`/`..` cannot survive the parent comparison.
fn verified_snapshot(backups: &Path, path: &str) -> AppResult<PathBuf> {
    let target = PathBuf::from(path);
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::InvalidName("not a Nexus configuration snapshot".into()))?;
    if !is_snapshot_name(name) {
        return Err(AppError::InvalidName(
            "that file is not a Nexus configuration snapshot".into(),
        ));
    }
    let parent = target
        .parent()
        .ok_or_else(|| AppError::InvalidName("not a Nexus configuration snapshot".into()))?;
    let parent = parent
        .canonicalize()
        .map_err(|e| AppError::NotFound(format!("backup folder not found: {e}")))?;
    let expected = backups
        .canonicalize()
        .map_err(|e| AppError::NotFound(format!("backup folder not found: {e}")))?;
    if parent != expected {
        return Err(AppError::InvalidName(
            "that snapshot is not in Nexus's backup folder".into(),
        ));
    }
    Ok(target)
}

#[tauri::command]
pub async fn config_backup(app: AppHandle) -> AppResult<ConfigSnapshotDto> {
    tauri::async_runtime::spawn_blocking(move || write_snapshot(&app))
        .await
        .map_err(|e| AppError::Io(format!("backup task failed: {e}")))?
}

/// Every snapshot in the folder, newest first. A corrupt one is skipped rather
/// than shown as an empty backup.
#[tauri::command]
pub async fn config_backups(app: AppHandle) -> AppResult<Vec<ConfigSnapshotDto>> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = backups_dir(&app)?;
        let entries = std::fs::read_dir(&dir)
            .map_err(|e| AppError::Io(format!("cannot read {}: {e}", dir.display())))?;
        let mut list: Vec<ConfigSnapshotDto> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(is_snapshot_name)
            })
            .filter_map(|path| {
                let snapshot = read_snapshot(&path).ok()?;
                Some(snapshot_dto(&path, &snapshot))
            })
            .collect();
        list.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.created_ms));
        Ok(list)
    })
    .await
    .map_err(|e| AppError::Io(format!("backup task failed: {e}")))?
}

/// Replace the configuration on disk with a snapshot. The confirmation is raised
/// here, in Rust, and a fresh snapshot is written before anything is overwritten.
#[tauri::command]
pub async fn config_restore(app: AppHandle, path: String) -> AppResult<ConfigRestoreDto> {
    crate::app_lock::guard(&app, crate::app_lock::RESTORE_CONFIG)?;
    tauri::async_runtime::spawn_blocking(move || {
        let backups = backups_dir(&app)?;
        let target = verified_snapshot(&backups, &path)?;
        let snapshot = read_snapshot(&target)?;

        let names: Vec<String> = snapshot.files.keys().cloned().collect();
        crate::commands::confirm_action(
            &app,
            "Restore this configuration?",
            &format!(
                "This replaces the files on disk right now:\n\n{}\n\nA fresh backup is taken first, so the restore can be undone. Restart Nexus afterwards to load the restored settings.",
                names.join("\n")
            ),
            "Restore",
            false,
        )?;

        let safety = write_snapshot(&app)?;
        let dir = data_dir(&app)?;
        let mut restored = Vec::new();
        let mut skipped = Vec::new();
        for (name, text) in &snapshot.files {
            if !FILES.contains(&name.as_str()) {
                skipped.push(name.clone());
                continue;
            }
            write_atomic(&dir.join(name), text)?;
            restored.push(name.clone());
        }
        Ok(ConfigRestoreDto {
            restored,
            skipped,
            safety_backup: safety.path,
        })
    })
    .await
    .map_err(|e| AppError::Io(format!("restore task failed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-config-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_our_snapshot_names_are_recognised() {
        assert!(is_snapshot_name("config-1700000000000.json"));
        assert!(!is_snapshot_name("config-.json"));
        assert!(!is_snapshot_name("config-abc.json"));
        assert!(!is_snapshot_name("config-123.json.bak"));
        assert!(!is_snapshot_name("settings.json"));
        assert!(!is_snapshot_name("../config-1.json"));
    }

    #[test]
    fn prune_keeps_the_newest_ten_and_touches_nothing_else() {
        let dir = scratch("prune");
        for ms in 1..=12 {
            std::fs::write(dir.join(format!("config-{ms}.json")), "{}").unwrap();
        }
        std::fs::write(dir.join("environment-backup-1.json"), "[]").unwrap();
        prune(&dir);
        assert!(!dir.join("config-1.json").exists());
        assert!(!dir.join("config-2.json").exists());
        assert!(dir.join("config-3.json").exists());
        assert!(dir.join("config-12.json").exists());
        // A different kind of backup in the same folder is never deleted.
        assert!(dir.join("environment-backup-1.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_snapshot_outside_the_backup_folder_is_refused() {
        let dir = scratch("verify");
        let backups = dir.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        let outside = dir.join("config-1700000000000.json");
        std::fs::write(&outside, "{}").unwrap();
        std::fs::write(backups.join("config-1700000000000.json"), "{}").unwrap();

        assert!(verified_snapshot(&backups, outside.to_str().unwrap()).is_err());
        assert!(verified_snapshot(
            &backups,
            backups.join("config-1700000000000.json").to_str().unwrap()
        )
        .is_ok());
        assert!(
            verified_snapshot(&backups, backups.join("profiles.json").to_str().unwrap()).is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_snapshot_round_trips_through_atomic_writes() {
        let dir = scratch("roundtrip");
        let path = dir.join("config-1700000000000.json");
        let mut files = BTreeMap::new();
        files.insert(
            "settings.json".to_string(),
            "{\"theme\":\"dark\"}".to_string(),
        );
        let snapshot = Snapshot {
            version: VERSION,
            created_ms: 1_700_000_000_000,
            files,
        };
        write_atomic(&path, &serde_json::to_string_pretty(&snapshot).unwrap()).unwrap();
        let read = read_snapshot(&path).unwrap();
        assert_eq!(read.files["settings.json"], "{\"theme\":\"dark\"}");
        assert!(!dir.join("config-1700000000000.json.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_snapshot_from_another_version_is_refused() {
        let dir = scratch("version");
        let path = dir.join("config-1.json");
        std::fs::write(&path, "{\"version\":99,\"createdMs\":1,\"files\":{}}").unwrap();
        assert!(read_snapshot(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
