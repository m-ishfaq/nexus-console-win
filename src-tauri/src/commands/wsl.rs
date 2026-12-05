//! WSL (Windows Subsystem for Linux) management.
//!
//! The command surface stays identical on every platform so the frontend never
//! has to branch; on macOS each command returns a typed `Unsupported` error
//! instead of an empty success (there is no WSL there to report on).

#[cfg(not(windows))]
use crate::error::AppError;
use crate::error::AppResult;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WslDistroDto {
    pub name: String,
    /// `Running`, `Stopped`, `Installing`, … as WSL itself reports it.
    pub state: String,
    pub version: Option<u32>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WslStatusDto {
    /// `wsl.exe` exists on this machine.
    pub cli_available: bool,
    /// WSL's own version string (`wsl --version`), when it can be parsed.
    pub version: Option<String>,
    pub distros: Vec<WslDistroDto>,
    /// The CLI's own message when listing failed — shown verbatim, never replaced
    /// with an invented "no distros" state.
    pub error: Option<String>,
}

#[cfg(not(windows))]
const NO_WSL: &str = "WSL only exists on Windows.";

#[cfg(windows)]
#[tauri::command]
pub async fn wsl_status() -> AppResult<WslStatusDto> {
    crate::commands::blocking(crate::platform::windows::wsl::status).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn wsl_status() -> AppResult<WslStatusDto> {
    Err(AppError::Unsupported(NO_WSL.into()))
}

#[cfg(windows)]
#[tauri::command]
pub async fn wsl_start_distro(name: String) -> AppResult<()> {
    crate::commands::blocking(move || crate::platform::windows::wsl::start_distro(&name)).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn wsl_start_distro(_name: String) -> AppResult<()> {
    Err(AppError::Unsupported(NO_WSL.into()))
}

#[cfg(windows)]
#[tauri::command]
pub async fn wsl_terminate_distro(app: tauri::AppHandle, name: String) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::TERMINATE_DISTRO)?;
    crate::commands::blocking(move || crate::platform::windows::wsl::terminate_distro(&name)).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn wsl_terminate_distro(_app: tauri::AppHandle, _name: String) -> AppResult<()> {
    Err(AppError::Unsupported(NO_WSL.into()))
}

#[cfg(windows)]
#[tauri::command]
pub async fn wsl_shutdown(app: tauri::AppHandle) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::SHUTDOWN_WSL)?;
    crate::commands::blocking(crate::platform::windows::wsl::shutdown).await
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn wsl_shutdown(_app: tauri::AppHandle) -> AppResult<()> {
    Err(AppError::Unsupported(NO_WSL.into()))
}
