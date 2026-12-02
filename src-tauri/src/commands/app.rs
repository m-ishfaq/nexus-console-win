//! App lifecycle commands.
//!
//! Closing the window is not quitting: `lib.rs` turns a close request into
//! "hide to tray" so running services and terminals survive. That is the right
//! default, but it left no in-app way to really exit — users had to find the
//! tray icon (often hidden in the Windows overflow) or end the task. This is
//! the one command that exits the process on purpose.

use tauri::{AppHandle, Manager};

use crate::commands::{blocking, confirm_action};
use crate::error::AppResult;

/// What a real quit would take down with it. Read from live state, never
/// guessed, so the confirmation names the actual work at risk.
fn running_work(app: &AppHandle) -> Vec<String> {
    let terminals = app.state::<crate::pty::PtyManager>().count();
    #[cfg(windows)]
    let projects = app
        .state::<crate::platform::windows::supervisor::ProjectSupervisor>()
        .list()
        .len();
    #[cfg(not(windows))]
    let projects = 0usize;
    let services = app
        .state::<crate::session::SessionServices>()
        .snapshot()
        .len();

    let mut work = Vec::new();
    if terminals > 0 {
        work.push(format!(
            "{terminals} open terminal{}",
            if terminals == 1 { "" } else { "s" }
        ));
    }
    if projects > 0 {
        work.push(format!(
            "{projects} project run{}",
            if projects == 1 { "" } else { "s" }
        ));
    }
    if services > 0 {
        work.push(format!(
            "{services} service{} Nexus started this session",
            if services == 1 { "" } else { "s" }
        ));
    }
    work
}

/// Quit the whole app, not just hide it.
///
/// Confirms first only when something would actually stop (a terminal, a
/// supervised project, or a service this session started); with nothing
/// running there is nothing to warn about. The exit itself goes through the
/// same `RunEvent::ExitRequested` cleanup as the tray's Quit item, so PTYs and
/// project trees are killed and ephemeral services are stopped either way.
#[tauri::command]
pub async fn quit_app(app: AppHandle) -> AppResult<()> {
    let work = running_work(&app);
    if !work.is_empty() {
        let summary = match work.len() {
            1 => work[0].clone(),
            2 => format!("{} and {}", work[0], work[1]),
            _ => format!(
                "{}, and {}",
                work[..work.len() - 1].join(", "),
                work[work.len() - 1]
            ),
        };
        let message = format!(
            "Closing the window only hides Nexus in the tray. Quitting now closes {summary}. \
             Anything you started outside Nexus keeps running."
        );
        let dialog_app = app.clone();
        blocking(move || {
            confirm_action(
                &dialog_app,
                "Quit Nexus Console?",
                &message,
                "Quit Nexus",
                true,
            )
        })
        .await?;
    }

    // Nothing after this point: the event loop runs the quit cleanup and the
    // process ends.
    app.exit(0);
    Ok(())
}
