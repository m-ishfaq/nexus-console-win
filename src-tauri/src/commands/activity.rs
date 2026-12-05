//! Activity log: what this app actually did, recorded as it happens.
//!
//! A JSONL file in the app data directory. Recording never fails a user action —
//! a broken log must not break the thing it describes — so every write error is
//! swallowed here on purpose. The file is trimmed when it grows past a fixed
//! size, keeping the newest entries.

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Bounds on disk and in memory: the newest 2000 lines survive a trim.
const MAX_BYTES: u64 = 512 * 1024;
const KEEP_LINES: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    System,
    Project,
    Service,
    Package,
    Profile,
    Docker,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEvent {
    pub id: String,
    pub timestamp_ms: u64,
    pub category: Category,
    pub title: String,
    pub message: String,
}

fn log_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("activity.jsonl"))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Append one event. Best-effort by design: see the module comment.
pub fn record(app: &AppHandle, category: Category, title: &str, message: &str) {
    let Some(path) = log_path(app) else {
        return;
    };
    let event = ActivityEvent {
        id: uuid::Uuid::new_v4().to_string(),
        timestamp_ms: now_ms(),
        category,
        title: title.to_string(),
        message: message.to_string(),
    };
    let Ok(line) = serde_json::to_string(&event) else {
        return;
    };

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    else {
        return;
    };
    let _ = writeln!(file, "{line}");

    // Keep the file bounded. A failed trim just means it grows until next time.
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_BYTES {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            let kept: Vec<&str> = raw.lines().rev().take(KEEP_LINES).collect();
            let body = kept.into_iter().rev().collect::<Vec<_>>().join("\n");
            let _ = std::fs::write(&path, format!("{body}\n"));
        }
    }
}

fn read_events(path: &std::path::Path, limit: usize) -> Vec<ActivityEvent> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    // Corrupt lines are skipped, not fatal: an incomplete last line from a crash
    // must not hide the history before it.
    let mut events: Vec<ActivityEvent> = raw
        .lines()
        .filter_map(|line| serde_json::from_str::<ActivityEvent>(line).ok())
        .collect();
    events.reverse();
    events.truncate(limit);
    events
}

pub fn list(app: &AppHandle, limit: usize) -> Vec<ActivityEvent> {
    log_path(app)
        .map(|path| read_events(&path, limit))
        .unwrap_or_default()
}

pub fn clear(app: &AppHandle) -> AppResult<()> {
    let Some(path) = log_path(app) else {
        return Err(AppError::Io("no app data directory".into()));
    };
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(AppError::Io(format!(
            "could not clear the activity log: {error}"
        ))),
    }
}

#[tauri::command]
pub async fn activity_list(app: AppHandle, limit: Option<u32>) -> AppResult<Vec<ActivityEvent>> {
    let limit = limit.unwrap_or(200).clamp(1, 2_000) as usize;
    crate::commands::blocking(move || Ok(list(&app, limit))).await
}

#[tauri::command]
pub async fn activity_clear(app: AppHandle) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::CLEAR_ACTIVITY)?;
    crate::commands::blocking(move || clear(&app)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each test gets its own file: they run in parallel.
    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-activity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(format!("{name}.jsonl"))
    }

    #[test]
    fn writes_and_reads_events_newest_first() {
        let path = temp_path("read");
        let _ = std::fs::remove_file(&path);
        let events = [
            ActivityEvent {
                id: "1".into(),
                timestamp_ms: 100,
                category: Category::Project,
                title: "Started".into(),
                message: "app".into(),
            },
            ActivityEvent {
                id: "2".into(),
                timestamp_ms: 200,
                category: Category::Service,
                title: "Stopped".into(),
                message: "mysql".into(),
            },
        ];
        let body = events
            .iter()
            .map(|event| serde_json::to_string(event).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&path, format!("{body}\n")).unwrap();

        let read = read_events(&path, 10);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].id, "2", "newest first");
        assert_eq!(read[1].category, Category::Project);
        assert_eq!(read_events(&path, 1).len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_truncated_last_line_does_not_hide_history() {
        let path = temp_path("truncated");
        let body = serde_json::to_string(&ActivityEvent {
            id: "1".into(),
            timestamp_ms: 1,
            category: Category::System,
            title: "ok".into(),
            message: String::new(),
        })
        .unwrap();
        std::fs::write(&path, format!("{body}\n{{\"half\":")).unwrap();
        assert_eq!(read_events(&path, 10).len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_is_empty_not_an_error() {
        let path = temp_path("missing");
        assert!(read_events(&path, 10).is_empty());
    }
}
