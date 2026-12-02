//! PostgreSQL access without `psql`.
//!
//! A saved connection carries a host, user and a password in the OS vault; this
//! module talks the protocol directly (blocking `postgres` client, run on a
//! blocking thread) so browsing tables no longer depends on a client binary
//! being installed. Plain TCP only: a server that requires TLS refuses the
//! connection with its own message rather than being silently downgraded.

use std::time::Duration;

use postgres::{Client, NoTls};

use crate::commands::database::TableRowsDto;
use crate::commands::database_servers::ServerTableDto;
use crate::error::{AppError, AppResult};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
pub const MAX_ROWS: u16 = 500;
const SCHEMA: &str = "public";

pub fn connect(
    host: &str,
    port: u16,
    user: &str,
    password: Option<&str>,
    database: &str,
) -> AppResult<Client> {
    let mut config = postgres::Config::new();
    config
        .host(host)
        .port(port)
        .user(user)
        .dbname(database)
        .application_name("Nexus Console")
        .connect_timeout(CONNECT_TIMEOUT);
    if let Some(password) = password {
        config.password(password);
    }
    config
        .connect(NoTls)
        .map_err(|e| AppError::Shell(format!("postgres: {e}")))
}

pub fn databases(client: &mut Client) -> AppResult<Vec<String>> {
    let rows = client
        .query(
            "SELECT datname FROM pg_database \
             WHERE datallowconn AND NOT datistemplate ORDER BY datname",
            &[],
        )
        .map_err(|e| AppError::Shell(format!("postgres: {e}")))?;
    Ok(rows.iter().map(|row| row.get::<_, String>(0)).collect())
}

/// Tables and views in the `public` schema. `rows` stays `None`: an exact count
/// per table is a full scan, and `reltuples` is only a stale estimate — inventing
/// one of those numbers would be worse than showing nothing.
pub fn tables(client: &mut Client) -> AppResult<Vec<ServerTableDto>> {
    let rows = client
        .query(
            "SELECT c.relname FROM pg_class c \
             JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relkind IN ('r','p','v','m','f') \
             ORDER BY c.relname",
            &[&SCHEMA],
        )
        .map_err(|e| AppError::Shell(format!("postgres: {e}")))?;
    Ok(rows
        .iter()
        .map(|row| ServerTableDto {
            name: row.get::<_, String>(0),
            rows: None,
        })
        .collect())
}

/// `"name"` with embedded quotes doubled. Identifiers are only ever built from
/// names the server itself just returned, never from raw UI input.
pub fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn column_names(client: &mut Client, table: &str) -> AppResult<Vec<String>> {
    let rows = client
        .query(
            "SELECT column_name FROM information_schema.columns \
             WHERE table_schema = $1 AND table_name = $2 ORDER BY ordinal_position",
            &[&SCHEMA, &table],
        )
        .map_err(|e| AppError::Shell(format!("postgres: {e}")))?;
    Ok(rows.iter().map(|row| row.get::<_, String>(0)).collect())
}

/// The select list: every column cast to text, so NULL survives as NULL and no
/// value is reformatted by us.
fn select_list(columns: &[String]) -> String {
    columns
        .iter()
        .map(|column| {
            let quoted = quote_ident(column);
            format!("{quoted}::text AS {quoted}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// One page of rows. `table` must be one the server just listed — the caller
/// verifies that before calling, and this function re-checks the columns exist.
pub fn rows(client: &mut Client, table: &str, limit: u16, offset: u64) -> AppResult<TableRowsDto> {
    let limit = limit.clamp(1, MAX_ROWS);
    let columns = column_names(client, table)?;
    if columns.is_empty() {
        return Err(AppError::NotFound(format!(
            "table '{table}' has no columns in schema '{SCHEMA}'"
        )));
    }
    let sql = format!(
        "SELECT {} FROM {}.{} LIMIT $1 OFFSET $2",
        select_list(&columns),
        quote_ident(SCHEMA),
        quote_ident(table)
    );
    // Fetch one extra row to learn whether another page exists without a count.
    let fetched = client
        .query(&sql, &[&(i64::from(limit) + 1), &(offset as i64)])
        .map_err(|e| AppError::Shell(format!("postgres: {e}")))?;

    let truncated = fetched.len() > usize::from(limit);
    let rows: Vec<Vec<Option<String>>> = fetched
        .iter()
        .take(usize::from(limit))
        .map(|row| {
            (0..columns.len())
                .map(|index| row.get::<_, Option<String>>(index))
                .collect()
        })
        .collect();
    Ok(TableRowsDto {
        columns,
        rows,
        total_rows: None,
        truncated,
        offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_quoted_and_escaped() {
        assert_eq!(quote_ident("users"), "\"users\"");
        assert_eq!(quote_ident("weird\"name"), "\"weird\"\"name\"");
    }

    #[test]
    fn every_column_is_cast_to_text() {
        let list = select_list(&["id".into(), "total price".into()]);
        assert_eq!(
            list,
            "\"id\"::text AS \"id\", \"total price\"::text AS \"total price\""
        );
    }

    #[test]
    fn row_limits_are_bounded() {
        assert_eq!(MAX_ROWS, 500);
        // The clamp is the only thing standing between a UI value and a scan.
        assert_eq!(0u16.clamp(1, MAX_ROWS), 1);
        assert_eq!(u16::MAX.clamp(1, MAX_ROWS), MAX_ROWS);
    }
}
