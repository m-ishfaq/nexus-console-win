//! OpenCode commands.
//!
//! OpenCode keeps its projects and sessions in a SQLite database. This module
//! reads only the `project` / `session_v2` tables — the account and credential
//! tables are never queried (AGENTS: never read credentials).
//!
//! Everything here is read-only. Nothing starts OpenCode, and no file is written.

use crate::commands::blocking;
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Where OpenCode keeps its state. `%LOCALAPPDATA%\opencode` is checked first in
/// case a build moves there; current builds use the XDG-style home directory.
fn data_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("opencode"));
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        candidates.push(
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("opencode"),
        );
    }
    candidates
        .into_iter()
        .find(|dir| dir.join("opencode.db").is_file())
}

fn db_path() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("opencode.db"))
}

/// The CLI on PATH: the real `.exe`, or the npm `.cmd` shim. A pure path scan —
/// no process is spawned to find out whether the tool exists.
fn binary() -> Option<PathBuf> {
    crate::commands::on_path(&["opencode.exe", "opencode.cmd"])
}

fn is_script(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

fn hidden(command: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// `opencode v2.2.1` → `2.2.1`.
fn parse_version(raw: &str) -> Option<String> {
    let token = raw.lines().next()?.split_whitespace().last()?;
    let version = token.trim_start_matches('v');
    let starts_with_digit = version.chars().next().is_some_and(|c| c.is_ascii_digit());
    (starts_with_digit && version.contains('.')).then(|| version.to_string())
}

/// `C:/work/my-app/` → `my-app`.
fn folder_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_string()
}

/// One OpenCode project. Mirrored by the zod schema in the frontend.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeProject {
    pub id: String,
    pub name: String,
    pub path: String,
    pub sessions: u32,
    /// Epoch milliseconds of the newest session (or the project's own last use).
    pub last_active_ms: Option<u64>,
}

/// One session of a project, as the OpenCode database records it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeSession {
    pub id: String,
    pub title: String,
    pub updated_ms: Option<u64>,
    /// `failed` / `interrupted` / … when OpenCode recorded an outcome.
    pub outcome: Option<String>,
}

/// One turn of a session — user or assistant text only.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeMessage {
    pub role: String,
    pub text: String,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub fn installed() -> bool {
    binary().is_some() || db_path().is_some()
}

/// Version reported by the CLI itself. `None` when the CLI isn't runnable — the
/// UI shows "version unknown" rather than inventing one.
pub fn version() -> Option<String> {
    let bin = binary()?;
    let mut cmd = if is_script(&bin) {
        let mut cmd = std::process::Command::new("cmd");
        // One pre-quoted string: `cmd /C` re-parses its own command line.
        cmd.args(["/C", &format!("\"{}\" --version", bin.display())]);
        cmd
    } else {
        let mut cmd = std::process::Command::new(&bin);
        cmd.arg("--version");
        cmd
    };
    let out = hidden(&mut cmd).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_version(&String::from_utf8_lossy(&out.stdout))
}

/// Read projects (with their session counts) out of an OpenCode database.
/// Kept separate from path resolution so it can be tested against a real
/// SQLite file.
fn read_projects(db: &Path) -> AppResult<Vec<OpenCodeProject>> {
    let conn =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    // OpenCode may be running and holding the write lock; wait briefly instead
    // of failing a read-only list.
    let _ = conn.busy_timeout(std::time::Duration::from_millis(2_000));

    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.name, p.worktree, p.time_active,
                    (SELECT COUNT(*) FROM session_v2 s WHERE s.project_id = p.id),
                    (SELECT MAX(s.time_updated) FROM session_v2 s WHERE s.project_id = p.id)
             FROM project p
             WHERE p.time_archived IS NULL
             ORDER BY p.time_active DESC, p.id",
        )
        .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<i64>>(5)?,
            ))
        })
        .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;

    let mut projects = Vec::new();
    for row in rows {
        let (id, name, worktree, time_active, sessions, last_session) =
            row.map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
        let name = name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| folder_name(&worktree));
        let last_active_ms = last_session
            .filter(|ms| *ms > 0)
            .or(Some(time_active).filter(|ms| *ms > 0))
            .map(|ms| ms as u64);
        projects.push(OpenCodeProject {
            id,
            name,
            path: worktree,
            sessions: sessions.max(0) as u32,
            last_active_ms,
        });
    }
    Ok(projects)
}

fn read_sessions(db: &Path, project_id: &str) -> AppResult<Vec<OpenCodeSession>> {
    let conn =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(2_000));
    let mut stmt = conn
        .prepare(
            "SELECT id, title, slug, time_updated, idle_outcome
             FROM session_v2
             WHERE project_id = ?1 AND time_archived IS NULL
             ORDER BY time_updated DESC",
        )
        .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    let rows = stmt
        .query_map([project_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    let mut out = Vec::new();
    for row in rows {
        let (id, title, slug, updated, outcome) =
            row.map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
        let title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or(slug);
        out.push(OpenCodeSession {
            id,
            title,
            updated_ms: (updated > 0).then_some(updated as u64),
            outcome,
        });
    }
    Ok(out)
}

/// `session_message.data` is a JSON blob; only its `text` field is
/// conversation. Synthetic/system rows and tool output are skipped.
pub fn parse_message_row(kind: &str, data: &str) -> Option<OpenCodeMessage> {
    if kind != "user" && kind != "assistant" {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(data).ok()?;
    let text = v.get("text")?.as_str()?.trim();
    if text.is_empty() || text.starts_with("<system-reminder>") {
        return None;
    }
    Some(OpenCodeMessage {
        role: kind.to_string(),
        text: text.to_string(),
    })
}

fn read_messages(db: &Path, session_id: &str) -> AppResult<Vec<OpenCodeMessage>> {
    let conn =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(2_000));
    let mut stmt = conn
        .prepare(
            "SELECT type, data FROM session_message
             WHERE session_id = ?1 ORDER BY seq ASC",
        )
        .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    let rows = stmt
        .query_map([session_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    let mut out: Vec<OpenCodeMessage> = rows
        .filter_map(Result::ok)
        .filter_map(|(kind, data)| parse_message_row(&kind, &data))
        .collect();
    const MAX: usize = 1_000;
    if out.len() > MAX {
        out.drain(..out.len() - MAX);
    }
    Ok(out)
}

#[tauri::command]
pub fn opencode_installed() -> bool {
    installed()
}

#[tauri::command]
pub async fn opencode_version() -> AppResult<Option<String>> {
    // Running the CLI is a blocking subprocess — never on the UI thread.
    blocking(|| Ok(version())).await
}

#[tauri::command]
pub async fn opencode_sessions(project_id: String) -> AppResult<Vec<OpenCodeSession>> {
    if !valid_id(&project_id) {
        return Err(AppError::InvalidName(format!(
            "bad project id: {project_id}"
        )));
    }
    blocking(move || {
        let db = db_path()
            .ok_or_else(|| AppError::NotFound("OpenCode has no database here yet".into()))?;
        read_sessions(&db, &project_id)
    })
    .await
}

#[tauri::command]
pub async fn opencode_messages(session_id: String) -> AppResult<Vec<OpenCodeMessage>> {
    if !valid_id(&session_id) {
        return Err(AppError::InvalidName(format!(
            "bad session id: {session_id}"
        )));
    }
    blocking(move || {
        let db = db_path()
            .ok_or_else(|| AppError::NotFound("OpenCode has no database here yet".into()))?;
        read_messages(&db, &session_id)
    })
    .await
}

/// Every project with its non-archived sessions and each session's message
/// count — the unified Chats page reads all tools in one pass. Empty when
/// OpenCode has no database, never an error the page has to explain.
pub type OpenCodeSessionIndex = Vec<(OpenCodeProject, Vec<(OpenCodeSession, u64)>)>;

pub fn session_index() -> AppResult<OpenCodeSessionIndex> {
    let Some(db) = db_path().filter(|path| path.is_file()) else {
        return Ok(Vec::new());
    };
    let conn =
        rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| AppError::Shell(format!("OpenCode database: {e}")))?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(2_000));
    let mut counts = std::collections::HashMap::new();
    if let Ok(mut statement) = conn.prepare(
        "SELECT session_id, COUNT(*) FROM session_message
         WHERE type IN ('user', 'assistant') GROUP BY session_id",
    ) {
        if let Ok(rows) = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        }) {
            for (session_id, count) in rows.flatten() {
                counts.insert(session_id, count.max(0) as u64);
            }
        }
    }
    drop(conn);

    let projects = read_projects(&db)?;
    Ok(projects
        .into_iter()
        .map(|project| {
            let sessions = read_sessions(&db, &project.id)
                .unwrap_or_default()
                .into_iter()
                .map(|session| {
                    let count = counts.get(&session.id).copied().unwrap_or(0);
                    (session, count)
                })
                .collect();
            (project, sessions)
        })
        .collect())
}

/// Conversation of one OpenCode session, read-only.
pub fn transcript(session_id: &str) -> AppResult<Vec<OpenCodeMessage>> {
    if !valid_id(session_id) {
        return Err(AppError::InvalidName(format!(
            "bad session id: {session_id}"
        )));
    }
    let db =
        db_path().ok_or_else(|| AppError::NotFound("OpenCode has no database here yet".into()))?;
    read_messages(&db, session_id)
}

#[tauri::command]
pub async fn opencode_projects() -> AppResult<Vec<OpenCodeProject>> {
    blocking(|| {
        let db = db_path().ok_or_else(|| {
            AppError::NotFound(
                "OpenCode has no database here yet — run OpenCode once so it creates one".into(),
            )
        })?;
        read_projects(&db)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_cli_version_line() {
        assert_eq!(parse_version("opencode v2.2.1\n"), Some("2.2.1".into()));
        assert_eq!(parse_version("2.2.1"), Some("2.2.1".into()));
        assert_eq!(parse_version("opencode"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn derives_a_name_from_the_worktree() {
        assert_eq!(folder_name("C:/xampp/htdocs/React/portfolio"), "portfolio");
        assert_eq!(folder_name(r"C:\work\app\\"), "app");
    }

    #[test]
    fn parses_only_conversation_rows() {
        assert_eq!(
            parse_message_row("user", r#"{"text":"hello"}"#),
            Some(OpenCodeMessage {
                role: "user".into(),
                text: "hello".into()
            })
        );
        assert_eq!(parse_message_row("synthetic", r#"{"text":"x"}"#), None);
        assert_eq!(
            parse_message_row("user", r#"{"text":"<system-reminder>x</system-reminder>"}"#),
            None
        );
        assert_eq!(parse_message_row("assistant", "not json"), None);
        assert_eq!(parse_message_row("user", r#"{"text":"   "}"#), None);
    }

    #[test]
    fn reads_sessions_and_messages_from_a_database() {
        let dir = std::env::temp_dir().join(format!("nexus-oc-msg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("opencode.db");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE session_v2 (
                 id TEXT PRIMARY KEY, project_id TEXT NOT NULL, workspace_id TEXT, parent_id TEXT,
                 fork_session_id TEXT, fork_boundary TEXT, slug TEXT NOT NULL, directory TEXT NOT NULL,
                 path TEXT, title TEXT, version TEXT NOT NULL, share_url TEXT,
                 summary_additions INTEGER, summary_deletions INTEGER, summary_files INTEGER,
                 summary_diffs TEXT, metadata TEXT, cost REAL NOT NULL DEFAULT 0,
                 tokens_input INTEGER NOT NULL DEFAULT 0, tokens_output INTEGER NOT NULL DEFAULT 0,
                 tokens_reasoning INTEGER NOT NULL DEFAULT 0, tokens_cache_read INTEGER NOT NULL DEFAULT 0,
                 tokens_cache_write INTEGER NOT NULL DEFAULT 0, revert TEXT, permission TEXT,
                 agent TEXT, model TEXT, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                 time_idle INTEGER, time_viewed INTEGER, idle_outcome TEXT, time_compacting INTEGER,
                 time_archived INTEGER, time_suspended INTEGER, resume_attempts INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE session_message (
                 id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL,
                 seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                 data TEXT NOT NULL
             );
             INSERT INTO session_v2 (id, project_id, slug, directory, title, version, time_created, time_updated)
                 VALUES ('ses_1', 'p1', 'slug', 'C:/w', 'A chat', '2.0', 1, 20);
             INSERT INTO session_message VALUES ('m1','ses_1','user',1,1,1,'{\"text\":\"hello\"}');
             INSERT INTO session_message VALUES ('m2','ses_1','assistant',2,2,2,'{\"text\":\"hi\"}');",
        )
        .unwrap();
        drop(conn);

        let sessions = read_sessions(&db, "p1").unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].title, "A chat");
        assert_eq!(sessions[0].updated_ms, Some(20));

        let messages = read_messages(&db, "ses_1").unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].text, "hi");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Real-machine proof against the actual OpenCode database (if present).
    #[test]
    #[ignore]
    fn reads_local_sessions_and_messages() {
        let db = db_path().expect("OpenCode database must exist on this machine");
        let projects = read_projects(&db).unwrap();
        let project = projects
            .iter()
            .find(|p| p.sessions > 0)
            .expect("at least one project with sessions");
        let sessions = read_sessions(&db, &project.id).unwrap();
        println!("{} sessions for {}", sessions.len(), project.name);
        assert!(!sessions.is_empty());
        let messages = read_messages(&db, &sessions[0].id).unwrap();
        println!("{} messages in latest session", messages.len());
        assert!(!messages.is_empty());
    }

    /// The query itself is the risky part, so it runs against a real SQLite file
    /// built with OpenCode's own column names.
    #[test]
    fn reads_projects_and_session_counts() {
        let dir = std::env::temp_dir().join(format!("nexus-opencode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("opencode.db");

        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE project (
                 id TEXT PRIMARY KEY,
                 name TEXT,
                 worktree TEXT NOT NULL,
                 time_active INTEGER NOT NULL DEFAULT 0,
                 time_archived INTEGER
             );
             CREATE TABLE session_v2 (
                 id TEXT PRIMARY KEY,
                 project_id TEXT NOT NULL,
                 time_updated INTEGER NOT NULL
             );
             INSERT INTO project VALUES ('p1', NULL, 'C:/work/live-app', 500, NULL);
             INSERT INTO project VALUES ('p2', 'Named Project', 'C:/work/named', 900, NULL);
             INSERT INTO project VALUES ('p3', NULL, 'C:/work/archived', 100, 1234);
             INSERT INTO session_v2 VALUES ('s1', 'p1', 1000);
             INSERT INTO session_v2 VALUES ('s2', 'p1', 3000);
             INSERT INTO session_v2 VALUES ('s3', 'p3', 9999);",
        )
        .unwrap();
        drop(conn);

        let projects = read_projects(&db).unwrap();
        assert_eq!(projects.len(), 2, "archived projects are not listed");

        // ORDER BY time_active DESC → p2 first.
        assert_eq!(projects[0].name, "Named Project");
        assert_eq!(projects[0].sessions, 0);
        assert_eq!(projects[0].last_active_ms, Some(900));

        assert_eq!(
            projects[1].name, "live-app",
            "falls back to the folder name"
        );
        assert_eq!(projects[1].path, "C:/work/live-app");
        assert_eq!(projects[1].sessions, 2);
        assert_eq!(projects[1].last_active_ms, Some(3000));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Real-machine proof against this user's OpenCode data. Ignored in CI.
    #[test]
    #[ignore]
    fn reads_the_local_opencode_database() {
        let db = db_path().expect("OpenCode database on this machine");
        let projects = read_projects(&db).unwrap();
        println!("{} projects from {}", projects.len(), db.display());
        for p in projects.iter().take(5) {
            println!("  {} ({} sessions) {}", p.name, p.sessions, p.path);
        }
        assert!(!projects.is_empty(), "expected at least one project");
    }

    #[test]
    fn a_missing_database_is_an_error_not_an_empty_list() {
        let missing = Path::new("C:/definitely/not/here/opencode.db");
        assert!(read_projects(missing).is_err());
    }
}
