//! The Windows hosts file, exposed to the editor.
//!
//! Saving always asks for confirmation in Rust (the frontend cannot skip it) and
//! always leaves a backup behind before the file is touched — see
//! `platform::windows::hosts`.

#[cfg(not(windows))]
use crate::error::AppError;
use crate::error::AppResult;

#[cfg(windows)]
use crate::commands::blocking;
#[cfg(windows)]
use crate::error::AppError;
#[cfg(windows)]
use crate::platform::windows::hosts::HostsFileDto;

#[cfg(windows)]
#[tauri::command]
pub async fn hosts_read() -> AppResult<HostsFileDto> {
    blocking(crate::platform::windows::hosts::read).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn hosts_read() -> AppResult<()> {
    Err(AppError::Unsupported(
        "The hosts file editor is Windows-only.".into(),
    ))
}

/// Save the editor's text. Returns the backup path, or `"unchanged"` when the
/// file already held exactly this content.
#[cfg(windows)]
#[tauri::command]
pub async fn hosts_save(app: tauri::AppHandle, content: String) -> AppResult<String> {
    crate::app_lock::guard(&app, crate::app_lock::SAVE_HOSTS)?;
    use tauri::Manager;
    blocking(move || {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::Io(format!("no app data folder: {e}")))?
            .join("backups");
        crate::commands::confirm_action(
            &app,
            "Save the hosts file?",
            "This rewrites C:\\Windows\\System32\\drivers\\etc\\hosts and may ask for \
             administrator approval.\n\nThe current file is copied into Nexus's data folder \
             first, so it can be restored.",
            "Save",
            false,
        )?;
        crate::platform::windows::hosts::write(&content, &dir)
    })
    .await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn hosts_save(_content: String) -> AppResult<String> {
    Err(AppError::Unsupported(
        "The hosts file editor is Windows-only.".into(),
    ))
}
