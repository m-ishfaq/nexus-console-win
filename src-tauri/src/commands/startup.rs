//! Programs Windows starts at sign-in.
//!
//! Listing is read-only. Toggling is limited to the current user's `Run` entries
//! and is reversible (the value moves to a sibling key, it is never deleted) —
//! see `platform::windows::startup`.

#[cfg(not(windows))]
use crate::error::AppError;
use crate::error::AppResult;

#[cfg(windows)]
use crate::commands::blocking;
#[cfg(windows)]
use crate::platform::windows::startup::StartupItemDto;

#[cfg(windows)]
#[tauri::command]
pub async fn startup_list() -> AppResult<Vec<StartupItemDto>> {
    blocking(crate::platform::windows::startup::list).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn startup_list() -> AppResult<()> {
    Err(AppError::Unsupported(
        "Startup programs are listed on Windows only.".into(),
    ))
}

#[cfg(windows)]
#[tauri::command]
pub async fn startup_set_enabled(
    app: tauri::AppHandle,
    id: String,
    enabled: bool,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::TOGGLE_STARTUP)?;
    blocking(move || crate::platform::windows::startup::set_enabled(&id, enabled)).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn startup_set_enabled(
    _app: tauri::AppHandle,
    _id: String,
    _enabled: bool,
) -> AppResult<()> {
    Err(AppError::Unsupported(
        "Startup programs are managed on Windows only.".into(),
    ))
}
