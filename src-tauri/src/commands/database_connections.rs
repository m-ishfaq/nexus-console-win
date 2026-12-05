//! Saved database connections.
//!
//! Metadata (name, engine, host, port, user, database) lives in
//! `database-connections.json` in the app data folder. The password lives in the
//! OS credential vault (Windows Credential Manager / macOS Keychain) under the
//! connection id and is only ever read to hand to a child process through its
//! environment — never on a command line, never in a log, and never back over IPC.
//!
//! Testing a connection runs one fixed query with the engine's own client. If the
//! client is not installed the command says so instead of pretending to connect.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::commands::{blocking, confirm_action, hidden_command, on_path};
use crate::error::{AppError, AppResult};

const FILE: &str = "database-connections.json";
const SERVICE: &str = "nexus-console.database";
const ENGINES: &[&str] = &["mysql", "postgres", "mongodb"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedConnection {
    id: String,
    name: String,
    engine: String,
    host: String,
    port: u16,
    user: String,
    database: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseConnectionDto {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: Option<String>,
    /// Whether the OS vault holds a password for this connection. The password
    /// itself is never part of a DTO.
    pub has_password: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseConnectionInput {
    /// `None` creates a connection; `Some` updates that connection.
    pub id: Option<String>,
    pub name: String,
    pub engine: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: Option<String>,
    /// `Some` stores this password; `None` keeps whatever is already stored.
    pub password: Option<String>,
}

fn store_path(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(FILE))
        .map_err(|e| AppError::Io(format!("no app data folder: {e}")))
}

fn load(path: &std::path::Path) -> AppResult<Vec<SavedConnection>> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&raw).map_err(|e| AppError::Parse(format!("{FILE} is not readable: {e}")))
}

fn save(path: &std::path::Path, connections: &[SavedConnection]) -> AppResult<()> {
    let json = serde_json::to_string_pretty(connections)
        .map_err(|e| AppError::Io(format!("cannot encode {FILE}: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .map_err(|e| AppError::Io(format!("cannot write {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        AppError::Io(format!("cannot replace {}: {e}", path.display()))
    })
}

// --- credential vault -------------------------------------------------------

#[cfg(any(windows, target_os = "macos"))]
fn store_password(id: &str, password: &str) -> AppResult<()> {
    keyring::Entry::new(SERVICE, id)
        .and_then(|entry| entry.set_password(password))
        .map_err(|e| AppError::Shell(format!("credential vault refused the password: {e}")))
}

#[cfg(any(windows, target_os = "macos"))]
fn read_password(id: &str) -> AppResult<Option<String>> {
    let entry = keyring::Entry::new(SERVICE, id)
        .map_err(|e| AppError::Shell(format!("credential vault: {e}")))?;
    match entry.get_password() {
        Ok(password) => Ok(Some(password)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::Shell(format!("credential vault: {e}"))),
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn delete_password(id: &str) -> AppResult<()> {
    let entry = keyring::Entry::new(SERVICE, id)
        .map_err(|e| AppError::Shell(format!("credential vault: {e}")))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::Shell(format!("credential vault: {e}"))),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn store_password(_id: &str, _password: &str) -> AppResult<()> {
    Err(AppError::Unsupported(
        "saving database passwords needs the Windows credential vault or the macOS Keychain".into(),
    ))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read_password(_id: &str) -> AppResult<Option<String>> {
    Ok(None)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn delete_password(_id: &str) -> AppResult<()> {
    Ok(())
}

// --- validation -------------------------------------------------------------

fn no_controls(value: &str, field: &str) -> AppResult<()> {
    if value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::InvalidName(format!(
            "{field} must not contain spaces or control characters"
        )));
    }
    Ok(())
}

fn validated_engine(engine: &str) -> AppResult<String> {
    let engine = engine.trim().to_lowercase();
    if !ENGINES.contains(&engine.as_str()) {
        return Err(AppError::InvalidName(format!(
            "unknown database engine: {engine}"
        )));
    }
    Ok(engine)
}

fn validated_host(host: &str) -> AppResult<String> {
    let host = host.trim();
    if host.is_empty() || host.len() > 253 {
        return Err(AppError::InvalidName(
            "host must be 1–253 characters".into(),
        ));
    }
    no_controls(host, "host")?;
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'))
    {
        return Err(AppError::InvalidName(
            "host may only contain letters, digits, dots, dashes, underscores and brackets".into(),
        ));
    }
    Ok(host.to_string())
}

fn validated_user(user: &str) -> AppResult<String> {
    let user = user.trim();
    if user.is_empty() || user.len() > 128 {
        return Err(AppError::InvalidName(
            "user must be 1–128 characters".into(),
        ));
    }
    no_controls(user, "user")?;
    // A leading dash would be read as an option by every client CLI.
    if user.starts_with('-') {
        return Err(AppError::InvalidName(
            "user must not start with a dash".into(),
        ));
    }
    Ok(user.to_string())
}

fn validated_database(database: Option<&str>) -> AppResult<Option<String>> {
    let Some(database) = database.map(str::trim).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    if database.len() > 128 {
        return Err(AppError::InvalidName("database name is too long".into()));
    }
    no_controls(database, "database")?;
    if !database
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(AppError::InvalidName(
            "database may only contain letters, digits, dots, dashes and underscores".into(),
        ));
    }
    Ok(Some(database.to_string()))
}

fn validated_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::InvalidName("name must be 1–80 characters".into()));
    }
    if name.chars().any(char::is_control) {
        return Err(AppError::InvalidName(
            "name must not contain control characters".into(),
        ));
    }
    Ok(name.to_string())
}

fn dto(connection: &SavedConnection) -> DatabaseConnectionDto {
    DatabaseConnectionDto {
        id: connection.id.clone(),
        name: connection.name.clone(),
        engine: connection.engine.clone(),
        host: connection.host.clone(),
        port: connection.port,
        user: connection.user.clone(),
        database: connection.database.clone(),
        has_password: read_password(&connection.id).ok().flatten().is_some(),
    }
}

// --- testing ----------------------------------------------------------------

fn first_line(text: &str) -> String {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("the client failed without saying why")
        .trim()
        .to_string()
}

/// Percent-encode everything a MongoDB URI cannot carry raw.
fn uri_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        let ok = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if ok {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn mysql_version(connection: &SavedConnection, password: Option<&str>) -> AppResult<String> {
    let binary = on_path(&["mysql.exe", "mysql"])
        .ok_or_else(|| AppError::NotFound("the mysql client is not on PATH".into()))?;
    let mut command = hidden_command(binary);
    command.args([
        "--protocol=TCP",
        &format!("--host={}", connection.host),
        &format!("--port={}", connection.port),
        &format!("--user={}", connection.user),
        "--connect-timeout=5",
        "--batch",
        "--skip-column-names",
        "--execute=SELECT VERSION()",
    ]);
    if let Some(password) = password {
        command.env("MYSQL_PWD", password);
    }
    let output = command
        .output()
        .map_err(|e| AppError::Shell(format!("could not run mysql: {e}")))?;
    if !output.status.success() {
        return Err(AppError::Shell(format!(
            "mysql: {}",
            first_line(&String::from_utf8_lossy(&output.stderr))
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn postgres_version(connection: &SavedConnection, password: Option<&str>) -> AppResult<String> {
    let binary = on_path(&["psql.exe", "psql"])
        .ok_or_else(|| AppError::NotFound("the psql client is not on PATH".into()))?;
    let mut command = hidden_command(binary);
    command.args([
        &format!("--host={}", connection.host),
        &format!("--port={}", connection.port),
        &format!("--username={}", connection.user),
        &format!(
            "--dbname={}",
            connection.database.as_deref().unwrap_or("postgres")
        ),
        "--no-psqlrc",
        "--tuples-only",
        "--command=SELECT version()",
    ]);
    if let Some(password) = password {
        command.env("PGPASSWORD", password);
    }
    let output = command
        .output()
        .map_err(|e| AppError::Shell(format!("could not run psql: {e}")))?;
    if !output.status.success() {
        return Err(AppError::Shell(format!(
            "psql: {}",
            first_line(&String::from_utf8_lossy(&output.stderr))
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn mongodb_version(connection: &SavedConnection, password: Option<&str>) -> AppResult<String> {
    let binary = on_path(&["mongosh.exe", "mongosh"])
        .ok_or_else(|| AppError::NotFound("the mongosh client is not on PATH".into()))?;
    let credentials = match password {
        Some(password) => format!("{}:{}@", uri_escape(&connection.user), uri_escape(password)),
        None => String::new(),
    };
    let database = connection.database.as_deref().unwrap_or("admin");
    let uri = format!(
        "mongodb://{credentials}{}:{}/{database}",
        connection.host, connection.port
    );
    // The URI (and therefore the password) reaches mongosh through the
    // environment, never through its argument list.
    let output = hidden_command(binary)
        .args([
            "--quiet",
            "--eval",
            "const m = new Mongo(process.env.NEXUS_MONGO_URI); print(m.getDB('admin').runCommand({ buildInfo: 1 }).version);",
        ])
        .env("NEXUS_MONGO_URI", uri)
        .output()
        .map_err(|e| AppError::Shell(format!("could not run mongosh: {e}")))?;
    if !output.status.success() {
        return Err(AppError::Shell(format!(
            "mongosh: {}",
            first_line(&String::from_utf8_lossy(&output.stderr))
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn test_connection(connection: &SavedConnection, password: Option<&str>) -> AppResult<String> {
    match connection.engine.as_str() {
        "mysql" => mysql_version(connection, password),
        "postgres" => postgres_version(connection, password),
        "mongodb" => mongodb_version(connection, password),
        other => Err(AppError::InvalidName(format!(
            "unknown database engine: {other}"
        ))),
    }
}

// --- browsing (PostgreSQL without psql) ------------------------------------

fn find_connection(app: &AppHandle, id: &str) -> AppResult<SavedConnection> {
    let path = store_path(app)?;
    load(&path)?
        .into_iter()
        .find(|connection| connection.id == id)
        .ok_or_else(|| AppError::NotFound(format!("connection '{id}' not found")))
}

fn require_postgres(connection: &SavedConnection) -> AppResult<()> {
    if connection.engine != "postgres" {
        return Err(AppError::Unsupported(
            "Saved-connection browsing is wired up for PostgreSQL; MySQL and MongoDB databases are \
             browsed from their server card."
                .into(),
        ));
    }
    Ok(())
}

/// Connection to `database`, or to the connection's own database, or to
/// `postgres` when neither names one. The password is read from the vault here
/// and only lives in the client for the duration of the command.
fn pg_client(connection: &SavedConnection, database: Option<&str>) -> AppResult<postgres::Client> {
    require_postgres(connection)?;
    let database = validated_database(database.or(connection.database.as_deref()))?
        .unwrap_or_else(|| "postgres".into());
    let password = read_password(&connection.id)?;
    crate::commands::database_pg::connect(
        &connection.host,
        connection.port,
        &connection.user,
        password.as_deref(),
        &database,
    )
}

#[tauri::command]
pub async fn database_connection_databases(app: AppHandle, id: String) -> AppResult<Vec<String>> {
    blocking(move || {
        let connection = find_connection(&app, &id)?;
        let mut client = pg_client(&connection, None)?;
        crate::commands::database_pg::databases(&mut client)
    })
    .await
}

#[tauri::command]
pub async fn database_connection_tables(
    app: AppHandle,
    id: String,
    database: Option<String>,
) -> AppResult<Vec<crate::commands::database_servers::ServerTableDto>> {
    blocking(move || {
        let connection = find_connection(&app, &id)?;
        let mut client = pg_client(&connection, database.as_deref())?;
        crate::commands::database_pg::tables(&mut client)
    })
    .await
}

#[tauri::command]
pub async fn database_connection_rows(
    app: AppHandle,
    id: String,
    database: Option<String>,
    table: String,
    limit: Option<u16>,
    offset: Option<u32>,
) -> AppResult<crate::commands::database::TableRowsDto> {
    blocking(move || {
        let connection = find_connection(&app, &id)?;
        let mut client = pg_client(&connection, database.as_deref())?;
        // The table must be one the server itself just listed — the request
        // never gets to choose an arbitrary identifier.
        let known = crate::commands::database_pg::tables(&mut client)?;
        if !known.iter().any(|candidate| candidate.name == table) {
            return Err(AppError::NotFound(format!(
                "table '{table}' is not in the public schema of this database"
            )));
        }
        crate::commands::database_pg::rows(
            &mut client,
            &table,
            limit.unwrap_or(100),
            u64::from(offset.unwrap_or(0)),
        )
    })
    .await
}

// --- commands ---------------------------------------------------------------

#[tauri::command]
pub async fn database_connections(app: AppHandle) -> AppResult<Vec<DatabaseConnectionDto>> {
    blocking(move || {
        let path = store_path(&app)?;
        Ok(load(&path)?.iter().map(dto).collect())
    })
    .await
}

#[tauri::command]
pub async fn database_connection_save(
    app: AppHandle,
    input: DatabaseConnectionInput,
) -> AppResult<DatabaseConnectionDto> {
    blocking(move || {
        let path = store_path(&app)?;
        let mut connections = load(&path)?;
        let name = validated_name(&input.name)?;
        let engine = validated_engine(&input.engine)?;
        let host = validated_host(&input.host)?;
        let user = validated_user(&input.user)?;
        let database = validated_database(input.database.as_deref())?;
        if input.port == 0 {
            return Err(AppError::InvalidName("port must be 1–65535".into()));
        }
        if let Some(password) = input.password.as_deref() {
            if password.len() > 512 || password.chars().any(char::is_control) {
                return Err(AppError::InvalidName(
                    "that password cannot be stored".into(),
                ));
            }
        }

        let index = match input.id.as_deref() {
            Some(id) => {
                let index = connections
                    .iter()
                    .position(|connection| connection.id == id)
                    .ok_or_else(|| AppError::NotFound(format!("connection '{id}' not found")))?;
                connections[index].name = name.clone();
                connections[index].engine = engine.clone();
                connections[index].host = host.clone();
                connections[index].port = input.port;
                connections[index].user = user.clone();
                connections[index].database = database.clone();
                Some(index)
            }
            None => None,
        };

        let saved = match index {
            Some(index) => connections[index].clone(),
            None => {
                let connection = SavedConnection {
                    id: uuid::Uuid::new_v4().to_string(),
                    name,
                    engine,
                    host,
                    port: input.port,
                    user,
                    database,
                };
                connections.push(connection.clone());
                connection
            }
        };

        // Store the secret before the metadata: a connection that claims a
        // password must not be able to exist without one.
        if let Some(password) = input.password.as_deref() {
            store_password(&saved.id, password)?;
        }
        save(&path, &connections)?;
        Ok(dto(&saved))
    })
    .await
}

#[tauri::command]
pub async fn database_connection_delete(app: AppHandle, id: String) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::DELETE_DB_CONNECTION)?;
    blocking(move || {
        let path = store_path(&app)?;
        let mut connections = load(&path)?;
        let index = connections
            .iter()
            .position(|connection| connection.id == id)
            .ok_or_else(|| AppError::NotFound(format!("connection '{id}' not found")))?;
        let connection = connections[index].clone();
        confirm_action(
            &app,
            &format!("Delete “{}”?", connection.name),
            "The saved host, user and stored password are removed. The database itself and its data are not touched.",
            "Delete",
            true,
        )?;
        connections.remove(index);
        save(&path, &connections)?;
        delete_password(&connection.id)?;
        Ok(())
    })
    .await
}

/// Connect once with the stored credentials and report the server's own version
/// string. The password never appears in argv or in the response.
#[tauri::command]
pub async fn database_connection_test(app: AppHandle, id: String) -> AppResult<String> {
    blocking(move || {
        let path = store_path(&app)?;
        let connections = load(&path)?;
        let connection = connections
            .iter()
            .find(|connection| connection.id == id)
            .ok_or_else(|| AppError::NotFound(format!("connection '{id}' not found")))?
            .clone();
        let password = read_password(&connection.id)?;
        test_connection(&connection, password.as_deref())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection() -> SavedConnection {
        SavedConnection {
            id: "id".into(),
            name: "Local".into(),
            engine: "mysql".into(),
            host: "127.0.0.1".into(),
            port: 3306,
            user: "root".into(),
            database: None,
        }
    }

    #[test]
    fn hosts_and_names_are_validated() {
        assert_eq!(
            validated_host(" db.example.com ").unwrap(),
            "db.example.com"
        );
        assert!(validated_host("db host").is_err());
        assert!(validated_host("db&calc").is_err());
        assert!(validated_host("").is_err());
        assert_eq!(validated_name(" Local ").unwrap(), "Local");
        assert!(validated_name("").is_err());
        assert!(validated_name("bad\nname").is_err());
    }

    #[test]
    fn a_leading_dash_user_can_never_become_a_client_option() {
        assert!(validated_user("-u").is_err());
        assert!(validated_user("root").is_ok());
        assert!(validated_user("ro ot").is_err());
    }

    #[test]
    fn database_names_are_optional_and_narrow() {
        assert_eq!(validated_database(None).unwrap(), None);
        assert_eq!(validated_database(Some("  ")).unwrap(), None);
        assert_eq!(
            validated_database(Some("app_db")).unwrap(),
            Some("app_db".into())
        );
        assert!(validated_database(Some("app; DROP")).is_err());
    }

    #[test]
    fn engines_are_a_fixed_set() {
        assert_eq!(validated_engine(" MySQL ").unwrap(), "mysql");
        assert!(validated_engine("sqlite").is_err());
    }

    #[test]
    fn mongodb_uris_escape_credentials() {
        assert_eq!(uri_escape("p@ss:w/rd"), "p%40ss%3Aw%2Frd");
        assert_eq!(uri_escape("plain-1_2.3~"), "plain-1_2.3~");
    }

    /// Real-machine proof for the vault wiring: write, read and delete one
    /// throwaway credential. Never touches a real connection.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    #[ignore]
    fn the_credential_vault_round_trips() {
        let id = format!("nexus-test-{}", uuid::Uuid::new_v4());
        store_password(&id, "not-a-real-password").expect("vault must accept a write");
        assert_eq!(
            read_password(&id).unwrap().as_deref(),
            Some("not-a-real-password")
        );
        delete_password(&id).expect("vault must accept a delete");
        assert_eq!(read_password(&id).unwrap(), None);
    }

    #[test]
    fn store_round_trips_and_reports_corruption() {
        let dir = std::env::temp_dir().join(format!("nexus-db-conn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        assert!(load(&path).unwrap().is_empty());
        save(&path, &[connection()]).unwrap();
        assert_eq!(load(&path).unwrap()[0].name, "Local");
        std::fs::write(&path, "{not json").unwrap();
        assert!(load(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
