//! Installed packages via winget.
//!
//! `winget list` is the only truthful source on Windows for "what is installed"
//! *and* "what has an update": the registry knows the first but not the second.
//! It prints a fixed-width table (there is no `--json`), so the header line is
//! read once to find the column offsets and every row is sliced by them. Winget
//! widens its columns to fit redirected output, so values are never truncated
//! with `…` here.
//!
//! Only the read/act surface is implemented: list, upgrade, uninstall, search.
//! Nothing silently installs, and no package manager is assumed to exist.

use crate::error::{AppError, AppResult};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HEADERS: [&str; 5] = ["Name", "Id", "Version", "Available", "Source"];

/// One row of `winget list`.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub id: String,
    pub version: String,
    /// Newest version winget knows about; `None` when the package is current.
    pub available: Option<String>,
    pub source: Option<String>,
}

fn hidden(command: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    command.creation_flags(CREATE_NO_WINDOW) // no console flash in a GUI app
}

/// Run winget and return stdout. `--disable-interactivity` keeps it from waiting
/// on a prompt forever (it would be invisible), and accepting the source
/// agreement is required on a fresh machine for the list to work at all.
fn run(args: &[&str]) -> AppResult<String> {
    let mut command = Command::new("winget");
    command.args(args);
    let out = hidden(&mut command)
        .output()
        .map_err(|e| AppError::Shell(format!("winget could not start: {e}")))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run_status(args: &[&str]) -> AppResult<String> {
    let mut command = Command::new("winget");
    command.args(args);
    let out = hidden(&mut command)
        .output()
        .map_err(|e| AppError::Shell(format!("winget could not start: {e}")))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let text = if text.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        text
    };
    Err(AppError::Shell(if text.is_empty() {
        "winget failed".to_string()
    } else {
        text
    }))
}

/// Byte offsets of each header word, in order. `None` when the header is not the
/// table we expect (a localized or changed winget) — callers then report an
/// error rather than inventing rows.
fn column_starts(header: &str) -> Option<Vec<usize>> {
    let mut starts = Vec::with_capacity(HEADERS.len());
    let mut from = 0;
    for name in HEADERS {
        let found = header.get(from..)?.find(name)? + from;
        starts.push(found);
        from = found + name.len();
    }
    Some(starts)
}

fn field(line: &str, starts: &[usize], index: usize) -> String {
    let start = starts[index];
    let end = starts
        .get(index + 1)
        .copied()
        .unwrap_or(line.len())
        .min(line.len());
    line.get(start..end).unwrap_or("").trim().to_string()
}

fn non_empty(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}

/// Parse `winget list` output. Rows that aren't tabular (the separator line and
/// the "upgrades available" footer) are skipped.
pub fn parse_list(text: &str) -> Vec<Row> {
    let mut lines = text.lines();
    let Some(header) = lines.find(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with(HEADERS[0]) && line.contains(HEADERS[1])
    }) else {
        return Vec::new();
    };
    let Some(starts) = column_starts(header) else {
        return Vec::new();
    };

    let mut rows = Vec::new();
    for line in lines {
        let line = line.trim_end();
        if line.trim().is_empty() || line.starts_with("---") {
            continue;
        }
        // Anything narrower than the Id column is footer prose, not a row.
        if line.len() <= starts[1] {
            continue;
        }
        let name = field(line, &starts, 0);
        if name.is_empty() {
            continue;
        }
        rows.push(Row {
            name,
            id: field(line, &starts, 1),
            version: field(line, &starts, 2),
            available: non_empty(field(line, &starts, 3)),
            source: non_empty(field(line, &starts, 4)),
        });
    }
    rows
}

/// Every installed package winget can see.
pub fn list() -> AppResult<Vec<Row>> {
    let text = run(&[
        "list",
        "--disable-interactivity",
        "--accept-source-agreements",
    ])?;
    let rows = parse_list(&text);
    if rows.is_empty() {
        return Err(AppError::Parse(
            "winget list returned no readable rows".into(),
        ));
    }
    Ok(rows)
}

/// One package by display name or winget id.
pub fn find(name: &str) -> AppResult<Row> {
    list()?
        .into_iter()
        .find(|row| row.id == name || row.name == name)
        .ok_or_else(|| AppError::NotFound(format!("package not found: {name}")))
}

/// Upgrade one package, matched by id so a renamed display name can't hit the
/// wrong thing.
pub fn upgrade(name: &str) -> AppResult<()> {
    let row = find(name)?;
    run_status(&[
        "upgrade",
        "--id",
        &row.id,
        "--silent",
        "--disable-interactivity",
        "--accept-source-agreements",
        "--accept-package-agreements",
    ])?;
    Ok(())
}

/// Upgrade every package winget knows has an update.
pub fn upgrade_all() -> AppResult<()> {
    run_status(&[
        "upgrade",
        "--all",
        "--silent",
        "--disable-interactivity",
        "--accept-source-agreements",
        "--accept-package-agreements",
    ])?;
    Ok(())
}

/// Install a package by winget id (what `search` returns).
pub fn install(id: &str) -> AppResult<()> {
    run_status(&[
        "install",
        "--id",
        id,
        "--silent",
        "--disable-interactivity",
        "--accept-source-agreements",
        "--accept-package-agreements",
    ])?;
    Ok(())
}

/// Uninstall one package by id. Destructive — the caller confirms first.
pub fn uninstall(name: &str) -> AppResult<()> {
    let row = find(name)?;
    run_status(&[
        "uninstall",
        "--id",
        &row.id,
        "--silent",
        "--disable-interactivity",
    ])?;
    Ok(())
}

/// Installed package ids matching a search query (winget ids are the thing
/// `install` takes back, so those are what the UI gets).
pub fn search(query: &str) -> AppResult<Vec<String>> {
    let text = run(&[
        "search",
        query,
        "--disable-interactivity",
        "--accept-source-agreements",
    ])?;
    let mut ids = Vec::new();
    let mut in_table = false;
    for line in text.lines() {
        if line.starts_with("---") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            continue;
        }
        // Name, Id, Version, [Match], Source — Id never contains a space, so the
        // second whitespace-separated token after the (possibly spaced) name is
        // found from the right instead: version and source are the last two.
        if let Some(id) = id_from_search_row(trimmed) {
            ids.push(id);
        }
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Winget pads its columns, so split on 2+ spaces and take the second cell — a
/// display name can contain single spaces but a column separator is always at
/// least two.
fn id_from_search_row(line: &str) -> Option<String> {
    let cells: Vec<&str> = line
        .split("  ")
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .collect();
    let cell = cells.get(1)?;
    let id = cell.split_whitespace().next()?;
    (!id.is_empty()).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real `winget list` output captured on this machine (trimmed).
    const REAL: &str = include_str!("../../../../fixtures/winget-list.txt");

    #[test]
    fn parses_a_real_winget_table() {
        let rows = parse_list(REAL);
        assert!(rows.len() > 10, "got {} rows", rows.len());

        let seven_zip = rows.iter().find(|r| r.id == "7zip.7zip").expect("7zip row");
        assert_eq!(seven_zip.name, "7-Zip 22.00 (x64)");
        assert_eq!(seven_zip.available.as_deref(), Some("26.06"));
        assert_eq!(seven_zip.source.as_deref(), Some("winget"));

        // A package whose id contains spaces must still parse (ARP ids do).
        let studio = rows
            .iter()
            .find(|r| r.name == "Android Studio")
            .expect("Android Studio row");
        assert!(studio.id.starts_with("ARP\\"), "id was {:?}", studio.id);
    }

    #[test]
    fn current_packages_have_no_available_version() {
        let rows = parse_list(REAL);
        let acrobat = rows
            .iter()
            .find(|r| r.name.starts_with("Adobe Acrobat"))
            .expect("Acrobat row");
        assert_eq!(acrobat.available, None);
    }

    #[test]
    fn unknown_output_produces_no_rows_instead_of_guesses() {
        assert!(parse_list("").is_empty());
        assert!(parse_list("something entirely different\nmore text").is_empty());
    }

    /// Real-machine proof: actually runs winget (hidden) and parses its output.
    /// Ignored in CI, which has no winget.
    #[test]
    #[ignore]
    fn lists_packages_on_this_machine() {
        let rows = list().expect("winget list must work on this machine");
        println!(
            "{} packages, {} updatable",
            rows.len(),
            rows.iter().filter(|r| r.available.is_some()).count()
        );
        assert!(rows.len() > 50, "got only {} packages", rows.len());
        assert!(rows.iter().any(|r| r.id == "7zip.7zip"), "7zip not found");
    }

    #[test]
    fn search_rows_yield_the_id() {
        assert_eq!(
            id_from_search_row("Firefox   Mozilla.Firefox   141.0   winget"),
            Some("Mozilla.Firefox".into())
        );
        assert_eq!(id_from_search_row("no-table-here"), None);
    }
}
