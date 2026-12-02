//! Database *servers* (MySQL/MariaDB, MongoDB, PostgreSQL) — detection, state
//! and database listing.
//!
//! State is a TCP connect to the server's port, which is the one check that
//! works the same for every engine and never needs credentials. Listing is
//! best-effort with the CLI's own flags: a server that refuses an unauthenticated
//! read reports why instead of showing an empty list. No credential is ever
//! stored, prompted for or printed.

use crate::commands::database::{
    fact, ColumnDto, FactDto, ForeignKeyDto, IndexDto, OverviewDto, SqlResultDto, TableRowsDto,
    TableSchemaDto,
};
use crate::commands::{blocking, hidden_command, on_path};
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerDatabaseDto {
    pub name: String,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseServerDto {
    pub id: String,
    pub label: String,
    /// Version the CLI reports; `None` when no CLI is installed.
    pub version: Option<String>,
    pub cli_path: Option<String>,
    pub port: u16,
    /// Something is accepting connections on `port` right now.
    pub running: bool,
    pub databases: Vec<ServerDatabaseDto>,
    /// Why the database list is empty, when it is.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerTableDto {
    pub name: String,
    /// `None` when the engine cannot count it cheaply.
    pub rows: Option<u64>,
}

fn is_open(port: u16) -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&address, Duration::from_millis(400)).is_ok()
}

/// First dotted version token in a CLI's output.
fn version_token(text: &str) -> Option<String> {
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
fn cli_version(binary: &Path, args: &[&str]) -> Option<String> {
    let out = hidden_command(binary).args(args).output().ok()?;
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    version_token(&text)
}

/// MySQL prints its *protocol* version first (`Ver 15.1 Distrib 10.6.21-MariaDB`).
/// The server version is the one after `Distrib`.
fn mysql_version(text: &str) -> Option<String> {
    let server = text.split("Distrib").nth(1).unwrap_or(text);
    version_token(server)
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Run a CLI and return stdout, or the CLI's own first error line.
fn output_or_error(binary: &Path, args: &[&str]) -> Result<String, String> {
    match hidden_command(binary).args(args).output() {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).to_string()),
        Ok(out) => {
            let message = first_line(&String::from_utf8_lossy(&out.stderr));
            Err(if message.is_empty() {
                format!("{} exited with {}", binary.display(), out.status)
            } else {
                message
            })
        }
        Err(error) => Err(format!("could not run {}: {error}", binary.display())),
    }
}

/// `name<TAB>bytes` lines → databases, skipping empty names.
fn parse_name_size_lines(raw: &str) -> Vec<ServerDatabaseDto> {
    raw.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (name, size) = line
                .split_once('\t')
                .map(|(name, size)| (name, Some(size)))
                .unwrap_or((line, None));
            ServerDatabaseDto {
                name: name.trim().to_string(),
                size_bytes: size.and_then(|size| size.trim().parse::<u64>().ok()),
            }
        })
        .filter(|database| !database.name.is_empty())
        .collect()
}

/// Plain one-name-per-line output (MongoDB).
fn parse_name_lines(raw: &str) -> Vec<ServerDatabaseDto> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|name| ServerDatabaseDto {
            name: name.to_string(),
            size_bytes: None,
        })
        .collect()
}

fn mysql_report() -> DatabaseServerDto {
    let cli = on_path(&["mysql.exe", "mysql"]);
    let port = 3306;
    let running = is_open(port);
    let mut report = DatabaseServerDto {
        id: "mysql".into(),
        label: "MySQL / MariaDB".into(),
        version: cli.as_deref().and_then(|binary| {
            let out = hidden_command(binary).arg("--version").output().ok()?;
            let text = String::from_utf8_lossy(&out.stdout).to_string()
                + &String::from_utf8_lossy(&out.stderr);
            mysql_version(&text)
        }),
        cli_path: cli.as_ref().map(|path| path.display().to_string()),
        port,
        running,
        databases: Vec::new(),
        error: None,
    };

    let (Some(binary), true) = (cli.as_ref(), running) else {
        report.error = Some(if running {
            "The server is running, but no MySQL client is on PATH to list its databases.".into()
        } else {
            "The server is not running.".into()
        });
        return report;
    };

    // Deliberately password-less: root with an empty password is the XAMPP
    // default. A refusal is reported, never worked around with stored secrets.
    let query = "SELECT s.schema_name, COALESCE(SUM(t.data_length + t.index_length), 0) \
                 FROM information_schema.schemata s \
                 LEFT JOIN information_schema.tables t ON t.table_schema = s.schema_name \
                 GROUP BY s.schema_name ORDER BY s.schema_name";
    match output_or_error(
        binary,
        &[
            "--protocol=TCP",
            "-u",
            "root",
            "--connect-timeout=3",
            "--batch",
            "--skip-column-names",
            "-e",
            query,
        ],
    ) {
        Ok(stdout) => report.databases = parse_name_size_lines(&stdout),
        Err(error) => report.error = Some(error),
    }
    report
}

fn mongodb_report() -> DatabaseServerDto {
    let cli = on_path(&["mongosh.exe", "mongosh"]);
    let port = 27017;
    let running = is_open(port);
    let mut report = DatabaseServerDto {
        id: "mongodb".into(),
        label: "MongoDB".into(),
        // mongosh's own version is not the server's; `mongod` reports the
        // build even while the server is stopped.
        version: on_path(&["mongod.exe", "mongod"])
            .as_deref()
            .and_then(|binary| cli_version(binary, &["--version"])),
        cli_path: cli.as_ref().map(|path| path.display().to_string()),
        port,
        running,
        databases: Vec::new(),
        error: None,
    };

    let (Some(binary), true) = (cli.as_ref(), running) else {
        report.error = Some(if running {
            "The server is running, but mongosh is not installed to list its databases.".into()
        } else {
            "The server is not running.".into()
        });
        return report;
    };

    // The build string is the only version the local server exposes without a
    // connection; ask it while we are connected anyway.
    let script = "const i = db.adminCommand({buildInfo:1}); \
                  print('__version__' + i.version); \
                  db.adminCommand({listDatabases:1}).databases.forEach(d => print(d.name))";
    match output_or_error(binary, &["--quiet", "--norc", "--eval", script]) {
        Ok(stdout) => {
            let mut version = None;
            let mut names = String::new();
            for line in stdout.lines() {
                if let Some(rest) = line.trim().strip_prefix("__version__") {
                    version = Some(rest.trim().to_string());
                } else {
                    names.push_str(line);
                    names.push('\n');
                }
            }
            report.version = version;
            report.databases = parse_name_lines(&names);
        }
        Err(error) => report.error = Some(error),
    }
    report
}

fn postgres_report() -> DatabaseServerDto {
    let cli = on_path(&["psql.exe", "psql"]);
    let port = 5432;
    let running = is_open(port);
    let mut report = DatabaseServerDto {
        id: "postgres".into(),
        label: "PostgreSQL".into(),
        version: cli
            .as_deref()
            .and_then(|binary| cli_version(binary, &["--version"])),
        cli_path: cli.as_ref().map(|path| path.display().to_string()),
        port,
        running,
        databases: Vec::new(),
        error: None,
    };

    // Only a server with no CLI on PATH is worth reporting as installed-but-
    // undiscoverable; without psql we do not pretend to know more.
    report.error = Some(if report.cli_path.is_none() {
        "No PostgreSQL client (psql) is on PATH.".into()
    } else if running {
        "psql needs credentials to list databases, and this app never stores them.".into()
    } else {
        "The server is not running.".into()
    });
    report
}

pub fn reports() -> Vec<DatabaseServerDto> {
    // Concurrently: each probe may wait on a TCP connect or a CLI spawn.
    let handles: Vec<_> = [
        std::thread::spawn(mysql_report),
        std::thread::spawn(mongodb_report),
        std::thread::spawn(postgres_report),
    ]
    .into_iter()
    .collect();
    handles
        .into_iter()
        .filter_map(|handle| handle.join().ok())
        // Nothing installed and nothing listening means the engine simply isn't
        // part of this machine — leave it out of the page entirely.
        .filter(|report| report.cli_path.is_some() || report.running)
        .collect()
}

#[tauri::command]
pub async fn database_servers() -> AppResult<Vec<DatabaseServerDto>> {
    blocking(|| Ok(reports())).await
}

// ---------------------------------------------------------------------------
// Tables and rows inside a server database.
// ---------------------------------------------------------------------------

const MAX_ROWS: u16 = 500;

/// Names are checked before they reach a query string: engines quote
/// identifiers differently and one bad character must never reach the CLI.
fn check_name(value: &str, what: &str) -> AppResult<()> {
    if value.is_empty() || value.len() > 128 || value.chars().any(char::is_control) {
        return Err(AppError::InvalidName(format!("Invalid {what} name")));
    }
    Ok(())
}

pub(super) fn mysql_identifier(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn sql_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// MySQL batch mode escapes tabs/newlines with a backslash.
fn mysql_unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

pub(super) fn mysql_query(
    binary: &Path,
    query: &str,
    skip_columns: bool,
) -> Result<String, String> {
    let mut args = vec![
        "--protocol=TCP",
        "-u",
        "root",
        "--connect-timeout=3",
        "--batch",
    ];
    if skip_columns {
        args.push("--skip-column-names");
    }
    args.push("-e");
    args.push(query);
    output_or_error(binary, &args)
}

fn mysql_tables(binary: &Path, database: &str) -> AppResult<Vec<ServerTableDto>> {
    let query = format!(
        "SELECT table_name, table_rows FROM information_schema.tables \
         WHERE table_schema = {} ORDER BY table_name",
        sql_literal(database)
    );
    let stdout = mysql_query(binary, &query, true).map_err(AppError::Shell)?;
    Ok(stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (name, rows) = line.split_once('\t').unwrap_or((line, ""));
            ServerTableDto {
                name: mysql_unescape(name),
                rows: rows.trim().parse::<u64>().ok(),
            }
        })
        .collect())
}

fn mysql_rows(
    binary: &Path,
    database: &str,
    table: &str,
    limit: u16,
    offset: u64,
) -> AppResult<TableRowsDto> {
    let qualified = format!("{}.{}", mysql_identifier(database), mysql_identifier(table));
    let count_query = format!("SELECT count(*) FROM {qualified}");
    let total_rows = mysql_query(binary, &count_query, true)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok());

    let query = format!("SELECT * FROM {qualified} LIMIT {limit} OFFSET {offset}");
    // Header row is kept: it is the only place the column names come from.
    let stdout = mysql_query(binary, &query, false).map_err(AppError::Shell)?;
    let mut lines = stdout.lines();
    let columns: Vec<String> = lines
        .next()
        .map(|line| line.split('\t').map(mysql_unescape).collect())
        .unwrap_or_default();
    let rows: Vec<Vec<Option<String>>> = lines
        .filter(|line| !line.is_empty())
        .map(|line| {
            // The client prints NULL for SQL NULL in batch mode.
            line.split('\t')
                .map(|cell| {
                    if cell == "NULL" {
                        None
                    } else {
                        Some(mysql_unescape(cell))
                    }
                })
                .collect()
        })
        .collect();
    Ok(TableRowsDto {
        truncated: total_rows.is_some_and(|total| total > offset + rows.len() as u64),
        columns,
        rows,
        total_rows,
        offset,
    })
}

fn mongosh(binary: &Path, script: &str, env: &[(&str, String)]) -> Result<String, String> {
    let mut command = hidden_command(binary);
    command.args(["--quiet", "--norc", "--eval", script]);
    for (key, value) in env {
        command.env(key, value);
    }
    match command.output() {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).to_string()),
        Ok(out) => {
            let message = first_line(&String::from_utf8_lossy(&out.stderr));
            Err(if message.is_empty() {
                format!("mongosh exited with {}", out.status)
            } else {
                message
            })
        }
        Err(error) => Err(format!("could not run mongosh: {error}")),
    }
}

fn mongodb_tables(binary: &Path, database: &str) -> AppResult<Vec<ServerTableDto>> {
    // Collection names travel through the environment, never through the
    // script text — the script itself is fixed.
    let script = "const n = db.getSiblingDB(process.env.NEXUS_DB); \
                  const out = n.getCollectionNames().sort().map(name => { \
                    let rows = null; \
                    try { rows = n.getCollection(name).estimatedDocumentCount(); } catch (e) {} \
                    return { name, rows }; \
                  }); \
                  print('__json__' + JSON.stringify(out));";
    let stdout =
        mongosh(binary, script, &[("NEXUS_DB", database.to_string())]).map_err(AppError::Shell)?;
    let payload = stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("__json__"))
        .ok_or_else(|| AppError::Parse("mongosh did not return a collection list".into()))?;
    let parsed: Vec<serde_json::Value> = serde_json::from_str(payload)
        .map_err(|e| AppError::Parse(format!("Unreadable collection list: {e}")))?;
    Ok(parsed
        .iter()
        .filter_map(|entry| {
            Some(ServerTableDto {
                name: entry.get("name")?.as_str()?.to_string(),
                rows: entry.get("rows").and_then(serde_json::Value::as_u64),
            })
        })
        .collect())
}

/// One JSON value as a cell: primitives as text, documents as compact JSON.
fn json_cell(value: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Number(number) => Some(number.to_string()),
        // Extended JSON wraps ids/dates in a single `$key` object.
        Value::Object(map) if map.len() == 1 && map.keys().next()?.starts_with('$') => {
            json_cell(map.values().next()?)
        }
        other => Some(other.to_string()),
    }
}

fn mongodb_rows(
    binary: &Path,
    database: &str,
    collection: &str,
    limit: u16,
    offset: u64,
) -> AppResult<TableRowsDto> {
    let script = "const c = db.getSiblingDB(process.env.NEXUS_DB).getCollection(process.env.NEXUS_COLLECTION); \
                  print('__total__' + c.estimatedDocumentCount()); \
                  print('__json__' + EJSON.stringify(c.find().skip(Number(process.env.NEXUS_OFFSET)).limit(Number(process.env.NEXUS_LIMIT)).toArray()));";
    let stdout = mongosh(
        binary,
        script,
        &[
            ("NEXUS_DB", database.to_string()),
            ("NEXUS_COLLECTION", collection.to_string()),
            ("NEXUS_LIMIT", limit.to_string()),
            ("NEXUS_OFFSET", offset.to_string()),
        ],
    )
    .map_err(AppError::Shell)?;

    let total_rows = stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("__total__"))
        .and_then(|raw| raw.trim().parse::<u64>().ok());
    let payload = stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("__json__"))
        .ok_or_else(|| AppError::Parse("mongosh did not return documents".into()))?;
    let documents: Vec<serde_json::Value> = serde_json::from_str(payload)
        .map_err(|e| AppError::Parse(format!("Unreadable documents: {e}")))?;

    let mut columns: Vec<String> = Vec::new();
    for document in &documents {
        if let Some(map) = document.as_object() {
            for key in map.keys() {
                if !columns.iter().any(|existing| existing == key) {
                    columns.push(key.clone());
                }
            }
        }
    }
    let rows = documents
        .iter()
        .map(|document| {
            let map = document.as_object();
            columns
                .iter()
                .map(|column| map.and_then(|map| map.get(column)).and_then(json_cell))
                .collect()
        })
        .collect::<Vec<_>>();

    Ok(TableRowsDto {
        truncated: total_rows.is_some_and(|total| total > offset + rows.len() as u64),
        columns,
        rows,
        total_rows,
        offset,
    })
}

pub(super) fn cli_or_error(names: &[&str], engine: &str) -> AppResult<PathBuf> {
    on_path(names).ok_or_else(|| {
        AppError::Unsupported(format!(
            "The {engine} client is not on PATH, so Nexus cannot read its tables."
        ))
    })
}

/// Batch-mode output → header cells + data rows. Same escaping rules as
/// `mysql_rows`; `NULL` is the client's literal for a SQL NULL.
pub(super) fn parse_mysql_batch(stdout: &str) -> (Vec<String>, Vec<Vec<Option<String>>>) {
    let mut lines = stdout.lines();
    let columns: Vec<String> = lines
        .next()
        .map(|line| line.split('\t').map(mysql_unescape).collect())
        .unwrap_or_default();
    let rows = lines
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split('\t')
                .map(|cell| {
                    if cell == "NULL" {
                        None
                    } else {
                        Some(mysql_unescape(cell))
                    }
                })
                .collect()
        })
        .collect();
    (columns, rows)
}

// ---------------------------------------------------------------------------
// Schema structure (phpMyAdmin's "Structure" tab, pgAdmin's table node).
// ---------------------------------------------------------------------------

/// Batch-mode query without a header row, cells already unescaped.
fn mysql_grid(binary: &Path, query: &str) -> AppResult<Vec<Vec<Option<String>>>> {
    let stdout = mysql_query(binary, query, true).map_err(AppError::Shell)?;
    Ok(stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split('\t')
                .map(|cell| {
                    if cell == "NULL" {
                        None
                    } else {
                        Some(mysql_unescape(cell))
                    }
                })
                .collect()
        })
        .collect())
}

fn cell_text(cell: &Option<String>) -> String {
    cell.clone().unwrap_or_default()
}

fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn mysql_schema(binary: &Path, database: &str, table: &str) -> AppResult<TableSchemaDto> {
    let schema = sql_literal(database);
    let name = sql_literal(table);
    let qualified = format!("{}.{}", mysql_identifier(database), mysql_identifier(table));

    let column_rows = mysql_grid(
        binary,
        &format!(
            "SELECT column_name, column_type, is_nullable, column_default, column_key, extra, column_comment \
             FROM information_schema.columns WHERE table_schema = {schema} AND table_name = {name} \
             ORDER BY ordinal_position"
        ),
    )?;
    if column_rows.is_empty() {
        // Either the table is gone or the name is not readable — never claim an
        // empty schema.
        return Err(AppError::NotFound(format!(
            "MySQL did not report any column for {database}.{table}"
        )));
    }
    let columns = column_rows
        .iter()
        .map(|row| {
            let extra = cell_text(&row.get(5).cloned().flatten());
            let comment = cell_text(&row.get(6).cloned().flatten());
            let extras: Vec<String> = [extra, comment]
                .into_iter()
                .filter(|value| !value.trim().is_empty())
                .collect();
            ColumnDto {
                name: cell_text(&row.first().cloned().flatten()),
                data_type: cell_text(&row.get(1).cloned().flatten()),
                nullable: cell_text(&row.get(2).cloned().flatten()).eq_ignore_ascii_case("YES"),
                default_value: row.get(3).cloned().flatten(),
                primary_key: cell_text(&row.get(4).cloned().flatten()) == "PRI",
                extra: (!extras.is_empty()).then(|| extras.join(" · ")),
            }
        })
        .collect();

    let index_rows = mysql_grid(
        binary,
        &format!(
            "SELECT index_name, column_name, non_unique, index_type \
             FROM information_schema.statistics WHERE table_schema = {schema} AND table_name = {name} \
             ORDER BY index_name, seq_in_index"
        ),
    )?;
    let mut indexes: Vec<IndexDto> = Vec::new();
    for row in index_rows {
        let index_name = cell_text(&row.first().cloned().flatten());
        let column = cell_text(&row.get(1).cloned().flatten());
        let unique = cell_text(&row.get(2).cloned().flatten()) == "0";
        let kind = cell_text(&row.get(3).cloned().flatten());
        match indexes.iter_mut().find(|index| index.name == index_name) {
            Some(index) => index.columns.push(column),
            None => indexes.push(IndexDto {
                name: index_name,
                columns: vec![column],
                unique,
                kind: (!kind.is_empty()).then_some(kind),
            }),
        }
    }

    let key_rows = mysql_grid(
        binary,
        &format!(
            "SELECT k.constraint_name, k.column_name, k.referenced_table_name, k.referenced_column_name, \
                    r.delete_rule, r.update_rule \
             FROM information_schema.key_column_usage k \
             JOIN information_schema.referential_constraints r \
               ON r.constraint_schema = k.constraint_schema AND r.constraint_name = k.constraint_name \
             WHERE k.table_schema = {schema} AND k.table_name = {name} \
               AND k.referenced_table_name IS NOT NULL \
             ORDER BY k.constraint_name, k.ordinal_position"
        ),
    )?;
    let mut foreign_keys: Vec<ForeignKeyDto> = Vec::new();
    for row in key_rows {
        let constraint = cell_text(&row.first().cloned().flatten());
        let from = cell_text(&row.get(1).cloned().flatten());
        let to_table = cell_text(&row.get(2).cloned().flatten());
        let to_column = cell_text(&row.get(3).cloned().flatten());
        match foreign_keys
            .iter_mut()
            .find(|key| key.name.as_deref() == Some(constraint.as_str()))
        {
            Some(key) => {
                key.from_columns.push(from);
                key.to_columns.push(to_column);
            }
            None => foreign_keys.push(ForeignKeyDto {
                name: Some(constraint),
                from_columns: vec![from],
                to_table,
                to_columns: vec![to_column],
                on_delete: row.get(4).cloned().flatten(),
                on_update: row.get(5).cloned().flatten(),
            }),
        }
    }

    let ddl = mysql_query(binary, &format!("SHOW CREATE TABLE {qualified}"), false)
        .ok()
        .and_then(|stdout| {
            let (_, rows) = parse_mysql_batch(&stdout);
            rows.into_iter()
                .next()
                .and_then(|row| row.get(1).cloned().flatten())
        });

    let row_count = mysql_grid(binary, &format!("SELECT count(*) FROM {qualified}"))
        .ok()
        .and_then(|rows| rows.first().and_then(|row| row.first().cloned().flatten()))
        .and_then(|raw| raw.trim().parse::<u64>().ok());

    let mut facts: Vec<FactDto> = Vec::new();
    if let Ok(rows) = mysql_grid(
        binary,
        &format!(
            "SELECT engine, table_collation, auto_increment, data_length, index_length, table_comment \
             FROM information_schema.tables WHERE table_schema = {schema} AND table_name = {name}"
        ),
    ) {
        if let Some(row) = rows.first() {
            let value = |index: usize| cell_text(&row.get(index).cloned().flatten());
            for (label, index) in [
                ("Engine", 0),
                ("Collation", 1),
                ("Auto increment", 2),
                ("Data length", 3),
                ("Index length", 4),
                ("Comment", 5),
            ] {
                let text = value(index);
                if !text.is_empty() && text != "NULL" {
                    facts.push(fact(label, text));
                }
            }
        }
    }

    Ok(TableSchemaDto {
        name: table.to_string(),
        columns,
        indexes,
        foreign_keys,
        row_count,
        ddl,
        facts,
    })
}

fn mysql_overview(binary: &Path, database: &str) -> AppResult<OverviewDto> {
    let schema = sql_literal(database);
    let mut facts = Vec::new();
    if let Ok(rows) = mysql_grid(binary, "SELECT version()") {
        if let Some(version) = rows.first().and_then(|row| row.first().cloned().flatten()) {
            facts.push(fact("Server version", version));
        }
    }
    if let Ok(rows) = mysql_grid(
        binary,
        &format!(
            "SELECT default_character_set_name, default_collation_name \
             FROM information_schema.schemata WHERE schema_name = {schema}"
        ),
    ) {
        if let Some(row) = rows.first() {
            facts.push(fact(
                "Character set",
                cell_text(&row.first().cloned().flatten()),
            ));
            facts.push(fact("Collation", cell_text(&row.get(1).cloned().flatten())));
        }
    }
    if let Ok(rows) = mysql_grid(
        binary,
        &format!(
            "SELECT count(*), COALESCE(SUM(data_length + index_length), 0), COALESCE(SUM(table_rows), 0) \
             FROM information_schema.tables WHERE table_schema = {schema}"
        ),
    ) {
        if let Some(row) = rows.first() {
            facts.push(fact("Tables", cell_text(&row.first().cloned().flatten())));
            if let Ok(bytes) = cell_text(&row.get(1).cloned().flatten()).parse::<u64>() {
                facts.push(fact("Size", human_bytes(bytes)));
            }
            facts.push(fact(
                "Rows (estimated)",
                cell_text(&row.get(2).cloned().flatten()),
            ));
        }
    }
    Ok(OverviewDto { facts })
}

/// Mongo has no schema, so the structure view reports what a sample of the
/// collection actually contains — field paths with their BSON types — and the
/// collection's real indexes. It says how many documents it looked at.
fn mongodb_schema(binary: &Path, database: &str, collection: &str) -> AppResult<TableSchemaDto> {
    let script = "const c = db.getSiblingDB(process.env.NEXUS_DB).getCollection(process.env.NEXUS_COLLECTION); \
                  const total = c.estimatedDocumentCount(); \
                  const sample = c.aggregate([{ $sample: { size: Number(process.env.NEXUS_SAMPLE) } }]).toArray(); \
                  const fields = {}; \
                  function typeName(v) { \
                    if (v === null) return 'null'; \
                    if (Array.isArray(v)) return 'array'; \
                    if (v instanceof Date) return 'date'; \
                    if (typeof v === 'object') return v._bsontype ? String(v._bsontype).toLowerCase() : 'object'; \
                    return typeof v; \
                  } \
                  function walk(doc, prefix, depth) { \
                    for (const key of Object.keys(doc)) { \
                      const path = prefix ? prefix + '.' + key : key; \
                      const entry = fields[path] || (fields[path] = { name: path, types: {}, present: 0 }); \
                      entry.present += 1; \
                      const value = doc[key]; \
                      entry.types[typeName(value)] = true; \
                      if (value && typeof value === 'object' && !Array.isArray(value) && !value._bsontype && depth < 2) { \
                        walk(value, path, depth + 1); \
                      } \
                    } \
                  } \
                  for (const doc of sample) walk(doc, '', 0); \
                  const out = { \
                    total: total, \
                    sampled: sample.length, \
                    fields: Object.values(fields).map(f => ({ name: f.name, types: Object.keys(f.types).sort(), present: f.present })), \
                    indexes: c.getIndexes().map(i => ({ name: i.name, unique: !!i.unique, columns: Object.keys(i.key || {}) })) \
                  }; \
                  print('__json__' + EJSON.stringify(out));";
    let stdout = mongosh(
        binary,
        script,
        &[
            ("NEXUS_DB", database.to_string()),
            ("NEXUS_COLLECTION", collection.to_string()),
            ("NEXUS_SAMPLE", "200".to_string()),
        ],
    )
    .map_err(AppError::Shell)?;
    let payload = stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("__json__"))
        .ok_or_else(|| AppError::Parse("mongosh did not return a schema sample".into()))?;
    let parsed: serde_json::Value = serde_json::from_str(payload)
        .map_err(|e| AppError::Parse(format!("Unreadable schema sample: {e}")))?;

    let sampled = parsed
        .get("sampled")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let total = parsed.get("total").and_then(serde_json::Value::as_u64);

    let indexes: Vec<IndexDto> = parsed
        .get("indexes")
        .and_then(serde_json::Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    Some(IndexDto {
                        name: entry.get("name")?.as_str()?.to_string(),
                        columns: entry
                            .get("columns")
                            .and_then(serde_json::Value::as_array)
                            .map(|columns| {
                                columns
                                    .iter()
                                    .filter_map(|column| column.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        unique: entry
                            .get("unique")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false),
                        kind: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let columns: Vec<ColumnDto> = parsed
        .get("fields")
        .and_then(serde_json::Value::as_array)
        .map(|fields| {
            fields
                .iter()
                .filter_map(|field| {
                    let name = field.get("name")?.as_str()?.to_string();
                    let types: Vec<String> = field
                        .get("types")
                        .and_then(serde_json::Value::as_array)
                        .map(|types| {
                            types
                                .iter()
                                .filter_map(|t| t.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    let present = field
                        .get("present")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0);
                    Some(ColumnDto {
                        primary_key: name == "_id",
                        data_type: types.join(" | "),
                        nullable: sampled == 0 || present < sampled,
                        name,
                        default_value: None,
                        extra: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(TableSchemaDto {
        name: collection.to_string(),
        columns,
        indexes,
        // MongoDB enforces no foreign keys, so there is nothing to report.
        foreign_keys: Vec::new(),
        row_count: total,
        ddl: None,
        facts: vec![
            fact(
                "Documents",
                total
                    .map(|total| total.to_string())
                    .unwrap_or_else(|| "unknown".into()),
            ),
            fact("Schema sampled from", format!("{sampled} document(s)")),
        ],
    })
}

fn mongodb_overview(binary: &Path, database: &str) -> AppResult<OverviewDto> {
    let script = "const s = db.getSiblingDB(process.env.NEXUS_DB).stats(); \
                  print('__json__' + EJSON.stringify({ \
                    collections: s.collections, views: s.views, objects: s.objects, \
                    dataSize: s.dataSize, storageSize: s.storageSize, \
                    indexSize: s.indexSize, indexes: s.indexes, avgObjSize: s.avgObjSize \
                  }));";
    let stdout =
        mongosh(binary, script, &[("NEXUS_DB", database.to_string())]).map_err(AppError::Shell)?;
    let payload = stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("__json__"))
        .ok_or_else(|| AppError::Parse("mongosh did not return database stats".into()))?;
    let parsed: serde_json::Value = serde_json::from_str(payload)
        .map_err(|e| AppError::Parse(format!("Unreadable database stats: {e}")))?;
    let number = |key: &str| {
        parsed
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .map(|value| value.to_string())
    };
    let mut facts = Vec::new();
    for (label, key) in [("Collections", "collections"), ("Views", "views")] {
        if let Some(value) = number(key) {
            facts.push(fact(label, value));
        }
    }
    if let Some(documents) = number("objects") {
        facts.push(fact("Documents", documents));
    }
    for (label, key) in [
        ("Data size", "dataSize"),
        ("Storage size", "storageSize"),
        ("Index size", "indexSize"),
        ("Average document", "avgObjSize"),
    ] {
        if let Some(bytes) = parsed.get(key).and_then(serde_json::Value::as_u64) {
            facts.push(fact(label, human_bytes(bytes)));
        }
    }
    if let Some(indexes) = number("indexes") {
        facts.push(fact("Indexes", indexes));
    }
    Ok(OverviewDto { facts })
}

pub fn server_schema(server_id: &str, database: &str, table: &str) -> AppResult<TableSchemaDto> {
    check_name(database, "database")?;
    check_name(table, "table")?;
    match server_id {
        "mysql" => mysql_schema(
            &cli_or_error(&["mysql.exe", "mysql"], "MySQL")?,
            database,
            table,
        ),
        "mongodb" => mongodb_schema(
            &cli_or_error(&["mongosh.exe", "mongosh"], "MongoDB")?,
            database,
            table,
        ),
        "postgres" => Err(AppError::Unsupported(
            "PostgreSQL needs psql credentials to describe a table, and Nexus never stores them."
                .into(),
        )),
        other => Err(AppError::Unsupported(format!(
            "Unknown database engine: {other}"
        ))),
    }
}

pub fn server_overview(server_id: &str, database: &str) -> AppResult<OverviewDto> {
    check_name(database, "database")?;
    match server_id {
        "mysql" => mysql_overview(&cli_or_error(&["mysql.exe", "mysql"], "MySQL")?, database),
        "mongodb" => mongodb_overview(
            &cli_or_error(&["mongosh.exe", "mongosh"], "MongoDB")?,
            database,
        ),
        "postgres" => Err(AppError::Unsupported(
            "PostgreSQL needs psql credentials to report database properties.".into(),
        )),
        other => Err(AppError::Unsupported(format!(
            "Unknown database engine: {other}"
        ))),
    }
}

/// Run one user statement against a MySQL/MariaDB database. `database` scopes
/// the session with `USE` so unqualified table names work, exactly like typing
/// into the `mysql` client. Statements without a result set return no rows.
pub fn execute_mysql(server_id: &str, database: &str, sql: &str) -> AppResult<SqlResultDto> {
    match server_id {
        "mysql" => {}
        "postgres" | "mongodb" => {
            return Err(AppError::Unsupported(
                "The SQL console supports MySQL and SQLite on this machine.".into(),
            ))
        }
        other => {
            return Err(AppError::Unsupported(format!(
                "Unknown database engine: {other}"
            )))
        }
    }
    if !database.is_empty() {
        check_name(database, "database")?;
    }
    let binary = cli_or_error(&["mysql.exe", "mysql", "mariadb.exe", "mariadb"], "MySQL")?;
    let query = if database.is_empty() {
        sql.to_string()
    } else {
        format!("USE {};\n{sql}", mysql_identifier(database))
    };
    let stdout = mysql_query(&binary, &query, false).map_err(AppError::Shell)?;
    let (columns, rows) = parse_mysql_batch(&stdout);
    Ok(SqlResultDto {
        columns,
        rows,
        // The client does not report affected rows in batch mode; saying "0"
        // would be a fabricated count, so a statement without a result set is
        // reported as executed by the UI instead.
        rows_affected: 0,
    })
}

pub fn server_tables(server_id: &str, database: &str) -> AppResult<Vec<ServerTableDto>> {
    check_name(database, "database")?;
    match server_id {
        "mysql" => mysql_tables(&cli_or_error(&["mysql.exe", "mysql"], "MySQL")?, database),
        "mongodb" => mongodb_tables(
            &cli_or_error(&["mongosh.exe", "mongosh"], "MongoDB")?,
            database,
        ),
        "postgres" => Err(AppError::Unsupported(
            "PostgreSQL needs psql credentials to list tables, and Nexus never stores them.".into(),
        )),
        other => Err(AppError::Unsupported(format!(
            "Unknown database engine: {other}"
        ))),
    }
}

pub fn server_rows(
    server_id: &str,
    database: &str,
    table: &str,
    limit: u16,
    offset: u64,
) -> AppResult<TableRowsDto> {
    check_name(database, "database")?;
    check_name(table, "table")?;
    let limit = limit.clamp(1, MAX_ROWS);
    match server_id {
        "mysql" => mysql_rows(
            &cli_or_error(&["mysql.exe", "mysql"], "MySQL")?,
            database,
            table,
            limit,
            offset,
        ),
        "mongodb" => mongodb_rows(
            &cli_or_error(&["mongosh.exe", "mongosh"], "MongoDB")?,
            database,
            table,
            limit,
            offset,
        ),
        "postgres" => Err(AppError::Unsupported(
            "PostgreSQL needs psql credentials to read rows, and Nexus never stores them.".into(),
        )),
        other => Err(AppError::Unsupported(format!(
            "Unknown database engine: {other}"
        ))),
    }
}

#[tauri::command]
pub async fn database_server_exec(
    app: tauri::AppHandle,
    server_id: String,
    database: String,
    sql: String,
) -> AppResult<SqlResultDto> {
    if sql.trim().is_empty() {
        return Err(AppError::InvalidName("Enter a SQL statement".into()));
    }
    if super::database::is_destructive(&sql) {
        super::database::guard_write(&app, &sql)?;
    }
    blocking(move || execute_mysql(&server_id, &database, &sql)).await
}

#[tauri::command]
pub async fn database_server_tables(
    server_id: String,
    database: String,
) -> AppResult<Vec<ServerTableDto>> {
    blocking(move || server_tables(&server_id, &database)).await
}

#[tauri::command]
pub async fn database_server_rows(
    server_id: String,
    database: String,
    table: String,
    limit: Option<u16>,
    offset: Option<u32>,
) -> AppResult<TableRowsDto> {
    blocking(move || {
        server_rows(
            &server_id,
            &database,
            &table,
            limit.unwrap_or(100),
            offset.unwrap_or(0) as u64,
        )
    })
    .await
}

#[tauri::command]
pub async fn database_server_schema(
    server_id: String,
    database: String,
    table: String,
) -> AppResult<TableSchemaDto> {
    blocking(move || server_schema(&server_id, &database, &table)).await
}

#[tauri::command]
pub async fn database_server_overview(
    server_id: String,
    database: String,
) -> AppResult<OverviewDto> {
    blocking(move || server_overview(&server_id, &database)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_versions_from_cli_output() {
        // The protocol version (15.1) must never be reported as the server version.
        assert_eq!(
            mysql_version(
                "C:\\xampp\\mysql\\bin\\mysql.exe  Ver 15.1 Distrib 10.6.21-MariaDB, for Win64 (AMD64)"
            ),
            Some("10.6.21".into())
        );
        assert_eq!(version_token("db version v8.0.6"), Some("8.0.6".into()));
        assert_eq!(version_token("psql (PostgreSQL) 17.2"), Some("17.2".into()));
        assert_eq!(version_token("no version"), None);
        assert_eq!(version_token("Ver 15.1"), Some("15.1".into()));
    }

    #[test]
    fn parses_mysql_name_size_rows() {
        let raw = "information_schema\t0\ncar_rental\t1048576\nempty\t0\n\n";
        let databases = parse_name_size_lines(raw);
        assert_eq!(databases.len(), 3);
        assert_eq!(databases[1].name, "car_rental");
        assert_eq!(databases[1].size_bytes, Some(1_048_576));
        assert_eq!(databases[2].size_bytes, Some(0));
    }

    #[test]
    fn parses_mysql_rows_with_header_and_nulls() {
        let raw = "id\tname\tnote\n1\tAda\tNULL\n2\tline\\nbreak\ttab\\there\n";
        let mut lines = raw.lines();
        let columns: Vec<String> = lines
            .next()
            .map(|line| line.split('\t').map(mysql_unescape).collect())
            .unwrap_or_default();
        assert_eq!(columns, vec!["id", "name", "note"]);
        let row = lines.next().unwrap();
        let cells: Vec<Option<String>> = row
            .split('\t')
            .map(|cell| {
                if cell == "NULL" {
                    None
                } else {
                    Some(mysql_unescape(cell))
                }
            })
            .collect();
        assert_eq!(cells, vec![Some("1".into()), Some("Ada".into()), None]);
        assert_eq!(mysql_unescape("line\\nbreak"), "line\nbreak");
        assert_eq!(mysql_unescape("tab\\there"), "tab\there");
    }

    #[test]
    fn quotes_identifiers_and_rejects_bad_names() {
        assert_eq!(mysql_identifier("my db"), "`my db`");
        assert_eq!(mysql_identifier("we`ird"), "`we``ird`");
        assert_eq!(sql_literal("it's"), "'it''s'");
        assert!(check_name("", "database").is_err());
        assert!(check_name("bad\nname", "database").is_err());
        assert!(check_name("fine_name", "database").is_ok());
    }

    #[test]
    fn renders_mongo_values_as_cells() {
        use serde_json::json;
        assert_eq!(json_cell(&json!(null)), None);
        assert_eq!(json_cell(&json!("text")), Some("text".into()));
        assert_eq!(json_cell(&json!(42)), Some("42".into()));
        assert_eq!(
            json_cell(&json!({"$oid": "65f000000000000000000000"})),
            Some("65f000000000000000000000".into())
        );
        assert_eq!(
            json_cell(&json!({"a": 1, "b": [2]})),
            Some("{\"a\":1,\"b\":[2]}".into())
        );
    }

    #[test]
    fn parses_name_only_output() {
        let databases = parse_name_lines("admin\nconfig\nlocal\n\n");
        assert_eq!(databases.len(), 3);
        assert_eq!(databases[0].name, "admin");
        assert_eq!(databases[0].size_bytes, None);
    }

    /// Real-machine proof: lists tables and reads the first few rows from the
    /// first non-system database of every reachable engine here.
    #[test]
    #[ignore]
    fn reads_tables_and_rows_on_this_machine() {
        let servers = reports();
        for server in &servers {
            let Some(database) = server
                .databases
                .iter()
                .map(|database| database.name.as_str())
                .find(|name| !matches!(*name, "information_schema" | "admin" | "config" | "local"))
            else {
                continue;
            };
            match server_tables(&server.id, database) {
                Ok(tables) => {
                    println!("{} {database}: {} table(s)", server.label, tables.len());
                    for table in tables.iter().take(5) {
                        println!("  {} {:?}", table.name, table.rows);
                    }
                    if let Some(table) = tables
                        .iter()
                        .find(|table| table.rows.is_none_or(|rows| rows > 0))
                    {
                        match server_rows(&server.id, database, &table.name, 3, 0) {
                            Ok(page) => {
                                println!(
                                    "  {} columns {:?}",
                                    page.columns.len(),
                                    page.columns.iter().take(8).collect::<Vec<_>>()
                                );
                                for row in page.rows.iter().take(2) {
                                    println!("  {:?}", row.iter().take(4).collect::<Vec<_>>());
                                }
                            }
                            Err(error) => println!("  row read failed: {error}"),
                        }
                    }
                }
                Err(error) => println!("{} {database}: {error}", server.label),
            }
        }
    }

    /// Real-machine proof: describes a real table through the live engine.
    #[test]
    #[ignore]
    fn reads_structure_on_this_machine() {
        for server in reports() {
            let Some(database) = server
                .databases
                .iter()
                .map(|database| database.name.as_str())
                .find(|name| !matches!(*name, "information_schema" | "admin" | "config" | "local"))
            else {
                continue;
            };
            match server_overview(&server.id, database) {
                Ok(overview) => {
                    println!("{} {database} overview:", server.label);
                    for entry in &overview.facts {
                        println!("  {} = {}", entry.label, entry.value);
                    }
                }
                Err(error) => println!("{} overview failed: {error}", server.label),
            }
            let Ok(tables) = server_tables(&server.id, database) else {
                continue;
            };
            let Some(table) = tables.first() else {
                continue;
            };
            match server_schema(&server.id, database, &table.name) {
                Ok(schema) => {
                    println!(
                        "{} {database}.{}: {} columns, {} indexes, {} keys, rows={:?}",
                        server.label,
                        table.name,
                        schema.columns.len(),
                        schema.indexes.len(),
                        schema.foreign_keys.len(),
                        schema.row_count
                    );
                    for column in schema.columns.iter().take(6) {
                        println!(
                            "  {} {} null={} pk={} default={:?} extra={:?}",
                            column.name,
                            column.data_type,
                            column.nullable,
                            column.primary_key,
                            column.default_value,
                            column.extra
                        );
                    }
                    println!(
                        "  ddl: {:?}",
                        schema
                            .ddl
                            .as_deref()
                            .map(|ddl| ddl.lines().next().unwrap_or_default())
                    );
                    assert!(
                        schema.ddl.is_some() || server.id != "mysql",
                        "MySQL must report the CREATE statement"
                    );
                    assert!(!schema.columns.is_empty(), "a table has columns");
                }
                Err(error) => println!("{} {database}.{}: {error}", server.label, table.name),
            }
        }
    }

    /// Real-machine proof: prints the servers found here.
    #[test]
    #[ignore]
    fn reports_servers_on_this_machine() {
        for server in reports() {
            println!(
                "{} {:?} port {} running={} db={} error={:?}",
                server.label,
                server.version,
                server.port,
                server.running,
                server.databases.len(),
                server.error
            );
            for database in server.databases.iter().take(5) {
                println!("  {} {:?}", database.name, database.size_bytes);
            }
        }
    }
}
