//! Database export and import.
//!
//! Two rules shape this module:
//!
//! 1. **Nothing is invented.** An export renders what the engine returned, in
//!    the engine's own dialect, so the file can be replayed with the engine's
//!    own client (`sqlite3 dump.sql`, `mysql db < dump.sql`, `mongoimport`).
//!    When a tool the export depends on is missing, the command fails with a
//!    typed error instead of writing a half-schema file.
//! 2. **Import is guarded in Rust.** An import can drop tables, so the file is
//!    scanned for destructive statements and confirmed natively before a single
//!    byte reaches the engine. The frontend cannot skip that gate.

use crate::commands::database::{is_destructive, quote_identifier, read_only};
use crate::commands::database_servers::{
    cli_or_error, mysql_identifier, mysql_query, parse_mysql_batch,
};
use crate::commands::{blocking, hidden_command};
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// A dump bigger than this is not read into memory for scanning; the import is
/// then confirmed with a warning that it could not be inspected.
const MAX_SCAN_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Sql,
    Csv,
    Json,
}

impl ExportFormat {
    fn parse(raw: &str) -> AppResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "sql" => Ok(Self::Sql),
            "csv" => Ok(Self::Csv),
            "json" => Ok(Self::Json),
            other => Err(AppError::InvalidName(format!(
                "Unknown export format: {other}"
            ))),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Sql => "sql",
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }

    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Sql => ("SQL dump", &["sql"]),
            Self::Csv => ("CSV", &["csv"]),
            Self::Json => ("JSON", &["json"]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferResultDto {
    /// Where the export was written, or the import file that was read.
    pub path: String,
    pub bytes: u64,
    /// Statements found in an import (0 for an export).
    pub statements: u64,
    /// Destructive statements the import contained, when it contained any.
    pub destructive: u64,
}

// ---------------------------------------------------------------------------
// Dialogs (native, so no `plugin-dialog` JS dependency is needed)
// ---------------------------------------------------------------------------

fn pick_save(app: &tauri::AppHandle, name: &str, format: ExportFormat) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let (label, extensions) = format.filter();
    app.dialog()
        .file()
        .set_title("Export database")
        .set_file_name(name)
        .add_filter(label, extensions)
        .add_filter("All files", &["*"])
        .blocking_save_file()
        .and_then(|file| file.into_path().ok())
}

fn pick_open(app: &tauri::AppHandle, title: &str, formats: &[(&str, &[&str])]) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = app.dialog().file().set_title(title);
    for (label, extensions) in formats {
        dialog = dialog.add_filter(*label, extensions);
    }
    dialog
        .add_filter("All files", &["*"])
        .blocking_pick_file()
        .and_then(|file| file.into_path().ok())
}

// ---------------------------------------------------------------------------
// Statement scanning (quote- and comment-aware)
// ---------------------------------------------------------------------------

/// Split SQL text into statements on `;`, ignoring semicolons inside quotes,
/// backtick identifiers and comments. Good enough to audit a dump; the engine
/// still parses the file itself.
pub(super) fn split_statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut chars = sql.chars().peekable();
    let mut quote: Option<char> = None;

    while let Some(character) = chars.next() {
        if let Some(active) = quote {
            current.push(character);
            if character == active {
                // A doubled quote is an escaped quote, not the end.
                if chars.peek() == Some(&active) {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                } else {
                    quote = None;
                }
            } else if active != '`' && character == '\\' {
                // MySQL's backslash escaping inside string literals.
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            continue;
        }

        match character {
            '\'' | '"' | '`' => {
                quote = Some(character);
                current.push(character);
            }
            '-' if chars.peek() == Some(&'-') => {
                // Line comment: copy through to the newline.
                current.push(character);
                for next in chars.by_ref() {
                    current.push(next);
                    if next == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                current.push(character);
                while let Some(next) = chars.next() {
                    current.push(next);
                    if next == '*' && chars.peek() == Some(&'/') {
                        current.push(chars.next().unwrap_or('/'));
                        break;
                    }
                }
            }
            ';' => {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    statements.push(trimmed.to_string());
                }
                current.clear();
            }
            _ => current.push(character),
        }
    }

    let tail = current.trim();
    if !tail.is_empty() {
        statements.push(tail.to_string());
    }
    statements
}

/// Statements in a file that can remove or restructure data.
pub(super) fn destructive_statements(statements: &[String]) -> Vec<String> {
    statements
        .iter()
        .filter(|statement| is_destructive(statement))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// SQLite dump
// ---------------------------------------------------------------------------

fn sqlite_text(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn sqlite_literal(value: rusqlite::types::ValueRef<'_>) -> String {
    use rusqlite::types::ValueRef;
    match value {
        ValueRef::Null => "NULL".into(),
        ValueRef::Integer(number) => number.to_string(),
        ValueRef::Real(number) => {
            if number.is_finite() {
                number.to_string()
            } else {
                // SQLite stores these; only a CAST can read them back.
                format!(
                    "CAST({} AS REAL)",
                    if number > 0.0 { "1e999" } else { "-1e999" }
                )
            }
        }
        ValueRef::Text(bytes) => sqlite_text(&String::from_utf8_lossy(bytes)),
        ValueRef::Blob(bytes) => format!(
            "X'{}'",
            bytes
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<String>()
        ),
    }
}

fn sqlite_inserts(conn: &rusqlite::Connection, table: &str, out: &mut String) -> AppResult<u64> {
    let mut statement = conn
        .prepare(&format!("SELECT * FROM {}", quote_identifier(table)))
        .map_err(|e| AppError::Shell(format!("Could not read {table}: {e}")))?;
    let columns: Vec<String> = statement
        .column_names()
        .iter()
        .map(|name| quote_identifier(name))
        .collect();
    let mut rows = statement
        .query([])
        .map_err(|e| AppError::Shell(format!("Could not read {table}: {e}")))?;
    let mut written = 0u64;
    while let Some(row) = rows
        .next()
        .map_err(|e| AppError::Shell(format!("Could not read {table}: {e}")))?
    {
        let values: Vec<String> = (0..columns.len())
            .map(|index| {
                row.get_ref(index)
                    .map(sqlite_literal)
                    .unwrap_or_else(|_| "NULL".into())
            })
            .collect();
        out.push_str(&format!(
            "INSERT INTO {} ({}) VALUES ({});\n",
            quote_identifier(table),
            columns.join(", "),
            values.join(", ")
        ));
        written += 1;
    }
    Ok(written)
}

fn sqlite_user_version(conn: &rusqlite::Connection) -> u64 {
    conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .ok()
        .filter(|value| *value > 0)
        .map(|value| value as u64)
        .unwrap_or(0)
}

/// A replayable `.dump`: schema first, then data, all inside one transaction —
/// the same shape `sqlite3 .dump` produces, so either client can restore it.
pub fn dump_sqlite(path: &str, only_table: Option<&str>) -> AppResult<String> {
    let file = PathBuf::from(path);
    if !file.is_file() {
        return Err(AppError::NotFound(format!(
            "No database file at {}",
            file.display()
        )));
    }
    let conn =
        read_only(&file).map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;

    let mut schema = String::new();
    let mut objects: Vec<(String, String, Option<String>, String)> = Vec::new();
    {
        let mut statement = conn
            .prepare(
                "SELECT type, name, tbl_name, sql FROM sqlite_master \
                 WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' \
                 ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'index' THEN 1 \
                 WHEN 'trigger' THEN 2 ELSE 3 END, name",
            )
            .map_err(|e| AppError::Shell(format!("Could not read schema: {e}")))?;
        let mut rows = statement
            .query([])
            .map_err(|e| AppError::Shell(format!("Could not read schema: {e}")))?;
        while let Some(row) = rows
            .next()
            .map_err(|e| AppError::Shell(format!("Could not read schema: {e}")))?
        {
            objects.push((
                row.get::<_, String>(0).unwrap_or_default(),
                row.get::<_, String>(1).unwrap_or_default(),
                row.get::<_, Option<String>>(2).ok().flatten(),
                row.get::<_, String>(3).unwrap_or_default(),
            ));
        }
    }

    if let Some(table) = only_table {
        let exists = objects
            .iter()
            .any(|(kind, name, _, _)| kind == "table" && name == table);
        if !exists {
            return Err(AppError::NotFound(format!(
                "Table {table} is not in {}",
                file.display()
            )));
        }
    }

    let mut body = String::new();
    for (kind, name, table_name, sql) in &objects {
        let wanted = match only_table {
            None => true,
            // A table export also carries its own indexes and triggers, which
            // live in sqlite_master under tbl_name rather than their own name.
            Some(table) => {
                (kind == "table" && name == table)
                    || (table_name.as_deref() == Some(table) && kind != "table")
            }
        };
        if !wanted {
            continue;
        }
        // `sql` is the object's own statement, verbatim — never re-prefixed.
        schema.push_str(&format!("{};\n", sql.trim_end_matches(';')));
    }

    for (kind, name, _, _) in &objects {
        if kind != "table" || only_table.is_some_and(|table| name != table) {
            continue;
        }
        body.push_str(&format!("\n-- Data for {name}\n"));
        sqlite_inserts(&conn, name, &mut body)?;
    }

    let version = sqlite_user_version(&conn);
    let mut out = String::new();
    out.push_str(&format!(
        "-- Nexus Console SQLite dump\n-- Database: {}\n-- Tables: {}\n",
        file.display(),
        objects
            .iter()
            .filter(|(kind, _, _, _)| kind == "table")
            .count()
    ));
    out.push_str("PRAGMA foreign_keys=OFF;\nBEGIN TRANSACTION;\n");
    if version > 0 {
        out.push_str(&format!("PRAGMA user_version = {version};\n"));
    }
    out.push_str(&schema);
    out.push_str(&body);
    out.push_str("COMMIT;\n");
    Ok(out)
}

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

fn csv_field(value: Option<&str>) -> String {
    match value {
        None => String::new(),
        Some(text) => {
            if text.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", text.replace('"', "\"\""))
            } else {
                text.to_string()
            }
        }
    }
}

fn csv_document(columns: &[String], rows: &[Vec<Option<String>>]) -> String {
    let mut out = String::new();
    out.push_str(
        &columns
            .iter()
            .map(|column| csv_field(Some(column)))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in rows {
        out.push_str(
            &row.iter()
                .map(|cell| csv_field(cell.as_deref()))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

pub fn csv_sqlite(path: &str, table: &str) -> AppResult<String> {
    let conn = read_only(&PathBuf::from(path))
        .map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;
    let mut statement = conn
        .prepare(&format!("SELECT * FROM {}", quote_identifier(table)))
        .map_err(|e| AppError::Shell(format!("Could not read {table}: {e}")))?;
    let columns: Vec<String> = statement
        .column_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    let mut cursor = statement
        .query([])
        .map_err(|e| AppError::Shell(format!("Could not read {table}: {e}")))?;
    let mut rows = Vec::new();
    while let Some(row) = cursor
        .next()
        .map_err(|e| AppError::Shell(format!("Could not read {table}: {e}")))?
    {
        rows.push(
            (0..columns.len())
                .map(|index| match row.get_ref(index) {
                    Ok(rusqlite::types::ValueRef::Null) => None,
                    Ok(rusqlite::types::ValueRef::Blob(bytes)) => {
                        Some(format!("<{} bytes>", bytes.len()))
                    }
                    Ok(value) => Some(match value {
                        rusqlite::types::ValueRef::Integer(number) => number.to_string(),
                        rusqlite::types::ValueRef::Real(number) => number.to_string(),
                        rusqlite::types::ValueRef::Text(bytes) => {
                            String::from_utf8_lossy(bytes).to_string()
                        }
                        _ => String::new(),
                    }),
                    Err(_) => None,
                })
                .collect(),
        );
    }
    Ok(csv_document(&columns, &rows))
}

fn csv_mysql(binary: &Path, database: &str, table: &str) -> AppResult<String> {
    let query = format!(
        "SELECT * FROM {}.{}",
        mysql_identifier(database),
        mysql_identifier(table)
    );
    let stdout = mysql_query(binary, &query, false).map_err(AppError::Shell)?;
    let (columns, rows) = parse_mysql_batch(&stdout);
    Ok(csv_document(&columns, &rows))
}

// ---------------------------------------------------------------------------
// MySQL / MongoDB dumps through the engines' own tools
// ---------------------------------------------------------------------------

/// A CLI that sits next to the one we already found (XAMPP's `mysqldump.exe`
/// next to `mysql.exe`), falling back to PATH.
fn sibling_cli(found: &Path, names: &[&str]) -> Option<PathBuf> {
    if let Some(directory) = found.parent() {
        for name in names {
            let candidate = directory.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    crate::commands::on_path(names)
}

fn dump_mysql(mysql: &Path, database: &str, table: Option<&str>, target: &Path) -> AppResult<()> {
    let dump = sibling_cli(mysql, &["mysqldump.exe", "mysqldump"]).ok_or_else(|| {
        AppError::Unsupported(
            "mysqldump is not installed next to the MySQL client or on PATH, so Nexus cannot write a MySQL dump."
                .into(),
        )
    })?;
    let file = std::fs::File::create(target)
        .map_err(|e| AppError::Io(format!("Could not create {}: {e}", target.display())))?;
    let mut command = hidden_command(&dump);
    command
        .args([
            "--protocol=TCP",
            "-u",
            "root",
            // No --connect-timeout here: mysqldump does not accept it (the mysql
            // client does), and XAMPP's build rejects the whole run.
            // Consistent snapshot without locking a live database.
            "--single-transaction",
            "--skip-lock-tables",
            "--no-tablespaces",
            "--default-character-set=utf8mb4",
            database,
        ])
        .stdout(std::process::Stdio::from(file))
        .stderr(std::process::Stdio::piped());
    if let Some(table) = table {
        command.arg(table);
    }
    let output = command
        .output()
        .map_err(|e| AppError::Shell(format!("Could not run mysqldump: {e}")))?;
    if !output.status.success() {
        // A partial file is never left behind: the user is told why instead.
        let _ = std::fs::remove_file(target);
        let message = String::from_utf8_lossy(&output.stderr);
        let line = message
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("mysqldump failed");
        return Err(AppError::Shell(line.to_string()));
    }
    Ok(())
}

fn export_mongo(mongosh: &Path, database: &str, collection: &str, target: &Path) -> AppResult<()> {
    let tool = sibling_cli(mongosh, &["mongoexport.exe", "mongoexport"]).ok_or_else(|| {
        AppError::Unsupported(
            "mongoexport is not installed next to mongosh or on PATH, so Nexus cannot write a MongoDB export."
                .into(),
        )
    })?;
    let output = hidden_command(&tool)
        .args([
            &format!("--uri=mongodb://127.0.0.1:27017/{database}"),
            "--collection",
            collection,
            "--jsonArray",
            &format!("--out={}", target.display()),
        ])
        .output()
        .map_err(|e| AppError::Shell(format!("Could not run mongoexport: {e}")))?;
    if !output.status.success() {
        let _ = std::fs::remove_file(target);
        let message = String::from_utf8_lossy(&output.stderr);
        let line = message
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("mongoexport failed");
        return Err(AppError::Shell(line.to_string()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn suggested_name(database: &str, table: Option<&str>, format: ExportFormat) -> String {
    match table {
        Some(table) => format!("{database}-{table}.{}", format.extension()),
        None => format!("{database}.{}", format.extension()),
    }
}

fn safe_file_stem(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect()
}

#[tauri::command]
pub async fn database_export_sqlite(
    app: tauri::AppHandle,
    path: String,
    table: Option<String>,
    format: String,
) -> AppResult<Option<TransferResultDto>> {
    let format = ExportFormat::parse(&format)?;
    let name = Path::new(&path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "database".into());
    let suggested = suggested_name(&safe_file_stem(&name), table.as_deref(), format);
    if format == ExportFormat::Csv && table.is_none() {
        return Err(AppError::InvalidName(
            "Pick a table before exporting CSV — a CSV file holds one table.".into(),
        ));
    }

    tauri::async_runtime::spawn_blocking(move || {
        let Some(target) = pick_save(&app, &suggested, format) else {
            return Ok(None);
        };
        let content = match (format, table.as_deref()) {
            (ExportFormat::Sql, table) => dump_sqlite(&path, table)?,
            (ExportFormat::Csv, Some(table)) => csv_sqlite(&path, table)?,
            (ExportFormat::Json, _) => {
                return Err(AppError::Unsupported(
                    "SQLite exports as SQL or CSV.".into(),
                ))
            }
            (ExportFormat::Csv, None) => unreachable!("checked above"),
        };
        std::fs::write(&target, content.as_bytes())
            .map_err(|e| AppError::Io(format!("Could not write {}: {e}", target.display())))?;
        Ok(Some(TransferResultDto {
            path: target.to_string_lossy().into_owned(),
            bytes: content.len() as u64,
            statements: 0,
            destructive: 0,
        }))
    })
    .await
    .map_err(|e| AppError::Io(format!("task failed: {e}")))?
}

#[tauri::command]
pub async fn database_export_server(
    app: tauri::AppHandle,
    server_id: String,
    database: String,
    table: Option<String>,
    format: String,
) -> AppResult<Option<TransferResultDto>> {
    let format = ExportFormat::parse(&format)?;
    let suggested = suggested_name(&safe_file_stem(&database), table.as_deref(), format);

    tauri::async_runtime::spawn_blocking(move || {
        let Some(target) = pick_save(&app, &suggested, format) else {
            return Ok(None);
        };
        let table = table.as_deref();
        match server_id.as_str() {
            "mysql" => {
                let binary = cli_or_error(&["mysql.exe", "mysql"], "MySQL")?;
                match format {
                    ExportFormat::Sql => dump_mysql(&binary, &database, table, &target)?,
                    ExportFormat::Csv => {
                        let Some(table) = table else {
                            return Err(AppError::InvalidName(
                                "Pick a table before exporting CSV — a CSV file holds one table."
                                    .into(),
                            ));
                        };
                        let content = csv_mysql(&binary, &database, table)?;
                        std::fs::write(&target, content.as_bytes()).map_err(|e| {
                            AppError::Io(format!("Could not write {}: {e}", target.display()))
                        })?;
                    }
                    ExportFormat::Json => {
                        return Err(AppError::Unsupported("MySQL exports as SQL or CSV.".into()))
                    }
                }
            }
            "mongodb" => {
                let Some(collection) = table else {
                    return Err(AppError::InvalidName(
                        "Pick a collection first — a MongoDB export holds one collection.".into(),
                    ));
                };
                if format != ExportFormat::Json {
                    return Err(AppError::Unsupported(
                        "MongoDB exports as JSON (one document array).".into(),
                    ));
                }
                let binary = cli_or_error(&["mongosh.exe", "mongosh"], "MongoDB")?;
                export_mongo(&binary, &database, collection, &target)?;
            }
            "postgres" => {
                return Err(AppError::Unsupported(
                    "PostgreSQL exports need psql credentials, and Nexus never stores them.".into(),
                ))
            }
            other => {
                return Err(AppError::Unsupported(format!(
                    "Unknown database engine: {other}"
                )))
            }
        }
        let bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        Ok(Some(TransferResultDto {
            path: target.to_string_lossy().into_owned(),
            bytes,
            statements: 0,
            destructive: 0,
        }))
    })
    .await
    .map_err(|e| AppError::Io(format!("task failed: {e}")))?
}

/// Read an import file for auditing. Returns `None` when the file is too big to
/// scan — the caller then confirms with a warning instead of pretending it
/// checked.
fn read_for_scan(path: &Path) -> AppResult<Option<String>> {
    let size = std::fs::metadata(path)
        .map_err(|e| AppError::Io(format!("Could not read {}: {e}", path.display())))?
        .len();
    if size > MAX_SCAN_BYTES {
        return Ok(None);
    }
    std::fs::read(path)
        .map(|bytes| Some(String::from_utf8_lossy(&bytes).to_string()))
        .map_err(|e| AppError::Io(format!("Could not read {}: {e}", path.display())))
}

fn guard_import(app: &tauri::AppHandle, file: &Path, sql: Option<&str>) -> AppResult<(u64, u64)> {
    let Some(sql) = sql else {
        crate::commands::confirm_action(
            app,
            "Import a large file?",
            &format!(
                "{}\n\nThis file is too large to inspect first. Importing it can drop or rewrite tables and cannot be undone.",
                file.display()
            ),
            "Import anyway",
            true,
        )?;
        return Ok((0, 0));
    };
    let statements = split_statements(sql);
    let destructive = destructive_statements(&statements);
    if !destructive.is_empty() {
        let preview: String = destructive
            .iter()
            .take(3)
            .map(|statement| {
                statement
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or(statement)
                    .chars()
                    .take(120)
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        crate::commands::confirm_action(
            app,
            "Import drops or changes data?",
            &format!(
                "{} contains {} destructive statement(s):\n\n{preview}\n\nThis can remove data and cannot be undone.",
                file.display(),
                destructive.len()
            ),
            "Import",
            true,
        )?;
    }
    Ok((statements.len() as u64, destructive.len() as u64))
}

#[tauri::command]
pub async fn database_import_sqlite(
    app: tauri::AppHandle,
    path: String,
) -> AppResult<Option<TransferResultDto>> {
    crate::app_lock::guard(&app, crate::app_lock::IMPORT_DATABASE)?;
    let app_for_dialog = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        pick_open(
            &app_for_dialog,
            "Import SQL into this database",
            &[("SQL", &["sql", "txt"])],
        )
    })
    .await
    .map_err(|e| AppError::Io(format!("task failed: {e}")))?;
    let Some(file) = picked else {
        return Ok(None);
    };

    let scanned = read_for_scan(&file)?;
    let (statements, destructive) = guard_import(&app, &file, scanned.as_deref())?;
    let sql = match scanned {
        Some(sql) => sql,
        None => std::fs::read_to_string(&file)
            .map_err(|e| AppError::Io(format!("Could not read {}: {e}", file.display())))?,
    };

    let path_for_task = path.clone();
    let file_for_task = file.clone();
    blocking(move || {
        let conn = rusqlite::Connection::open(Path::new(&path_for_task))
            .map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;
        conn.execute_batch(&sql)
            .map_err(|e| AppError::Shell(format!("Import failed: {e}")))?;
        Ok(TransferResultDto {
            path: file_for_task.to_string_lossy().into_owned(),
            bytes: std::fs::metadata(&file_for_task)
                .map(|m| m.len())
                .unwrap_or(0),
            statements,
            destructive,
        })
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn database_import_server(
    app: tauri::AppHandle,
    server_id: String,
    database: String,
) -> AppResult<Option<TransferResultDto>> {
    crate::app_lock::guard(&app, crate::app_lock::IMPORT_DATABASE)?;
    let formats: &[(&str, &[&str])] = match server_id.as_str() {
        "mongodb" => &[("JSON", &["json"])],
        _ => &[("SQL", &["sql", "txt"])],
    };
    let app_for_dialog = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        pick_open(&app_for_dialog, "Import into this database", formats)
    })
    .await
    .map_err(|e| AppError::Io(format!("task failed: {e}")))?;
    let Some(file) = picked else {
        return Ok(None);
    };

    if server_id == "postgres" {
        return Err(AppError::Unsupported(
            "PostgreSQL imports need psql credentials, and Nexus never stores them.".into(),
        ));
    }

    if server_id == "mongodb" {
        return import_mongo(&database, &file);
    }

    let scanned = read_for_scan(&file)?;
    let (statements, destructive) = guard_import(&app, &file, scanned.as_deref())?;

    let binary = cli_or_error(&["mysql.exe", "mysql"], "MySQL")?;
    let file_for_task = file.clone();
    blocking(move || {
        let input = std::fs::File::open(&file_for_task).map_err(|e| {
            AppError::Io(format!("Could not read {}: {e}", file_for_task.display()))
        })?;
        let output = hidden_command(&binary)
            .args([
                "--protocol=TCP",
                "-u",
                "root",
                "--connect-timeout=4",
                "--binary-mode",
                &database,
            ])
            .stdin(std::process::Stdio::from(input))
            .output()
            .map_err(|e| AppError::Shell(format!("Could not run the MySQL client: {e}")))?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr);
            let line = message
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("The MySQL client reported a failure");
            return Err(AppError::Shell(format!("Import failed: {line}")));
        }
        Ok(TransferResultDto {
            path: file_for_task.to_string_lossy().into_owned(),
            bytes: std::fs::metadata(&file_for_task)
                .map(|m| m.len())
                .unwrap_or(0),
            statements,
            destructive,
        })
    })
    .await
    .map(Some)
}

fn import_mongo(database: &str, file: &Path) -> AppResult<Option<TransferResultDto>> {
    let mongosh = cli_or_error(&["mongosh.exe", "mongosh"], "MongoDB")?;
    let tool = sibling_cli(&mongosh, &["mongoimport.exe", "mongoimport"]).ok_or_else(|| {
        AppError::Unsupported(
            "mongoimport is not installed next to mongosh or on PATH, so Nexus cannot import a MongoDB file."
                .into(),
        )
    })?;
    let content = std::fs::read_to_string(file)
        .map_err(|e| AppError::Io(format!("Could not read {}: {e}", file.display())))?;
    let is_array = content.trim_start().starts_with('[');
    let collection = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "imported".into());

    let mut command = hidden_command(&tool);
    command.args([
        &format!("--uri=mongodb://127.0.0.1:27017/{database}"),
        "--collection",
        &collection,
        &format!("--file={}", file.display()),
    ]);
    if is_array {
        command.arg("--jsonArray");
    }
    let output = command
        .output()
        .map_err(|e| AppError::Shell(format!("Could not run mongoimport: {e}")))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        let line = message
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("mongoimport failed");
        return Err(AppError::Shell(format!("Import failed: {line}")));
    }
    Ok(Some(TransferResultDto {
        path: file.to_string_lossy().into_owned(),
        bytes: content.len() as u64,
        statements: 0,
        destructive: 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-dump-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn splits_statements_without_breaking_quotes_or_comments() {
        let sql = "-- leading comment; with semicolon\n\
                   INSERT INTO t (note) VALUES ('a;b');\n\
                   INSERT INTO t (note) VALUES ('it''s;');\n\
                   /* block; comment */ SELECT 1;\n";
        let statements = split_statements(sql);
        assert_eq!(statements.len(), 3);
        assert!(statements[0].contains("'a;b'"));
        assert!(statements[1].contains("'it''s;'"));
        assert!(statements[2].contains("SELECT 1"));
    }

    #[test]
    fn finds_destructive_statements_only() {
        let statements = split_statements(
            "INSERT INTO t VALUES (1); DROP TABLE t; CREATE TABLE t (id INT); DELETE FROM t;",
        );
        let destructive = destructive_statements(&statements);
        assert_eq!(destructive.len(), 2);
        assert!(destructive[1].starts_with("DELETE"));
    }

    #[test]
    fn escapes_csv_fields() {
        assert_eq!(csv_field(Some("plain")), "plain");
        assert_eq!(csv_field(Some("a,b")), "\"a,b\"");
        assert_eq!(csv_field(Some("say \"hi\"")), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field(None), "");
    }

    #[test]
    fn dumps_and_reloads_a_sqlite_file() {
        let source = temp_file("dump-source.sqlite");
        let restored = temp_file("dump-restored.sqlite");
        let _ = std::fs::remove_file(&source);
        let _ = std::fs::remove_file(&restored);
        {
            let conn = rusqlite::Connection::open(&source).unwrap();
            conn.execute_batch(
                "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, note TEXT);
                 CREATE INDEX idx_users_name ON users(name);
                 INSERT INTO users (name, note) VALUES ('Ada', 'it''s fine'), ('O''Brien', NULL);",
            )
            .unwrap();
        }

        let dump = dump_sqlite(source.to_str().unwrap(), None).unwrap();
        assert!(dump.contains("CREATE TABLE users"));
        assert!(dump.contains("CREATE INDEX idx_users_name"));
        assert!(dump.contains("'O''Brien'"));
        assert!(dump.contains("BEGIN TRANSACTION;"));

        {
            let conn = rusqlite::Connection::open(&restored).unwrap();
            conn.execute_batch(&dump).unwrap();
            let name: String = conn
                .query_row("SELECT name FROM users WHERE id = 2", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap();
            assert_eq!(name, "O'Brien");
            let count: i64 = conn
                .query_row("SELECT count(*) FROM users", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 2);
        }

        // A single-table dump carries that table's index but no other table.
        {
            let conn = rusqlite::Connection::open(&restored).unwrap();
            conn.execute_batch("CREATE TABLE other (id INTEGER);")
                .unwrap();
        }
        let table_dump = dump_sqlite(source.to_str().unwrap(), Some("users")).unwrap();
        assert!(table_dump.contains("idx_users_name"));
        assert!(!table_dump.contains("CREATE TABLE other"));

        let _ = std::fs::remove_file(&source);
        let _ = std::fs::remove_file(&restored);
    }

    #[test]
    fn csv_export_keeps_nulls_empty_and_quotes_commas() {
        let source = temp_file("csv-source.sqlite");
        let _ = std::fs::remove_file(&source);
        {
            let conn = rusqlite::Connection::open(&source).unwrap();
            conn.execute_batch(
                "CREATE TABLE rows (id INTEGER, note TEXT);
                 INSERT INTO rows VALUES (1, 'a,b'), (2, NULL);",
            )
            .unwrap();
        }
        let csv = csv_sqlite(source.to_str().unwrap(), "rows").unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "id,note");
        assert_eq!(lines[1], "1,\"a,b\"");
        assert_eq!(lines[2], "2,");
        let _ = std::fs::remove_file(&source);
    }

    #[test]
    fn rejects_missing_tables_and_files() {
        let source = temp_file("missing-table.sqlite");
        let _ = std::fs::remove_file(&source);
        {
            let conn = rusqlite::Connection::open(&source).unwrap();
            conn.execute_batch("CREATE TABLE only_one (id INTEGER);")
                .unwrap();
        }
        assert!(dump_sqlite(source.to_str().unwrap(), Some("nope")).is_err());
        assert!(dump_sqlite("Z:\\definitely\\not\\here.db", None).is_err());
        let _ = std::fs::remove_file(&source);
    }

    /// Real-machine proof: writes a real mysqldump of the first user database
    /// on this machine and checks it contains schema and data.
    #[test]
    #[ignore]
    fn dumps_a_live_mysql_database() {
        let Some(database) = crate::commands::database_servers::reports()
            .into_iter()
            .find(|server| server.id == "mysql" && server.running)
            .and_then(|server| {
                server
                    .databases
                    .into_iter()
                    .map(|database| database.name)
                    .find(|name| {
                        !matches!(
                            name.as_str(),
                            "information_schema" | "mysql" | "performance_schema" | "sys"
                        )
                    })
            })
        else {
            println!("no MySQL database reachable — nothing to dump");
            return;
        };
        let binary = cli_or_error(&["mysql.exe", "mysql"], "MySQL").unwrap();
        let target = temp_file(&format!("{database}.sql"));
        dump_mysql(&binary, &database, None, &target).unwrap();
        let content = std::fs::read_to_string(&target).unwrap();
        println!(
            "dumped {database}: {} bytes, {} lines",
            content.len(),
            content.lines().count()
        );
        assert!(content.contains("CREATE TABLE"), "a dump has schema");
        assert!(content.contains("INSERT INTO"), "a dump has data");

        // A single-table dump must not carry the whole database.
        let table_dump = temp_file("one-table.sql");
        let table = content
            .lines()
            .find_map(|line| line.strip_prefix("CREATE TABLE `"))
            .and_then(|rest| rest.split('`').next())
            .map(str::to_string)
            .expect("a table name in the dump");
        dump_mysql(&binary, &database, Some(&table), &table_dump).unwrap();
        let one = std::fs::read_to_string(&table_dump).unwrap();
        assert!(
            one.matches("CREATE TABLE").count() == 1,
            "a table export holds one table"
        );

        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&table_dump);
    }

    #[test]
    fn suggests_safe_file_names() {
        assert_eq!(safe_file_stem("my db/../x"), "my_db____x");
        assert_eq!(
            suggested_name("shop", Some("orders"), ExportFormat::Csv),
            "shop-orders.csv"
        );
        assert_eq!(suggested_name("shop", None, ExportFormat::Sql), "shop.sql");
    }
}
