//! Thin Tauri surface for the app lock. All verification and the guard itself
//! live in `crate::app_lock`; these commands only move data in and out so the
//! frontend can show the Settings panel and the unlock prompt.

use tauri::Manager;

use crate::app_lock::{AppLock, AppLockStatus, UnlockResult};
use crate::commands::blocking;
use crate::error::AppResult;
use crate::platform::HelloAvailability;

#[tauri::command]
pub async fn app_lock_status(app: tauri::AppHandle) -> AppResult<AppLockStatus> {
    blocking(move || Ok(app.state::<AppLock>().status())).await
}

#[tauri::command]
pub async fn app_lock_enable(app: tauri::AppHandle, password: String) -> AppResult<AppLockStatus> {
    blocking(move || app.state::<AppLock>().enable(&password)).await
}

#[tauri::command]
pub async fn app_lock_enable_hello(app: tauri::AppHandle) -> AppResult<AppLockStatus> {
    blocking(move || app.state::<AppLock>().enable_hello()).await
}

#[tauri::command]
pub async fn app_lock_switch_to_hello(
    app: tauri::AppHandle,
    current: String,
) -> AppResult<AppLockStatus> {
    blocking(move || app.state::<AppLock>().switch_to_hello(&current)).await
}

#[tauri::command]
pub async fn app_lock_switch_to_password(
    app: tauri::AppHandle,
    new_password: String,
) -> AppResult<AppLockStatus> {
    blocking(move || app.state::<AppLock>().switch_to_password(&new_password)).await
}

#[tauri::command]
pub async fn app_lock_change(
    app: tauri::AppHandle,
    current: String,
    new_password: String,
) -> AppResult<AppLockStatus> {
    blocking(move || app.state::<AppLock>().change(&current, &new_password)).await
}

#[tauri::command]
pub async fn app_lock_disable(
    app: tauri::AppHandle,
    current: Option<String>,
) -> AppResult<AppLockStatus> {
    blocking(move || app.state::<AppLock>().disable(current.as_deref())).await
}

#[tauri::command]
pub async fn app_lock_hello_availability() -> AppResult<HelloAvailability> {
    blocking(|| Ok(crate::platform::hello_availability())).await
}

#[tauri::command]
pub async fn app_lock_set_grace(
    app: tauri::AppHandle,
    grace_secs: u64,
) -> AppResult<AppLockStatus> {
    blocking(move || app.state::<AppLock>().set_grace(grace_secs)).await
}

#[tauri::command]
pub async fn app_lock_unlock(app: tauri::AppHandle, password: String) -> AppResult<UnlockResult> {
    blocking(move || app.state::<AppLock>().unlock(&password)).await
}

#[tauri::command]
pub async fn app_lock_unlock_hello(app: tauri::AppHandle) -> AppResult<UnlockResult> {
    blocking(move || app.state::<AppLock>().unlock_hello()).await
}

#[tauri::command]
pub async fn app_lock_lock(app: tauri::AppHandle) -> AppResult<AppLockStatus> {
    blocking(move || Ok(app.state::<AppLock>().lock_now())).await
}
