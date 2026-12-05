//! Current-user environment variables and PATH.
//!
//! Every mutation snapshots `HKCU\Environment` into the app data folder first
//! (newest ten kept), then writes. Nothing here needs administrator rights and
//! nothing touches the machine-wide environment.

#[cfg(not(windows))]
use crate::error::AppError;
use crate::error::AppResult;

#[cfg(windows)]
use crate::commands::blocking;
#[cfg(windows)]
use crate::error::AppError;
#[cfg(windows)]
use crate::platform::windows::env::{self, EnvDto};
#[cfg(windows)]
use tauri::Manager;

#[cfg(windows)]
const BACKUP_PREFIX: &str = "environment";
#[cfg(windows)]
const BACKUPS_KEPT: usize = 10;

#[cfg(windows)]
fn stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Snapshot before any change. A failure here aborts the change: editing the
/// registry without a way back is worse than refusing.
#[cfg(windows)]
fn backup(app: &tauri::AppHandle) -> AppResult<()> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Io(format!("no app data folder: {e}")))?
        .join("backups");
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::Io(format!("cannot create {}: {e}", dir.display())))?;
    let json = serde_json::to_string_pretty(&env::list()?)
        .map_err(|e| AppError::Io(format!("cannot encode the snapshot: {e}")))?;
    std::fs::write(
        dir.join(format!("{BACKUP_PREFIX}-backup-{}.json", stamp())),
        json,
    )
    .map_err(|e| AppError::Io(format!("cannot write the snapshot: {e}")))?;
    prune(&dir);
    Ok(())
}

/// Keep the ten newest snapshots; older ones are noise nobody will look for.
#[cfg(windows)]
fn prune(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&format!("{BACKUP_PREFIX}-backup-")))
        })
        .collect();
    if files.len() <= BACKUPS_KEPT {
        return;
    }
    files.sort();
    let remove = files.len() - BACKUPS_KEPT;
    for path in files.into_iter().take(remove) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(windows)]
#[tauri::command]
pub async fn env_list() -> AppResult<EnvDto> {
    blocking(env::list).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn env_list() -> AppResult<()> {
    Err(AppError::Unsupported(
        "Environment variables are managed per user on Windows only.".into(),
    ))
}

#[cfg(windows)]
#[tauri::command]
pub async fn env_set(
    app: tauri::AppHandle,
    name: String,
    value: String,
    expand: bool,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::SET_ENV)?;
    blocking(move || {
        backup(&app)?;
        env::set(&name, &value, expand)
    })
    .await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn env_set(_name: String, _value: String, _expand: bool) -> AppResult<()> {
    Err(AppError::Unsupported(
        "Environment variables are managed per user on Windows only.".into(),
    ))
}

#[cfg(windows)]
#[tauri::command]
pub async fn env_delete(app: tauri::AppHandle, name: String) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::DELETE_ENV)?;
    blocking(move || {
        if env::is_protected(&name) {
            return Err(AppError::Forbidden(format!(
                "{name} is required by Windows and the shell — it cannot be removed."
            )));
        }
        crate::commands::confirm_action(
            &app,
            &format!("Remove {name}?"),
            &format!(
                "{name} is deleted from your user environment. Anything that relied on it \
                 stops seeing it in newly started programs.\n\nA snapshot of all your user \
                 variables is saved before the change."
            ),
            "Remove",
            true,
        )?;
        backup(&app)?;
        env::remove(&name)
    })
    .await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn env_delete(_name: String) -> AppResult<()> {
    Err(AppError::Unsupported(
        "Environment variables are managed per user on Windows only.".into(),
    ))
}

#[cfg(windows)]
#[tauri::command]
pub async fn env_path_set(
    app: tauri::AppHandle,
    entries: Vec<String>,
    expand: bool,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::SET_PATH)?;
    blocking(move || {
        backup(&app)?;
        env::set_path(&entries, expand)
    })
    .await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn env_path_set(_entries: Vec<String>, _expand: bool) -> AppResult<()> {
    Err(AppError::Unsupported(
        "The PATH manager is Windows-only.".into(),
    ))
}
