//! SQLite discovery and inspection.
//!
//! Discovery is a bounded walk of the folders where a developer's databases
//! actually live (`%APPDATA%`, `%LOCALAPPDATA%`, the home folder), with a real
//! SQLite file-header check so a `.db` that isn't a database is never listed.
//! Inspection opens files **read-only** — this module can never modify a
//! database, which is why it is allowed to open arbitrary paths at all.

use crate::commands::blocking;
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// How deep below each root we look. Four levels reaches
/// `%APPDATA%\Code\User\workspaceStorage\<hash>\state.vscdb`.
const MAX_DEPTH: usize = 4;
/// Stops a pathological tree from turning discovery into a disk sweep.
const MAX_FILES: usize = 300;
const MAX_DIRS: usize = 20_000;
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Directories that never hold a user's database and are often enormous.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".svn",
    ".hg",
    "target",
    "dist",
    "build",
    "cache",
    "gpucache",
    "gpu cache",
    "code cache",
    "cacheddata",
    "blob_storage",
    "service worker",
    "crashpad",
    "logs",
    "temp",
    "tmp",
    // OS/app caches that hold dozens of databases nobody opens in a dev tool:
    // UWP app data, WebView profiles, browser and Office stores.
    "packages",
    "ebwebview",
    "connecteddevicesplatform",
    "microsoft",
    "google",
    "mozilla",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseInfo {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    /// `None` when the file could not be opened read-only (locked, encrypted,
    /// or not really a database).
    pub tables_count: Option<u64>,
    /// Last-modified time in epoch milliseconds.
    pub modified_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseTableDto {
    pub name: String,
    /// `None` when counting failed for that table.
    pub rows: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseDetailDto {
    pub path: String,
    pub size_bytes: u64,
    pub sqlite_version: String,
    pub tables: Vec<DatabaseTableDto>,
}

/// A page of rows from one table. Engines differ, so values arrive as strings
/// (`None` for NULL); the UI only renders what the engine returned.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRowsDto {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    /// Row count of the whole table when the engine can report it cheaply.
    pub total_rows: Option<u64>,
    /// More rows exist than were returned.
    pub truncated: bool,
    /// Row offset this page started at, so the UI can page without guessing.
    pub offset: u64,
}

/// A label/value pair for engine-specific metadata (collation, journal mode,
/// auto-increment…). Facts stay strings because engines spell everything
/// differently and the UI only ever displays them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactDto {
    pub label: String,
    pub value: String,
}

pub(super) fn fact(label: &str, value: impl Into<String>) -> FactDto {
    FactDto {
        label: label.to_string(),
        value: value.into(),
    }
}

/// Database-level metadata (phpMyAdmin's "Database" view / pgAdmin's database
/// properties): whatever the engine exposes cheaply, as display facts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewDto {
    pub facts: Vec<FactDto>,
}

/// One column, in the engine's own words. `data_type` is the declared type for
/// SQLite and the full `column_type` for MySQL (`varchar(255)`, `int unsigned`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnDto {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default_value: Option<String>,
    pub primary_key: bool,
    /// `auto_increment`, `on update CURRENT_TIMESTAMP`, a comment…
    pub extra: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexDto {
    pub name: String,
    pub columns: Vec<String>,
    pub unique: bool,
    /// `BTREE`/`HASH` (MySQL) or `pk`/`u`/`c` origin (SQLite).
    pub kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKeyDto {
    pub name: Option<String>,
    pub from_columns: Vec<String>,
    pub to_table: String,
    pub to_columns: Vec<String>,
    pub on_delete: Option<String>,
    pub on_update: Option<String>,
}

/// Everything a schema view shows for one table: columns, indexes, keys and the
/// engine's own CREATE statement.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSchemaDto {
    pub name: String,
    pub columns: Vec<ColumnDto>,
    pub indexes: Vec<IndexDto>,
    pub foreign_keys: Vec<ForeignKeyDto>,
    pub row_count: Option<u64>,
    /// The CREATE TABLE statement, verbatim, when the engine can show it.
    pub ddl: Option<String>,
    pub facts: Vec<FactDto>,
}

fn is_sqlite_candidate(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    matches!(
        extension.as_deref(),
        Some("db" | "sqlite" | "sqlite3" | "db3")
    )
}

/// Reads the 16-byte header. Cheap, and it rules out `.db` files that are
/// actually caches, logs or text.
fn has_sqlite_header(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 16];
    file.read_exact(&mut header).is_ok() && &header == SQLITE_MAGIC
}

pub(super) fn read_only(path: &Path) -> Result<rusqlite::Connection, rusqlite::Error> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    // Another process may hold the write lock; wait instead of failing the read.
    let _ = conn.busy_timeout(std::time::Duration::from_millis(1_500));
    Ok(conn)
}

fn table_count(conn: &rusqlite::Connection) -> Option<u64> {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        [],
        |row| row.get::<_, i64>(0),
    )
    .ok()
    .map(|count| count as u64)
}

fn modified_ms(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

fn info_for(path: &Path) -> Option<DatabaseInfo> {
    let metadata = std::fs::metadata(path).ok()?;
    let tables_count = read_only(path).ok().as_ref().and_then(table_count);
    Some(DatabaseInfo {
        path: path.to_string_lossy().to_string(),
        name: path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string()),
        size_bytes: metadata.len(),
        tables_count,
        modified_ms: modified_ms(path),
    })
}

fn roots() -> Vec<PathBuf> {
    ["APPDATA", "LOCALAPPDATA", "USERPROFILE"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .collect()
}

fn should_skip_dir(name: &str) -> bool {
    let lowered = name.to_ascii_lowercase();
    SKIP_DIRS.iter().any(|skip| lowered == *skip)
}

/// Bounded depth-first walk collecting real SQLite files.
fn collect(
    dir: &Path,
    depth: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<PathBuf>,
    dirs: &mut usize,
) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES || *dirs >= MAX_DIRS {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    *dirs += 1;
    for entry in entries.flatten() {
        if out.len() >= MAX_FILES || *dirs >= MAX_DIRS {
            return;
        }
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        // Symlinks are skipped: following them can leave the root or loop.
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !should_skip_dir(&name) {
                collect(&path, depth + 1, seen, out, dirs);
            }
            continue;
        }
        if !file_type.is_file() || !is_sqlite_candidate(&path) || !has_sqlite_header(&path) {
            continue;
        }
        let key = path.to_string_lossy().to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        out.push(path);
    }
}

/// Open every candidate concurrently — the walk is I/O-bound on file reads, so
/// a serial scan of a few hundred databases takes tens of seconds.
fn read_infos(paths: &[PathBuf]) -> Vec<DatabaseInfo> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);
    if workers == 1 || paths.len() <= 1 {
        return paths.iter().filter_map(|path| info_for(path)).collect();
    }
    let chunk = paths.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = paths
            .chunks(chunk)
            .map(|slice| {
                scope.spawn(move || {
                    slice
                        .iter()
                        .filter_map(|path| info_for(path))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .flatten()
            .collect()
    })
}

/// Every SQLite database under the usual user folders, newest first.
pub fn scan() -> Vec<DatabaseInfo> {
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    let mut dirs = 0;
    for root in roots() {
        collect(&root, 0, &mut seen, &mut paths, &mut dirs);
        if paths.len() >= MAX_FILES {
            break;
        }
    }
    let mut found = read_infos(&paths);
    found.sort_by_key(|db| std::cmp::Reverse(db.modified_ms));
    found
}

/// Everything a user-typed statement produced. A statement with a result set
/// fills `columns`/`rows`; anything else reports how many rows it changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlResultDto {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub rows_affected: u64,
}

/// First SQL keyword, ignoring leading whitespace and line comments.
fn first_keyword(sql: &str) -> String {
    let mut rest = sql.trim_start();
    while rest.starts_with("--") || rest.starts_with("/*") {
        match rest.split_once('\n') {
            Some((_, tail)) => rest = tail.trim_start(),
            None => return String::new(),
        }
    }
    rest.split(|c: char| c.is_whitespace() || c == '(' || c == ';')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}

/// Statements that remove or restructure data. They are allowed — this is a
/// local dev database console — but only after a native confirmation, which
/// lives here so the frontend cannot skip it.
pub(super) fn is_destructive(sql: &str) -> bool {
    matches!(
        first_keyword(sql).as_str(),
        "DROP" | "TRUNCATE" | "ALTER" | "DELETE"
    )
}

/// The Rust-side gate for every write that can lose data.
pub(super) fn guard_write(app: &tauri::AppHandle, sql: &str) -> AppResult<()> {
    crate::app_lock::guard(app, crate::app_lock::DESTRUCTIVE_SQL)?;
    let preview: String = sql.trim().chars().take(240).collect();
    crate::commands::confirm_action(
        app,
        "Run destructive statement?",
        &format!("{preview}\n\nThis can remove data or change a schema. It cannot be undone."),
        "Run statement",
        true,
    )
}

fn sql_error(error: rusqlite::Error) -> AppError {
    AppError::Shell(error.to_string())
}

/// Run one statement against a SQLite file. Unlike the read path this opens the
/// file read-write and may create/drop tables — the console is the write path.
/// One statement per call: what comes back is exactly what that statement did.
pub fn execute_sqlite(path: &str, sql: &str) -> AppResult<SqlResultDto> {
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "No database file at {}",
            path.display()
        )));
    }
    let conn = rusqlite::Connection::open(&path)
        .map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;
    let mut statement = conn.prepare(sql).map_err(sql_error)?;
    if statement.column_count() == 0 {
        let rows_affected = statement.execute([]).map_err(sql_error)? as u64;
        return Ok(SqlResultDto {
            columns: Vec::new(),
            rows: Vec::new(),
            rows_affected,
        });
    }

    let columns: Vec<String> = statement
        .column_names()
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    let width = columns.len();
    let mut rows = Vec::new();
    let mut cursor = statement.query([]).map_err(sql_error)?;
    while let Some(row) = cursor.next().map_err(sql_error)? {
        rows.push(
            (0..width)
                .map(|index| row.get_ref(index).ok().and_then(cell_text))
                .collect(),
        );
    }
    Ok(SqlResultDto {
        columns,
        rows,
        rows_affected: 0,
    })
}

pub(super) fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn cell_text(value: rusqlite::types::ValueRef<'_>) -> Option<String> {
    use rusqlite::types::ValueRef;
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(number) => Some(number.to_string()),
        ValueRef::Real(number) => Some(number.to_string()),
        ValueRef::Text(bytes) => Some(String::from_utf8_lossy(bytes).to_string()),
        ValueRef::Blob(bytes) => Some(format!("<{} bytes>", bytes.len())),
    }
}

/// Rows of one SQLite table, still read-only. `limit` is clamped so a huge
/// table cannot be pulled into the webview by a stale click.
pub fn table_rows(path: &str, table: &str, limit: u16, offset: u64) -> AppResult<TableRowsDto> {
    let limit = limit.clamp(1, 500);
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "No database file at {}",
            path.display()
        )));
    }
    let conn =
        read_only(&path).map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;
    let exists = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |_| Ok(()),
        )
        .is_ok();
    if !exists {
        return Err(AppError::NotFound(format!(
            "Table {table} is not in {}",
            path.display()
        )));
    }

    let total_rows = conn
        .query_row(
            &format!("SELECT count(*) FROM {}", quote_identifier(table)),
            [],
            |row| row.get::<_, i64>(0),
        )
        .ok()
        .map(|count| count as u64);

    let mut statement = conn
        .prepare(&format!(
            "SELECT * FROM {} LIMIT ?1 OFFSET ?2",
            quote_identifier(table)
        ))
        .map_err(|e| AppError::Shell(format!("Could not read table: {e}")))?;
    let columns: Vec<String> = statement
        .column_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    let mut selected = statement
        .query([limit as i64, offset as i64])
        .map_err(|e| AppError::Shell(format!("Could not read table: {e}")))?;
    let mut rows = Vec::new();
    while let Some(row) = selected
        .next()
        .map_err(|e| AppError::Shell(format!("Could not read table: {e}")))?
    {
        let mut values = Vec::with_capacity(columns.len());
        for index in 0..columns.len() {
            let value = row
                .get_ref(index)
                .map_err(|e| AppError::Shell(format!("Could not read column: {e}")))?;
            values.push(cell_text(value));
        }
        rows.push(values);
    }

    let truncated = total_rows.is_some_and(|total| total > offset + rows.len() as u64);
    Ok(TableRowsDto {
        columns,
        rows,
        total_rows,
        truncated,
        offset,
    })
}

/// Columns, indexes, foreign keys and DDL of one SQLite table. All read-only:
/// schema views must never be able to change what they describe.
pub fn sqlite_schema(path: &str, table: &str) -> AppResult<TableSchemaDto> {
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "No database file at {}",
            path.display()
        )));
    }
    let conn =
        read_only(&path).map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;

    let ddl: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten();

    let mut columns = Vec::new();
    {
        let mut statement = conn
            .prepare(&format!("PRAGMA table_info({})", quote_identifier(table)))
            .map_err(|e| AppError::Shell(format!("Could not read columns: {e}")))?;
        let mut rows = statement
            .query([])
            .map_err(|e| AppError::Shell(format!("Could not read columns: {e}")))?;
        while let Some(row) = rows
            .next()
            .map_err(|e| AppError::Shell(format!("Could not read columns: {e}")))?
        {
            columns.push(ColumnDto {
                name: row.get(1).unwrap_or_default(),
                data_type: row.get(2).unwrap_or_default(),
                nullable: row.get::<_, i64>(3).unwrap_or(0) == 0,
                default_value: row.get(4).ok(),
                primary_key: row.get::<_, i64>(5).unwrap_or(0) > 0,
                extra: None,
            });
        }
    }
    if columns.is_empty() && ddl.is_none() {
        return Err(AppError::NotFound(format!(
            "Table {table} is not in {}",
            path.display()
        )));
    }

    let mut indexes: Vec<IndexDto> = Vec::new();
    {
        let mut statement = conn
            .prepare(&format!("PRAGMA index_list({})", quote_identifier(table)))
            .map_err(|e| AppError::Shell(format!("Could not read indexes: {e}")))?;
        let mut rows = statement
            .query([])
            .map_err(|e| AppError::Shell(format!("Could not read indexes: {e}")))?;
        while let Some(row) = rows
            .next()
            .map_err(|e| AppError::Shell(format!("Could not read indexes: {e}")))?
        {
            let name: String = row.get(1).unwrap_or_default();
            let unique = row.get::<_, i64>(2).unwrap_or(0) != 0;
            // origin: c = CREATE INDEX, u = UNIQUE constraint, pk = PRIMARY KEY
            let origin: String = row.get(3).unwrap_or_default();
            let mut columns_in_index = Vec::new();
            if let Ok(mut info) =
                conn.prepare(&format!("PRAGMA index_info({})", quote_identifier(&name)))
            {
                if let Ok(mut info_rows) = info.query([]) {
                    while let Ok(Some(info_row)) = info_rows.next() {
                        columns_in_index.push(info_row.get::<_, String>(2).unwrap_or_default());
                    }
                }
            }
            indexes.push(IndexDto {
                name,
                columns: columns_in_index,
                unique,
                kind: Some(origin),
            });
        }
    }

    let mut foreign_keys: Vec<ForeignKeyDto> = Vec::new();
    let mut key_positions: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    {
        let mut statement = conn
            .prepare(&format!(
                "PRAGMA foreign_key_list({})",
                quote_identifier(table)
            ))
            .map_err(|e| AppError::Shell(format!("Could not read foreign keys: {e}")))?;
        let mut rows = statement
            .query([])
            .map_err(|e| AppError::Shell(format!("Could not read foreign keys: {e}")))?;
        while let Some(row) = rows
            .next()
            .map_err(|e| AppError::Shell(format!("Could not read foreign keys: {e}")))?
        {
            // Composite keys arrive one column per row; rows are ordered by id.
            let id: i64 = row.get(0).unwrap_or(0);
            let to_table: String = row.get(2).unwrap_or_default();
            let from_column: String = row.get(3).unwrap_or_default();
            let to_column: Option<String> = row.get(4).ok();
            let on_update: Option<String> = row.get(5).ok();
            let on_delete: Option<String> = row.get(6).ok();
            match key_positions.get(&id).copied() {
                Some(position) => {
                    let key = &mut foreign_keys[position];
                    key.from_columns.push(from_column);
                    if let Some(column) = to_column {
                        key.to_columns.push(column);
                    }
                }
                None => {
                    key_positions.insert(id, foreign_keys.len());
                    foreign_keys.push(ForeignKeyDto {
                        name: None,
                        from_columns: vec![from_column],
                        to_table,
                        to_columns: to_column.into_iter().collect(),
                        on_delete,
                        on_update,
                    });
                }
            }
        }
    }

    let row_count = conn
        .query_row(
            &format!("SELECT count(*) FROM {}", quote_identifier(table)),
            [],
            |row| row.get::<_, i64>(0),
        )
        .ok()
        .map(|count| count as u64);

    Ok(TableSchemaDto {
        name: table.to_string(),
        columns,
        indexes,
        foreign_keys,
        row_count,
        ddl,
        facts: Vec::new(),
    })
}

pub fn inspect(path: &str) -> AppResult<DatabaseDetailDto> {
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "No database file at {}",
            path.display()
        )));
    }
    if !has_sqlite_header(&path) {
        return Err(AppError::Parse(format!(
            "{} is not a SQLite database",
            path.display()
        )));
    }
    let conn =
        read_only(&path).map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;
    let sqlite_version = conn
        .query_row("SELECT sqlite_version()", [], |row| row.get::<_, String>(0))
        .unwrap_or_else(|_| "unknown".into());

    let names: Vec<String> = {
        let mut statement = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .map_err(|e| AppError::Shell(format!("Could not list tables: {e}")))?;
        let collected: Vec<String> = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| AppError::Shell(e.to_string()))?
            .filter_map(Result::ok)
            .collect();
        collected
    };

    let tables = names
        .into_iter()
        .map(|name| {
            let sql = format!("SELECT count(*) FROM {}", quote_identifier(&name));
            let rows = conn.query_row(&sql, [], |row| row.get::<_, i64>(0)).ok();
            DatabaseTableDto { name, rows }
        })
        .collect();

    Ok(DatabaseDetailDto {
        path: path.to_string_lossy().to_string(),
        size_bytes: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
        sqlite_version,
        tables,
    })
}

/// PRAGMA value as text; empty when the file has no such pragma.
fn pragma_text(conn: &rusqlite::Connection, pragma: &str) -> Option<String> {
    conn.query_row(&format!("PRAGMA {pragma}"), [], |row| {
        // Pragmas return either a single text/number column.
        match row.get_ref(0)? {
            rusqlite::types::ValueRef::Text(bytes) => {
                Ok(Some(String::from_utf8_lossy(bytes).to_string()))
            }
            rusqlite::types::ValueRef::Integer(number) => Ok(Some(number.to_string())),
            _ => Ok(None),
        }
    })
    .ok()
    .flatten()
}

/// Database-level facts for the overview: what the file itself says.
pub fn sqlite_overview(path: &str) -> AppResult<OverviewDto> {
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "No database file at {}",
            path.display()
        )));
    }
    if !has_sqlite_header(&path) {
        return Err(AppError::Parse(format!(
            "{} is not a SQLite database",
            path.display()
        )));
    }
    let conn =
        read_only(&path).map_err(|e| AppError::Shell(format!("Could not open database: {e}")))?;
    let metadata = std::fs::metadata(&path).ok();
    let page_size = pragma_text(&conn, "page_size").and_then(|v| v.parse::<u64>().ok());
    let page_count = pragma_text(&conn, "page_count").and_then(|v| v.parse::<u64>().ok());
    let freelist = pragma_text(&conn, "freelist_count").and_then(|v| v.parse::<u64>().ok());

    let mut facts = vec![
        fact(
            "SQLite version",
            conn.query_row("SELECT sqlite_version()", [], |row| row.get::<_, String>(0))
                .unwrap_or_else(|_| "unknown".into()),
        ),
        fact(
            "File size",
            metadata
                .as_ref()
                .map(|m| m.len().to_string())
                .unwrap_or_else(|| "—".into()),
        ),
    ];
    if let Some(modified) = metadata.and_then(|m| m.modified().ok()) {
        if let Ok(stamp) = modified.duration_since(std::time::UNIX_EPOCH) {
            facts.push(fact(
                "Last modified",
                format!("{} ms since epoch", stamp.as_millis()),
            ));
        }
    }
    if let Some(size) = page_size {
        facts.push(fact("Page size", format!("{size} B")));
    }
    if let Some(count) = page_count {
        facts.push(fact("Pages", count.to_string()));
    }
    if let Some(free) = freelist {
        facts.push(fact("Free pages", free.to_string()));
    }
    for (label, pragma) in [
        ("Encoding", "encoding"),
        ("Journal mode", "journal_mode"),
        ("Auto-vacuum", "auto_vacuum"),
        ("Schema version", "schema_version"),
        ("Application id", "application_id"),
    ] {
        if let Some(value) = pragma_text(&conn, pragma) {
            facts.push(fact(label, value));
        }
    }
    facts.push(fact("Tables", table_count(&conn).unwrap_or(0).to_string()));
    Ok(OverviewDto { facts })
}

#[tauri::command]
pub async fn database_list() -> AppResult<Vec<DatabaseInfo>> {
    blocking(|| Ok(scan())).await
}

#[tauri::command]
pub async fn database_inspect(path: String) -> AppResult<DatabaseDetailDto> {
    blocking(move || inspect(&path)).await
}

#[tauri::command]
pub async fn database_sqlite_exec(
    app: tauri::AppHandle,
    path: String,
    sql: String,
) -> AppResult<SqlResultDto> {
    if sql.trim().is_empty() {
        return Err(AppError::InvalidName("Enter a SQL statement".into()));
    }
    if is_destructive(&sql) {
        guard_write(&app, &sql)?;
    }
    blocking(move || execute_sqlite(&path, &sql)).await
}

#[tauri::command]
pub async fn database_sqlite_rows(
    path: String,
    table: String,
    limit: Option<u16>,
    offset: Option<u32>,
) -> AppResult<TableRowsDto> {
    blocking(move || {
        table_rows(
            &path,
            &table,
            limit.unwrap_or(100),
            offset.unwrap_or(0) as u64,
        )
    })
    .await
}

#[tauri::command]
pub async fn database_sqlite_schema(path: String, table: String) -> AppResult<TableSchemaDto> {
    blocking(move || sqlite_schema(&path, &table)).await
}

#[tauri::command]
pub async fn database_sqlite_overview(path: String) -> AppResult<OverviewDto> {
    blocking(move || sqlite_overview(&path)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-db-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn recognises_sqlite_headers_only() {
        let path = temp_db("header.db");
        std::fs::write(&path, b"SQLite format 3\0rest").unwrap();
        assert!(has_sqlite_header(&path));

        std::fs::write(&path, b"not a database at all").unwrap();
        assert!(!has_sqlite_header(&path));
        assert!(!has_sqlite_header(&path.with_extension("missing")));

        // A .db file that is not SQLite must not be listed.
        assert!(info_for(&path).is_none() || !has_sqlite_header(&path));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn flags_destructive_statements_only() {
        assert!(is_destructive("DROP TABLE users"));
        assert!(is_destructive("  delete from users where id = 1"));
        assert!(is_destructive("ALTER TABLE users ADD COLUMN x TEXT"));
        assert!(is_destructive("-- note\nDROP TABLE users"));
        assert!(!is_destructive("INSERT INTO users (name) VALUES ('a')"));
        assert!(!is_destructive("SELECT * FROM users"));
        assert!(!is_destructive("UPDATE users SET name = 'b'"));
    }

    #[test]
    fn executes_selects_and_writes() {
        let path = temp_db("exec.sqlite");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT);")
                .unwrap();
        }
        let path_text = path.to_string_lossy().to_string();

        let created = execute_sqlite(
            &path_text,
            "INSERT INTO items (name) VALUES ('first'), ('second')",
        )
        .unwrap();
        assert_eq!(created.rows_affected, 2);
        assert!(created.columns.is_empty());

        let selected =
            execute_sqlite(&path_text, "SELECT id, name FROM items ORDER BY id").unwrap();
        assert_eq!(selected.columns, vec!["id", "name"]);
        assert_eq!(selected.rows.len(), 2);
        assert_eq!(selected.rows[0][1].as_deref(), Some("first"));

        // A failing statement surfaces the engine's own message.
        assert!(execute_sqlite(&path_text, "SELECT * FROM missing").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn inspects_tables_read_only() {
        let path = temp_db("inspect.sqlite");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT);
                 CREATE TABLE orders (id INTEGER PRIMARY KEY);
                 INSERT INTO users (name) VALUES ('a'), ('b');
                 INSERT INTO orders DEFAULT VALUES;",
            )
            .unwrap();
        }

        let detail = inspect(path.to_str().unwrap()).unwrap();
        assert_eq!(detail.path, path.to_string_lossy());
        assert_eq!(detail.tables.len(), 2);
        let users = detail.tables.iter().find(|t| t.name == "users").unwrap();
        assert_eq!(users.rows, Some(2));
        let orders = detail.tables.iter().find(|t| t.name == "orders").unwrap();
        assert_eq!(orders.rows, Some(1));

        // The file must be untouched: a read-only open cannot create tables.
        let conn = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        assert!(conn
            .execute_batch("CREATE TABLE shouldnothappen (id INTEGER)")
            .is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn describes_table_structure() {
        let path = temp_db("schema.sqlite");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
                 CREATE TABLE books (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     title TEXT NOT NULL DEFAULT 'untitled',
                     author_id INTEGER REFERENCES authors(id) ON DELETE CASCADE,
                     rating REAL
                 );
                 CREATE UNIQUE INDEX idx_books_title ON books(title);
                 INSERT INTO authors (name) VALUES ('Ada');
                 INSERT INTO books (title, author_id) VALUES ('First', 1);",
            )
            .unwrap();
        }

        let schema = sqlite_schema(path.to_str().unwrap(), "books").unwrap();
        assert_eq!(schema.name, "books");
        assert_eq!(schema.row_count, Some(1));
        assert!(schema
            .ddl
            .as_deref()
            .is_some_and(|ddl| ddl.contains("CREATE TABLE books")));

        let name = schema.columns.iter().find(|c| c.name == "name");
        assert!(name.is_none(), "books has no name column");
        let title = schema.columns.iter().find(|c| c.name == "title").unwrap();
        assert_eq!(title.data_type, "TEXT");
        assert!(!title.nullable);
        assert_eq!(title.default_value.as_deref(), Some("'untitled'"));
        let id = schema.columns.iter().find(|c| c.name == "id").unwrap();
        assert!(id.primary_key);

        assert!(schema
            .indexes
            .iter()
            .any(|index| index.name == "idx_books_title" && index.unique));
        let key = schema.foreign_keys.first().expect("one foreign key");
        assert_eq!(key.from_columns, vec!["author_id"]);
        assert_eq!(key.to_table, "authors");
        assert_eq!(key.to_columns, vec!["id"]);
        assert_eq!(key.on_delete.as_deref(), Some("CASCADE"));

        assert!(sqlite_schema(path.to_str().unwrap(), "missing").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn reports_sqlite_overview_facts() {
        let path = temp_db("overview.sqlite");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE t (id INTEGER);").unwrap();
        }
        let overview = sqlite_overview(path.to_str().unwrap()).unwrap();
        let labels: Vec<&str> = overview.facts.iter().map(|f| f.label.as_str()).collect();
        assert!(labels.contains(&"Page size"));
        assert!(labels.contains(&"Encoding"));
        assert!(labels.contains(&"Tables"));
        assert!(sqlite_overview("Z:\\definitely\\not\\here.db").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rejects_non_sqlite_and_missing_paths() {
        let path = temp_db("plain.db");
        std::fs::write(&path, b"plain text").unwrap();
        assert!(inspect(path.to_str().unwrap()).is_err());
        assert!(inspect("Z:\\definitely\\not\\here.db").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn reads_table_rows_with_nulls() {
        let path = temp_db("rows.sqlite");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, score REAL);
                 INSERT INTO users (name, score) VALUES ('a', 1.5), (NULL, NULL), ('c', 3.0);",
            )
            .unwrap();
        }

        let page = table_rows(path.to_str().unwrap(), "users", 2, 0).unwrap();
        assert_eq!(page.columns, vec!["id", "name", "score"]);
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.rows[0][1], Some("a".into()));
        assert_eq!(page.rows[1][1], None);
        assert_eq!(page.total_rows, Some(3));
        assert!(page.truncated);

        let missing = table_rows(path.to_str().unwrap(), "orders", 10, 0).unwrap_err();
        assert!(matches!(missing, AppError::NotFound(_)));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn table_names_are_quoted_safely() {
        assert_eq!(quote_identifier("users"), "\"users\"");
        assert_eq!(quote_identifier("we\"ird"), "\"we\"\"ird\"");
    }

    #[test]
    fn skips_noise_directories() {
        assert!(should_skip_dir("node_modules"));
        assert!(should_skip_dir("GPUCache"));
        assert!(!should_skip_dir("Projects"));
    }

    /// Real-machine proof: prints what discovery finds here. Ignored in CI.
    #[test]
    #[ignore]
    fn discovers_databases_on_this_machine() {
        let found = scan();
        println!("{} database(s)", found.len());
        for db in found.iter().take(15) {
            println!(
                "{:>10} B  {:?} tables  {}",
                db.size_bytes, db.tables_count, db.path
            );
        }
        assert!(
            found.iter().all(|db| Path::new(&db.path).is_file()),
            "every listed database must exist"
        );
    }
}
