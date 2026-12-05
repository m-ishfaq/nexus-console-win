//! Local state of the installed AI tools (Qoder, Cursor, Freebuff).
//!
//! One report shape for three tools, each filled from the only source that
//! actually holds the data: Qoder's `main.sqlite`, Cursor's workspace folder
//! index, and Freebuff's CLI (which keeps nothing on disk). Anything a tool
//! does not expose is reported as `None` with a note — never invented.

use crate::commands::{blocking, hidden_command, on_path};
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolFileDto {
    pub label: String,
    pub path: String,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolProjectDto {
    pub name: String,
    pub path: String,
    /// Known only where the tool records it (Qoder sessions).
    pub sessions: Option<i64>,
    pub last_used_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolReportDto {
    pub id: String,
    pub label: String,
    pub installed: bool,
    pub cli_path: Option<String>,
    pub version: Option<String>,
    pub data_files: Vec<ToolFileDto>,
    pub projects: Vec<ToolProjectDto>,
    /// Why something is missing, in the user's terms.
    pub note: Option<String>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn file_entry(label: &str, path: &Path) -> Option<ToolFileDto> {
    let metadata = std::fs::metadata(path).ok()?;
    Some(ToolFileDto {
        label: label.to_string(),
        path: path.to_string_lossy().to_string(),
        size_bytes: if metadata.is_file() {
            Some(metadata.len())
        } else {
            None
        },
    })
}

fn is_script(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// `--version` of a CLI, run hidden. `None` when it isn't there or doesn't answer.
fn cli_version(binary: &Path) -> Option<String> {
    let text = if is_script(binary) {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut command = std::process::Command::new("cmd");
            command.raw_arg("/C");
            command.raw_arg(format!("\"\"{}\" --version\"", binary.display()));
            let out = command.creation_flags(0x0800_0000).output().ok()?;
            String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr)
        }
        #[cfg(not(windows))]
        {
            let out = hidden_command(binary).arg("--version").output().ok()?;
            String::from_utf8_lossy(&out.stdout).to_string()
        }
    } else {
        let out = hidden_command(binary).arg("--version").output().ok()?;
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr)
    };
    first_version(&text)
}

fn first_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|token| token.trim_start_matches(['v', 'V']))
        .map(|token| token.trim_matches(|c: char| !(c.is_ascii_digit() || c == '.')))
        .find(|token| {
            token.contains('.')
                && token.starts_with(|c: char| c.is_ascii_digit())
                && token.ends_with(|c: char| c.is_ascii_digit())
        })
        .map(str::to_string)
}

pub(crate) fn project_name(path: &str) -> String {
    let name = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .find(|segment| !segment.is_empty())
        .unwrap_or("");
    if name.is_empty() {
        path.to_string()
    } else {
        name.to_string()
    }
}

/// Cursor writes `file:///c%3A/path` in `workspace.json`.
pub(crate) fn decode_file_uri(uri: &str) -> String {
    let had_scheme = uri.starts_with("file://");
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &raw[i + 1..i + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let text = String::from_utf8_lossy(&out).to_string();
    let bytes = text.as_bytes();
    // `file:///c:/…` — a Windows drive keeps one extra slash before the letter.
    if bytes.len() > 2 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        text[1..].to_string()
    }
    // `file://wsl.localhost/Ubuntu/…` — a host, i.e. a UNC path, not a local one.
    else if had_scheme && !text.starts_with('/') {
        format!("//{text}")
    } else {
        text
    }
}

/// Windows tools write separators either way; show one shape.
pub(crate) fn display_path(path: &str) -> String {
    #[cfg(windows)]
    {
        path.replace('/', "\\")
    }
    #[cfg(not(windows))]
    {
        path.to_string()
    }
}

fn qoder_report() -> ToolReportDto {
    let db = appdata().map(|base| base.join("com.qoder.app.stable").join("main.sqlite"));
    let cli = on_path(&["qoder.exe", "qoder.cmd"]);
    let mut report = ToolReportDto {
        id: "qoder".into(),
        label: "Qoder".into(),
        installed: crate::commands::qoder::installed(),
        cli_path: cli.as_ref().map(|path| path.display().to_string()),
        version: cli.as_deref().and_then(cli_version),
        data_files: db
            .as_deref()
            .and_then(|path| file_entry("Qoder database", path))
            .into_iter()
            .collect(),
        projects: Vec::new(),
        note: None,
    };

    let Some(db) = db.filter(|path| path.is_file()) else {
        report.note = Some("Qoder's database has not been created on this machine yet.".into());
        return report;
    };

    // Sessions carry the working directory, so they are the project list;
    // the `workspaces` table is empty on installs that only used the editor.
    let query = || -> Result<Vec<ToolProjectDto>, rusqlite::Error> {
        let conn = rusqlite::Connection::open_with_flags(
            &db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let _ = conn.busy_timeout(std::time::Duration::from_millis(1_500));
        let mut statement = conn.prepare(
            "SELECT cwd, count(*) AS sessions, max(updated_at)
             FROM chat_sessions
             WHERE deleted_at IS NULL AND cwd IS NOT NULL AND cwd <> ''
             GROUP BY cwd
             ORDER BY sessions DESC, max(updated_at) DESC
             LIMIT 100",
        )?;
        let rows = statement.query_map([], |row| {
            let cwd: String = row.get(0)?;
            Ok(ToolProjectDto {
                name: project_name(&cwd),
                path: cwd,
                sessions: row.get::<_, Option<i64>>(1)?,
                last_used_ms: row.get::<_, Option<i64>>(2)?.map(|ms| ms as u64),
            })
        })?;
        rows.collect()
    };

    match query() {
        Ok(projects) => report.projects = projects,
        Err(error) => report.note = Some(format!("Could not read Qoder's sessions: {error}")),
    }
    if report.projects.is_empty() && report.note.is_none() {
        report.note = Some("Qoder has no recorded sessions yet.".into());
    }
    report
}

fn cursor_report() -> ToolReportDto {
    let workspace_storage =
        appdata().map(|base| base.join("Cursor").join("User").join("workspaceStorage"));
    let state_db = appdata().map(|base| {
        base.join("Cursor")
            .join("User")
            .join("globalStorage")
            .join("state.vscdb")
    });

    let mut report = ToolReportDto {
        id: "cursor".into(),
        label: "Cursor".into(),
        installed: crate::commands::cursor::installed(),
        cli_path: on_path(&["cursor.exe", "cursor.cmd"]).map(|path| path.display().to_string()),
        // Cursor ships no readable version file in its app directory, so the
        // version is left empty rather than guessed.
        version: None,
        data_files: state_db
            .as_deref()
            .and_then(|path| file_entry("Chat state", path))
            .into_iter()
            .collect(),
        projects: Vec::new(),
        note: None,
    };

    let Some(storage) = workspace_storage.filter(|path| path.is_dir()) else {
        report.note = Some("Cursor has no workspace history on this machine yet.".into());
        return report;
    };

    let Ok(entries) = std::fs::read_dir(&storage) else {
        report.note = Some("Cursor's workspace folder could not be read.".into());
        return report;
    };

    let mut seen = std::collections::HashSet::new();
    for entry in entries.flatten() {
        let workspace_json = entry.path().join("workspace.json");
        let Ok(text) = std::fs::read_to_string(&workspace_json) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(folder) = value.get("folder").and_then(|v| v.as_str()) else {
            continue;
        };
        let path = display_path(&decode_file_uri(folder));
        if path.is_empty() {
            continue;
        }
        if !seen.insert(path.clone()) {
            continue;
        }
        let last_used_ms = std::fs::metadata(&workspace_json)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        report.projects.push(ToolProjectDto {
            name: project_name(&path),
            path,
            sessions: None,
            last_used_ms,
        });
    }

    report
        .projects
        .sort_by_key(|project| std::cmp::Reverse(project.last_used_ms));
    if report.projects.is_empty() && report.note.is_none() {
        report.note = Some("Cursor has not opened a folder yet.".into());
    }
    report
}

fn freebuff_report() -> ToolReportDto {
    let cli = on_path(&["freebuff.exe", "freebuff.cmd"]);
    let mut data_files = Vec::new();
    if let Some(home) = home() {
        for (label, path) in [
            ("Config", home.join(".freebuff")),
            ("Config", home.join(".config").join("freebuff")),
        ] {
            if let Some(entry) = file_entry(label, &path) {
                data_files.push(entry);
                break;
            }
        }
    }
    if let Some(base) = appdata() {
        if let Some(entry) = file_entry("App data", &base.join("freebuff")) {
            data_files.push(entry);
        }
    }

    ToolReportDto {
        id: "freebuff".into(),
        label: "Freebuff".into(),
        installed: crate::commands::freebuff::installed(),
        cli_path: cli.as_ref().map(|path| path.display().to_string()),
        version: cli.as_deref().and_then(cli_version),
        data_files,
        projects: Vec::new(),
        note: Some(
            "Freebuff keeps no project list on disk — its sessions live with the service, not this machine."
                .into(),
        ),
    }
}

pub fn report(id: &str) -> AppResult<ToolReportDto> {
    match id {
        "qoder" => Ok(qoder_report()),
        "cursor" => Ok(cursor_report()),
        "freebuff" => Ok(freebuff_report()),
        other => Err(AppError::NotFound(format!("Unknown tool: {other}"))),
    }
}

#[tauri::command]
pub async fn tool_report(id: String) -> AppResult<ToolReportDto> {
    blocking(move || report(&id)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_cursor_file_uris() {
        assert_eq!(
            decode_file_uri("file:///c%3A/xampp/htdocs/app"),
            "c:/xampp/htdocs/app"
        );
        assert_eq!(decode_file_uri("file:///Users/me/proj"), "/Users/me/proj");
        assert_eq!(decode_file_uri("plain/path"), "plain/path");
        // A stray % that isn't an escape stays literal.
        assert_eq!(decode_file_uri("file:///c%2G/odd"), "/c%2G/odd");
        // A host in the URI is a UNC path, not a local absolute path.
        assert_eq!(
            decode_file_uri("file://wsl.localhost/Ubuntu/home/me/app"),
            "//wsl.localhost/Ubuntu/home/me/app"
        );
    }

    #[test]
    fn shows_paths_with_one_separator() {
        #[cfg(windows)]
        assert_eq!(display_path("c:/xampp/app"), "c:\\xampp\\app");
        #[cfg(not(windows))]
        assert_eq!(display_path("/home/me/app"), "/home/me/app");
    }

    #[test]
    fn names_projects_from_their_last_segment() {
        assert_eq!(project_name(r"C:\Users\me\proj"), "proj");
        assert_eq!(project_name("/home/me/app"), "app");
        assert_eq!(project_name(""), "");
    }

    #[test]
    fn reads_versions_from_cli_output() {
        assert_eq!(first_version("0.2.36\n"), Some("0.2.36".into()));
        assert_eq!(first_version("qoder v1.4.2 (beta)"), Some("1.4.2".into()));
        assert_eq!(first_version("no version"), None);
    }

    #[test]
    fn unknown_tool_is_an_error() {
        assert!(report("not-a-tool").is_err());
    }

    /// Real-machine proof. Ignored in CI.
    #[test]
    #[ignore]
    fn reports_real_tools_on_this_machine() {
        for id in ["qoder", "cursor", "freebuff"] {
            let report = report(id).expect(id);
            println!(
                "{id}: installed={} version={:?} projects={} note={:?}",
                report.installed,
                report.version,
                report.projects.len(),
                report.note
            );
            for project in report.projects.iter().take(3) {
                println!(
                    "  {} {:?} sessions={:?}",
                    project.name, project.path, project.sessions
                );
            }
        }
    }
}
