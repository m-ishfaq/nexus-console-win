//! Task-Manager-style process listing and termination.
//!
//! Listing is a fixed read-only PowerShell query on Windows (sampled CPU,
//! working set, path, command line). Ending a process is destructive, so the
//! native confirmation lives here in Rust — the frontend cannot bypass it — and
//! the platform layer refuses pid < 2 and Nexus itself.

use crate::error::{AppError, AppResult};
use crate::platform::ProcessInfo;

/// Every process on the machine, with a sampled CPU percentage.
#[tauri::command]
pub async fn list_processes() -> AppResult<Vec<ProcessInfo>> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(crate::platform::windows::processes::list)
            .await
            .map_err(|e| AppError::Shell(format!("process task failed: {e}")))?
    }
    #[cfg(not(windows))]
    {
        Err(AppError::NotFound(
            "process listing is not available on this platform yet".into(),
        ))
    }
}

/// Forcibly end `pid` and its children after a native confirm.
/// `name` is used only in the confirmation text, never in a shell command.
#[tauri::command]
pub async fn end_process(app: tauri::AppHandle, pid: u32, name: String) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::END_PROCESS)?;
    #[cfg(windows)]
    {
        if pid < 2 {
            return Err(AppError::Forbidden("refusing to signal pid < 2".into()));
        }
        if pid == std::process::id() {
            return Err(AppError::Forbidden(
                "refusing to end Nexus Console itself".into(),
            ));
        }
        let label = if name.trim().is_empty() {
            format!("pid {pid}")
        } else {
            format!("{} (pid {pid})", name.trim())
        };
        tauri::async_runtime::spawn_blocking(move || {
            super::confirm_action(
                &app,
                &format!("End {label}?"),
                "This forcibly ends the process and its child processes. \
                 Unsaved work in it is lost.",
                "End task",
                true,
            )?;
            crate::platform::windows::processes::kill(pid, true)?;
            super::activity::record(
                &app,
                super::activity::Category::System,
                "Process ended",
                &label,
            );
            Ok(())
        })
        .await
        .map_err(|e| AppError::Shell(format!("process task failed: {e}")))?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, pid, name);
        Err(AppError::NotFound(
            "process termination is not available on this platform yet".into(),
        ))
    }
}
