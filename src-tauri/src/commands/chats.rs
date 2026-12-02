//! One index of every AI chat this machine keeps locally.
//!
//! Five tools, five different stores: Claude Code's JSONL transcripts, OpenCode's
//! SQLite database, Qoder's `main.sqlite`, Freebuff's chat folders and Cursor's
//! `cursorDiskKV`. This module reads them all **read-only** and normalises them
//! into one list, so the Chats page does not need to know any of that.
//!
//! Credential tables, settings and account data are never queried. A tool whose
//! store is missing or unreadable reports why — it never shows fabricated chats.

use crate::commands::{archiver, blocking, opencode, tool_report};
use crate::doctor::{claude, paths};
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A single tool can have thousands of old sessions; the page needs the newest
/// ones to be useful, not the whole archive.
const MAX_PER_TOOL: usize = 200;
const MAX_MESSAGES: usize = 1_000;

/// (id, label) in the order the page shows them.
const TOOLS: [(&str, &str); 5] = [
    ("claude", "Claude Code"),
    ("opencode", "OpenCode"),
    ("qoder", "Qoder"),
    ("freebuff", "Freebuff"),
    ("cursor", "Cursor"),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatToolDto {
    pub id: String,
    pub label: String,
    pub installed: bool,
    /// Chats found on disk, before the per-tool display cap.
    pub sessions: u64,
    /// Why the list is empty or partial, in the user's terms.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSessionDto {
    pub tool: String,
    pub tool_label: String,
    /// Tool-scoped id, passed back verbatim to `chat_transcript`.
    pub id: String,
    pub title: String,
    pub project: Option<String>,
    pub path: Option<String>,
    /// `None` when the store does not record it cheaply.
    pub messages: Option<u64>,
    pub updated_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageDto {
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatIndexDto {
    pub tools: Vec<ChatToolDto>,
    pub sessions: Vec<ChatSessionDto>,
}

// --- shared helpers ---------------------------------------------------------

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn mtime_ms(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as u64)
}

fn shorten(text: &str, max: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let cut: String = trimmed.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn qoder_db() -> Option<PathBuf> {
    appdata()
        .map(|base| base.join("com.qoder.app.stable").join("main.sqlite"))
        .filter(|path| path.is_file())
}

/// Freebuff's CLI data lives beside its executable (`~/.config/manicode`).
fn freebuff_projects() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|home| home.join(".config")))?;
    let projects = base.join("manicode").join("projects");
    projects.is_dir().then_some(projects)
}

fn cursor_global_state() -> Option<PathBuf> {
    appdata()
        .map(|base| {
            base.join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb")
        })
        .filter(|path| path.is_file())
}

fn read_only(path: &Path) -> AppResult<rusqlite::Connection> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| AppError::Shell(format!("Could not open {}: {e}", path.display())))?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(2_000));
    Ok(conn)
}

fn valid_key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ' '))
}

// --- Claude Code ------------------------------------------------------------

fn claude_sessions() -> (Vec<ChatSessionDto>, Option<String>) {
    let Some(dir) = paths::claude_projects_dir() else {
        return (Vec::new(), Some("No home folder was found.".into()));
    };
    if !dir.is_dir() {
        return (
            Vec::new(),
            Some("Claude Code has not recorded any chats on this machine yet.".into()),
        );
    }
    let mut out = Vec::new();
    let mut note = None;
    match claude::list_projects() {
        Ok(projects) => {
            for project in projects {
                match claude::sessions(&project.dir_name) {
                    Ok(sessions) => {
                        for session in sessions {
                            out.push(ChatSessionDto {
                                tool: "claude".into(),
                                tool_label: "Claude Code".into(),
                                id: format!("{}/{}", project.dir_name, session.file),
                                title: if session.title == "—" {
                                    "Untitled chat".into()
                                } else {
                                    session.title
                                },
                                project: Some(project.display_name.clone()),
                                path: project.real_path.clone(),
                                messages: None,
                                updated_ms: (session.epoch > 0).then_some(session.epoch * 1_000),
                            });
                        }
                    }
                    Err(error) => {
                        note.get_or_insert_with(|| format!("Could not read a project: {error}"));
                    }
                }
            }
        }
        Err(error) => note = Some(format!("Could not read Claude's chats: {error}")),
    }
    (out, note)
}

fn claude_transcript(id: &str) -> AppResult<Vec<ChatMessageDto>> {
    let (dir_name, file) = id
        .split_once('/')
        .ok_or_else(|| AppError::InvalidName("bad Claude chat id".into()))?;
    Ok(claude::chat_messages(dir_name, file)?
        .into_iter()
        .map(|message| ChatMessageDto {
            role: message.role,
            text: message.text,
        })
        .collect())
}

// --- OpenCode ---------------------------------------------------------------

fn opencode_chats() -> (Vec<ChatSessionDto>, Option<String>) {
    match opencode::session_index() {
        Ok(projects) => {
            let mut out = Vec::new();
            for (project, sessions) in projects {
                for (session, messages) in sessions {
                    out.push(ChatSessionDto {
                        tool: "opencode".into(),
                        tool_label: "OpenCode".into(),
                        id: session.id,
                        title: session.title,
                        project: Some(project.name.clone()),
                        path: Some(project.path.clone()),
                        messages: Some(messages),
                        updated_ms: session.updated_ms,
                    });
                }
            }
            (out, None)
        }
        Err(error) => (
            Vec::new(),
            Some(format!("Could not read OpenCode's sessions: {error}")),
        ),
    }
}

// --- Qoder ------------------------------------------------------------------

/// Qoder stores each turn as a `payload_json` envelope; only `text` parts are
/// conversation. Thinking, hook and tool parts are skipped.
fn parse_qoder_message(role: &str, payload: &str) -> Option<ChatMessageDto> {
    if role != "user" && role != "assistant" {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    let parts = value.get("parts")?.as_array()?;
    let text = parts
        .iter()
        .filter(|part| part.get("type").and_then(|kind| kind.as_str()) == Some("text"))
        .filter_map(|part| part.get("text").and_then(|text| text.as_str()))
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.is_empty() {
        return None;
    }
    Some(ChatMessageDto {
        role: role.to_string(),
        text,
    })
}

fn qoder_chats() -> (Vec<ChatSessionDto>, Option<String>) {
    let Some(db) = qoder_db() else {
        return (
            Vec::new(),
            Some("Qoder's database has not been created on this machine yet.".into()),
        );
    };
    let read = || -> Result<Vec<ChatSessionDto>, String> {
        let conn = read_only(&db).map_err(|error| error.to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT s.session_id, s.title, s.cwd, s.updated_at, s.created_at,
                        (SELECT COUNT(*) FROM chat_session_messages m
                         WHERE m.session_id = s.session_id AND m.role IN ('user', 'assistant'))
                 FROM chat_sessions s
                 WHERE s.deleted_at IS NULL
                 ORDER BY s.updated_at DESC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok(ChatSessionDto {
                    tool: "qoder".into(),
                    tool_label: "Qoder".into(),
                    id: row.get::<_, String>(0)?,
                    title: row.get::<_, String>(1)?,
                    project: row
                        .get::<_, Option<String>>(2)?
                        .map(|cwd| tool_report::project_name(&cwd)),
                    path: row.get::<_, Option<String>>(2)?,
                    messages: row
                        .get::<_, Option<i64>>(5)?
                        .map(|count| count.max(0) as u64),
                    updated_ms: row
                        .get::<_, Option<i64>>(3)?
                        .or_else(|| row.get::<_, Option<i64>>(4).ok().flatten())
                        .map(|ms| ms as u64),
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    };
    match read() {
        Ok(sessions) => (sessions, None),
        Err(error) => (
            Vec::new(),
            Some(format!("Could not read Qoder's chats: {error}")),
        ),
    }
}

fn qoder_transcript(id: &str) -> AppResult<Vec<ChatMessageDto>> {
    if !valid_key(id) {
        return Err(AppError::InvalidName("bad Qoder chat id".into()));
    }
    let db = qoder_db().ok_or_else(|| AppError::NotFound("Qoder has no database here".into()))?;
    let conn = read_only(&db)?;
    let mut statement = conn
        .prepare(
            "SELECT role, payload_json FROM chat_session_messages
             WHERE session_id = ?1 AND role IN ('user', 'assistant')
             ORDER BY sequence ASC",
        )
        .map_err(|e| AppError::Shell(format!("Could not read Qoder's chat: {e}")))?;
    let rows = statement
        .query_map([id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| AppError::Shell(format!("Could not read Qoder's chat: {e}")))?;
    Ok(rows
        .filter_map(Result::ok)
        .filter_map(|(role, payload)| parse_qoder_message(&role, &payload))
        .collect())
}

// --- Freebuff ---------------------------------------------------------------

/// Freebuff's `chat-messages.json`: user turns in `content`, assistant text in
/// `text` blocks. Reasoning blocks are thinking, not the answer.
fn parse_freebuff_messages(raw: &str) -> Vec<ChatMessageDto> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(messages) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for message in messages {
        let variant = message.get("variant").and_then(|value| value.as_str());
        match variant {
            Some("user") => {
                let text = message
                    .get("content")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .trim();
                if !text.is_empty() {
                    out.push(ChatMessageDto {
                        role: "user".into(),
                        text: text.to_string(),
                    });
                }
            }
            Some("ai") => {
                let blocks = message
                    .get("blocks")
                    .and_then(|value| value.as_array())
                    .cloned()
                    .unwrap_or_default();
                let text = blocks
                    .iter()
                    .filter(|block| block.get("type").and_then(|v| v.as_str()) == Some("text"))
                    .filter(|block| {
                        matches!(
                            block.get("textType").and_then(|v| v.as_str()),
                            None | Some("text")
                        )
                    })
                    .filter_map(|block| block.get("content").and_then(|v| v.as_str()))
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !text.is_empty() {
                    out.push(ChatMessageDto {
                        role: "assistant".into(),
                        text,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

fn freebuff_chats() -> (Vec<ChatSessionDto>, Option<String>) {
    let Some(root) = freebuff_projects() else {
        return (
            Vec::new(),
            Some("Freebuff has no local chat folders on this machine yet.".into()),
        );
    };
    let mut out = Vec::new();
    let Ok(projects) = std::fs::read_dir(&root) else {
        return (
            Vec::new(),
            Some("Freebuff's chat folders could not be read.".into()),
        );
    };
    for project in projects.flatten() {
        let project_path = project.path();
        if !project_path.is_dir() {
            continue;
        }
        let project_name = project.file_name().to_string_lossy().to_string();
        let chats_dir = project_path.join("chats");
        let Ok(chats) = std::fs::read_dir(&chats_dir) else {
            continue;
        };
        for chat in chats.flatten() {
            let chat_dir = chat.path();
            let messages_file = chat_dir.join("chat-messages.json");
            if !messages_file.is_file() {
                continue;
            }
            let meta = read_json(&chat_dir.join("chat-meta.json"));
            let first_prompt = meta
                .as_ref()
                .and_then(|meta| meta.get("firstPrompt"))
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let folder_name = chat.file_name().to_string_lossy().to_string();
            let title = if first_prompt.trim().is_empty() {
                folder_name.clone()
            } else {
                shorten(first_prompt, 90)
            };
            out.push(ChatSessionDto {
                tool: "freebuff".into(),
                tool_label: "Freebuff".into(),
                id: chat_dir.to_string_lossy().to_string(),
                title,
                project: Some(project_name.clone()),
                path: None,
                messages: meta
                    .as_ref()
                    .and_then(|meta| meta.get("messageCount"))
                    .and_then(|value| value.as_u64()),
                updated_ms: meta
                    .as_ref()
                    .and_then(|meta| meta.get("messagesMtimeMs"))
                    .and_then(|value| {
                        value
                            .as_u64()
                            .or_else(|| value.as_f64().map(|ms| ms as u64))
                    })
                    .or_else(|| mtime_ms(&messages_file)),
            });
        }
    }
    (out, None)
}

fn freebuff_transcript(id: &str) -> AppResult<Vec<ChatMessageDto>> {
    let root = freebuff_projects()
        .ok_or_else(|| AppError::NotFound("Freebuff has no chat folders here".into()))?;
    let requested = std::fs::canonicalize(id)
        .map_err(|_| AppError::NotFound("That Freebuff chat no longer exists".into()))?;
    let root = std::fs::canonicalize(&root)
        .map_err(|_| AppError::NotFound("Freebuff's chat folders are missing".into()))?;
    // The id comes from the frontend, so it must resolve inside Freebuff's own
    // chat tree before anything is read.
    if !requested.starts_with(&root) || !requested.is_dir() {
        return Err(AppError::Forbidden(
            "That path is not a Freebuff chat folder".into(),
        ));
    }
    let text = std::fs::read_to_string(requested.join("chat-messages.json"))
        .map_err(|e| AppError::Io(format!("Could not read the chat: {e}")))?;
    let mut messages = parse_freebuff_messages(&text);
    if messages.len() > MAX_MESSAGES {
        messages.drain(..messages.len() - MAX_MESSAGES);
    }
    Ok(messages)
}

// --- Cursor -----------------------------------------------------------------

/// Lexical `richText` documents keep their plain text in nested `text` fields.
fn collect_rich_text(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(text) = map.get("text").and_then(|value| value.as_str()) {
                if !text.trim().is_empty() {
                    out.push_str(text);
                }
            }
            for (key, child) in map {
                if key != "text" {
                    collect_rich_text(child, out);
                }
            }
        }
        serde_json::Value::Array(children) => {
            for child in children {
                collect_rich_text(child, out);
            }
        }
        _ => {}
    }
}

fn cursor_bubble(message: &serde_json::Value) -> Option<ChatMessageDto> {
    let role = match message.get("type") {
        Some(serde_json::Value::Number(number)) => number.as_i64(),
        Some(serde_json::Value::String(text)) => text.parse::<i64>().ok(),
        _ => None,
    }?;
    let role = match role {
        1 => "user",
        2 => "assistant",
        _ => return None,
    };
    let plain = message
        .get("text")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let text = if plain.is_empty() {
        let mut collected = String::new();
        if let Some(rich) = message.get("richText").and_then(|value| value.as_str()) {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(rich) {
                collect_rich_text(&parsed, &mut collected);
            }
        }
        collected.trim().to_string()
    } else {
        plain
    };
    if text.is_empty() {
        return None;
    }
    Some(ChatMessageDto {
        role: role.to_string(),
        text,
    })
}

/// Composer-id → (project name, folder) from Cursor's per-workspace storage.
fn cursor_project_map() -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    let Some(storage) =
        appdata().map(|base| base.join("Cursor").join("User").join("workspaceStorage"))
    else {
        return map;
    };
    let Ok(entries) = std::fs::read_dir(storage) else {
        return map;
    };
    for entry in entries.flatten() {
        let folder = read_json(&entry.path().join("workspace.json"))
            .and_then(|value| {
                value
                    .get("folder")
                    .and_then(|folder| folder.as_str())
                    .map(str::to_string)
            })
            .map(|uri| tool_report::display_path(&tool_report::decode_file_uri(&uri)));
        let Some(folder) = folder else {
            continue;
        };
        let name = tool_report::project_name(&folder);
        let conn = match read_only(&entry.path().join("state.vscdb")) {
            Ok(conn) => conn,
            Err(_) => continue,
        };
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM ItemTable WHERE key = 'composer.composerData'",
                [],
                |row| row.get(0),
            )
            .ok();
        let Some(raw) = raw else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(composers) = value.get("allComposers").and_then(|value| value.as_array()) else {
            continue;
        };
        for composer in composers {
            if let Some(id) = composer.get("composerId").and_then(|value| value.as_str()) {
                map.insert(id.to_string(), (name.clone(), folder.clone()));
            }
        }
    }
    map
}

fn cursor_chats() -> (Vec<ChatSessionDto>, Option<String>) {
    let Some(db) = cursor_global_state() else {
        return (
            Vec::new(),
            Some("Cursor has no chat database on this machine yet.".into()),
        );
    };
    let projects = cursor_project_map();
    let read = || -> Result<Vec<ChatSessionDto>, String> {
        let conn = read_only(&db).map_err(|error| error.to_string())?;
        let mut statement = conn
            .prepare("SELECT key, value FROM cursorDiskKV WHERE key LIKE 'composerData:%'")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| error.to_string())?;
        let mut out = Vec::new();
        for row in rows.flatten() {
            let (key, raw) = row;
            let Some(id) = key.strip_prefix("composerData:") else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            let headers = value
                .get("fullConversationHeadersOnly")
                .and_then(|value| value.as_array())
                .map(Vec::len)
                .unwrap_or(0);
            let name = value
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            // Empty composers litter the database; a chat needs either a name
            // or recorded turns.
            if headers == 0 && name.is_empty() {
                continue;
            }
            let mapped = projects.get(id);
            out.push(ChatSessionDto {
                tool: "cursor".into(),
                tool_label: "Cursor".into(),
                id: id.to_string(),
                title: if name.is_empty() {
                    "Untitled chat".into()
                } else {
                    shorten(&name, 90)
                },
                project: mapped.map(|(name, _)| name.clone()),
                path: mapped.map(|(_, path)| path.clone()),
                messages: Some(headers as u64),
                updated_ms: value
                    .get("lastUpdatedAt")
                    .and_then(|value| value.as_i64())
                    .or_else(|| value.get("createdAt").and_then(|value| value.as_i64()))
                    .filter(|ms| *ms > 0)
                    .map(|ms| ms as u64),
            });
        }
        Ok(out)
    };
    match read() {
        Ok(sessions) => (sessions, None),
        Err(error) => (
            Vec::new(),
            Some(format!("Could not read Cursor's chats: {error}")),
        ),
    }
}

fn cursor_transcript(id: &str) -> AppResult<Vec<ChatMessageDto>> {
    if !valid_key(id) {
        return Err(AppError::InvalidName("bad Cursor chat id".into()));
    }
    let db = cursor_global_state()
        .ok_or_else(|| AppError::NotFound("Cursor has no chat database here".into()))?;
    let conn = read_only(&db)?;
    let raw: String = conn
        .query_row(
            "SELECT value FROM cursorDiskKV WHERE key = ?1",
            [format!("composerData:{id}")],
            |row| row.get(0),
        )
        .map_err(|_| AppError::NotFound("That Cursor chat no longer exists".into()))?;
    let value: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| AppError::Parse(format!("Unreadable Cursor chat: {e}")))?;
    let headers = value
        .get("fullConversationHeadersOnly")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();

    let mut messages = Vec::new();
    for header in headers {
        let Some(bubble_id) = header.get("bubbleId").and_then(|value| value.as_str()) else {
            continue;
        };
        if !valid_key(bubble_id) {
            continue;
        }
        let own: Option<String> = conn
            .query_row(
                "SELECT value FROM cursorDiskKV WHERE key = ?1",
                [format!("bubbleId:{id}:{bubble_id}")],
                |row| row.get(0),
            )
            .ok();
        if let Some(own) = own {
            if let Ok(bubble) = serde_json::from_str::<serde_json::Value>(&own) {
                if let Some(message) = cursor_bubble(&bubble) {
                    messages.push(message);
                }
            }
        }
    }
    if messages.len() > MAX_MESSAGES {
        messages.drain(..messages.len() - MAX_MESSAGES);
    }
    Ok(messages)
}

// --- command surface --------------------------------------------------------

type ToolResult = (Vec<ChatSessionDto>, Option<String>);

fn collect() -> (HashMap<&'static str, ToolResult>, Vec<ChatToolDto>) {
    let mut results = HashMap::new();
    let mut sessions = Vec::new();

    type Reader = fn() -> ToolResult;
    let readers: Vec<(&'static str, Reader)> = vec![
        ("claude", claude_sessions),
        ("opencode", opencode_chats),
        ("qoder", qoder_chats),
        ("freebuff", freebuff_chats),
        ("cursor", cursor_chats),
    ];
    for (id, reader) in readers {
        let (found, note) = reader();
        sessions.extend(found.iter().cloned());
        results.insert(id, (found, note));
    }

    let installed = |id: &str| match id {
        "claude" => archiver::claude_installed(),
        "opencode" => opencode::installed(),
        "qoder" => crate::commands::qoder::installed(),
        "freebuff" => crate::commands::freebuff::installed(),
        "cursor" => crate::commands::cursor::installed(),
        _ => false,
    };

    let tools = TOOLS
        .iter()
        .map(|(id, label)| {
            let (found, note) = &results[id];
            let tool_installed = installed(id);
            let note = note.clone().or_else(|| {
                (!tool_installed).then(|| format!("{label} is not installed on this machine."))
            });
            ChatToolDto {
                id: (*id).to_string(),
                label: (*label).to_string(),
                installed: tool_installed,
                sessions: found.len() as u64,
                note,
            }
        })
        .collect();

    (results, tools)
}

pub fn index() -> ChatIndexDto {
    let (results, tools) = collect();
    let mut sessions: Vec<ChatSessionDto> = Vec::new();
    for (id, _) in TOOLS {
        let (mut found, _) = results.get(id).cloned().unwrap_or_default();
        found.sort_by_key(|session| std::cmp::Reverse(session.updated_ms));
        found.truncate(MAX_PER_TOOL);
        sessions.extend(found);
    }
    sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_ms));
    ChatIndexDto { tools, sessions }
}

pub fn transcript(tool: &str, id: &str) -> AppResult<Vec<ChatMessageDto>> {
    match tool {
        "claude" => claude_transcript(id),
        "opencode" => Ok(opencode::transcript(id)?
            .into_iter()
            .map(|message| ChatMessageDto {
                role: message.role,
                text: message.text,
            })
            .collect()),
        "qoder" => qoder_transcript(id),
        "freebuff" => freebuff_transcript(id),
        "cursor" => cursor_transcript(id),
        other => Err(AppError::Unsupported(format!("Unknown tool: {other}"))),
    }
}

#[tauri::command]
pub async fn chat_index() -> AppResult<ChatIndexDto> {
    blocking(|| Ok(index())).await
}

#[tauri::command]
pub async fn chat_transcript(tool: String, id: String) -> AppResult<Vec<ChatMessageDto>> {
    blocking(move || transcript(&tool, &id)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_qoder_text_parts_only() {
        let payload = r#"{"parts":[
            {"type":"thinking","text":"do not show"},
            {"type":"text","text":"first"},
            {"type":"tool","text":"tool output"},
            {"type":"text","text":"second"}
        ]}"#;
        let message = parse_qoder_message("assistant", payload).unwrap();
        assert_eq!(message.role, "assistant");
        assert_eq!(message.text, "first\n\nsecond");
        assert!(parse_qoder_message("system", payload).is_none());
        assert!(
            parse_qoder_message("user", r#"{"parts":[{"type":"text","text":"  "}]}"#).is_none()
        );
    }

    #[test]
    fn reads_freebuff_user_and_answer_blocks() {
        let raw = r#"[
          {"variant":"user","content":"make it faster","blocks":[]},
          {"variant":"ai","content":"","blocks":[
            {"type":"text","textType":"reasoning","content":"thinking"},
            {"type":"text","textType":"text","content":"Done."},
            {"type":"tool","content":"ignored"}
          ]},
          {"variant":"error","content":"boom"}
        ]"#;
        let messages = parse_freebuff_messages(raw);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "user");
        assert_eq!(messages[0].text, "make it faster");
        assert_eq!(messages[1].role, "assistant");
        assert_eq!(messages[1].text, "Done.");
        assert!(parse_freebuff_messages("not json").is_empty());
    }

    #[test]
    fn reads_cursor_bubbles_from_text_or_rich_text() {
        let bubble = serde_json::json!({"type": 1, "text": "hello"});
        assert_eq!(cursor_bubble(&bubble).unwrap().text, "hello");
        let rich = serde_json::json!({
            "type": "2",
            "text": "",
            "richText": "{\"root\":{\"children\":[{\"text\":\"answer\"}]}}"
        });
        let message = cursor_bubble(&rich).unwrap();
        assert_eq!(message.role, "assistant");
        assert_eq!(message.text, "answer");
        assert!(cursor_bubble(&serde_json::json!({"type": 3, "text": "x"})).is_none());
    }

    #[test]
    fn rejects_foreign_tool_names_and_bad_ids() {
        assert!(transcript("not-a-tool", "x").is_err());
        assert!(transcript("qoder", "bad/id").is_err());
        assert!(transcript("cursor", "a:b").is_err());
    }

    /// Real-machine proof: prints the index and one transcript per tool.
    #[test]
    #[ignore]
    fn reads_real_chats_on_this_machine() {
        let index = index();
        for tool in &index.tools {
            println!(
                "{:12} installed={} sessions={} note={:?}",
                tool.label, tool.installed, tool.sessions, tool.note
            );
        }
        for tool in &index.tools {
            let Some(session) = index
                .sessions
                .iter()
                .find(|session| session.tool == tool.id)
            else {
                continue;
            };
            match transcript(&session.tool, &session.id) {
                Ok(messages) => {
                    println!(
                        "{} :: {} ({} messages, {} with text)",
                        session.tool,
                        session.title,
                        messages.len(),
                        messages.iter().filter(|m| !m.text.is_empty()).count()
                    );
                    for message in messages.iter().take(2) {
                        println!(
                            "  {}: {}",
                            message.role,
                            message.text.chars().take(100).collect::<String>()
                        );
                    }
                }
                Err(error) => println!("{} :: {} failed: {error}", session.tool, session.title),
            }
        }
    }
}
