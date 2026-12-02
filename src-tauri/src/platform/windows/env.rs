//! User environment variables (HKCU\Environment) and the user PATH.
//!
//! Everything here writes to the **current user's** hive, so no elevation is
//! needed and no other account is touched. Values are written through
//! `New-ItemProperty -PropertyType`, which preserves `REG_EXPAND_SZ` — using
//! `[Environment]::SetEnvironmentVariable` would silently flatten PATH (and any
//! other `%VAR%` value) to a `REG_SZ` string.
//!
//! Nothing critical is deletable: a fixed deny-list rejects PATH itself and the
//! other variables Windows or the shell expect to exist.

use super::ps;
use crate::error::{AppError, AppResult};
use serde::Serialize;

const ENV_KEY: &str = r"HKCU:\Environment";

/// Variables that must exist for a usable login session. Deletion is refused.
const PROTECTED: &[&str] = &[
    "PATH",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERNAME",
    "USERDOMAIN",
    "APPDATA",
    "LOCALAPPDATA",
    "COMSPEC",
    "SYSTEMROOT",
    "WINDIR",
    "SYSTEMDRIVE",
    "PROGRAMDATA",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
    "COMMONPROGRAMFILES(X86)",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_IDENTIFIER",
    "OS",
    "COMPUTERNAME",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvVarDto {
    pub name: String,
    /// Raw value, with `%VAR%` references left unexpanded.
    pub value: String,
    /// Registry type: `string` or `expandString`.
    pub kind: String,
    /// Deleting this one would break the user's shell — the UI disables it.
    pub protected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathEntryDto {
    pub entry: String,
    /// The entry itself contains `%VAR%`, so PATH must stay `REG_EXPAND_SZ`.
    pub expandable: bool,
    pub exists: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvDto {
    pub variables: Vec<EnvVarDto>,
    pub path_raw: String,
    pub path_expandable: bool,
    pub path_entries: Vec<PathEntryDto>,
}

/// Registry name check. Quotes are escaped anyway (see `ps_quote`), so this is
/// the second layer: no equals sign, no path separators, no control characters.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '(' | ')' | '.' | '-' | ' '))
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
}

pub fn is_protected(name: &str) -> bool {
    PROTECTED
        .iter()
        .any(|p| p.eq_ignore_ascii_case(name.trim()))
}

/// PowerShell single-quoted literal: only `'` is special, and it is doubled.
fn ps_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// `a;b;;c` → `a`, `b`, `c`. Empty segments are dropped, order is preserved.
pub fn split_path(raw: &str) -> Vec<&str> {
    raw.split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn join_path(entries: &[String]) -> String {
    let parts: Vec<&str> = entries
        .iter()
        .map(|e| e.trim())
        .filter(|e| !e.is_empty())
        .collect();
    parts.join(";")
}

fn kind_label(raw: &str) -> String {
    if raw.eq_ignore_ascii_case("ExpandString") {
        "expandString".into()
    } else {
        "string".into()
    }
}

/// `%LOCALAPPDATA%\bin` → true. A literal `%` that is not a variable still
/// counts, because writing it as `REG_SZ` would freeze the whole PATH.
fn expands(text: &str) -> bool {
    text.contains('%')
}

fn path_exists(entry: &str) -> bool {
    // A variable reference can only be resolved by expanding it; guessing would
    // claim a folder exists when it doesn't.
    if expands(entry) {
        return true;
    }
    std::path::Path::new(entry).exists()
}

fn to_dto(mut variables: Vec<EnvVarDto>) -> EnvDto {
    variables.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    let path_var = variables
        .iter()
        .find(|v| v.name.eq_ignore_ascii_case("Path"))
        .cloned();
    let path_raw = path_var
        .as_ref()
        .map(|v| v.value.clone())
        .unwrap_or_default();
    let path_expandable = path_var.as_ref().is_some_and(|v| v.kind == "expandString");
    let path_entries = split_path(&path_raw)
        .into_iter()
        .map(|entry| PathEntryDto {
            entry: entry.to_string(),
            expandable: expands(entry),
            exists: path_exists(entry),
        })
        .collect();
    EnvDto {
        variables,
        path_raw,
        path_expandable,
        path_entries,
    }
}

fn parse_vars(value: &serde_json::Value) -> Vec<EnvVarDto> {
    ps::as_array(value.clone())
        .into_iter()
        .filter_map(|row| {
            let name = row.get("name")?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let value = row
                .get("value")
                .and_then(|v| v.as_str().or_else(|| v.as_null().map(|_| "")))
                .unwrap_or("")
                .to_string();
            let kind = kind_label(row.get("kind").and_then(|k| k.as_str()).unwrap_or("String"));
            Some(EnvVarDto {
                protected: is_protected(&name),
                name,
                value,
                kind,
            })
        })
        .collect()
}

const LIST_SCRIPT: &str = "\
$key = Get-Item 'HKCU:\\Environment'\n\
$rows = foreach ($n in ($key.GetValueNames() | Where-Object { $_ -ne '' })) {\n\
  [pscustomobject]@{\n\
    name = $n\n\
    value = [string]$key.GetValue($n, '', 'DoNotExpandEnvironmentNames')\n\
    kind = $key.GetValueKind($n).ToString()\n\
  }\n\
}\n\
ConvertTo-Json -InputObject @($rows) -Compress -Depth 3";

pub fn list() -> AppResult<EnvDto> {
    let value = ps::run_json(LIST_SCRIPT)?;
    Ok(to_dto(parse_vars(&value)))
}

/// Write `name` = `value` for the current user. `expand` keeps `REG_EXPAND_SZ`.
pub fn set(name: &str, value: &str, expand: bool) -> AppResult<()> {
    if !valid_name(name) {
        return Err(AppError::InvalidName(format!(
            "'{name}' is not a valid variable name"
        )));
    }
    if value.contains('\0') || value.len() > 32_768 {
        return Err(AppError::InvalidName(format!(
            "the value for {name} contains a NUL character or is longer than 32 KB"
        )));
    }
    let kind = if expand { "ExpandString" } else { "String" };
    let script = format!(
        "New-ItemProperty -Path {key} -Name {name} -Value {value} -PropertyType {kind} -Force | Out-Null",
        key = ps_quote(ENV_KEY),
        name = ps_quote(name),
        value = ps_quote(value),
    );
    ps::run(&script)?;
    Ok(())
}

pub fn remove(name: &str) -> AppResult<()> {
    if !valid_name(name) {
        return Err(AppError::InvalidName(format!(
            "'{name}' is not a valid variable name"
        )));
    }
    if is_protected(name) {
        return Err(AppError::Forbidden(format!(
            "{name} is required by Windows and the shell — it cannot be removed here"
        )));
    }
    let script = format!(
        "Remove-ItemProperty -Path {} -Name {}",
        ps_quote(ENV_KEY),
        ps_quote(name)
    );
    ps::run(&script)?;
    Ok(())
}

/// Replace the user PATH with `entries`, joined with `;`.
pub fn set_path(entries: &[String], expand: bool) -> AppResult<()> {
    let joined = join_path(entries);
    // Adding the same folder twice is almost always a mistake; keep the first.
    let mut seen: Vec<String> = Vec::new();
    for part in split_path(&joined) {
        let key = part.trim_end_matches('\\').to_ascii_lowercase();
        if seen.contains(&key) {
            return Err(AppError::InvalidName(format!(
                "“{part}” is already in PATH — remove the duplicate first"
            )));
        }
        seen.push(key);
    }
    // `expand` is forced on when any entry references a variable, otherwise the
    // value would be frozen to one machine's paths.
    let expand = expand || split_path(&joined).iter().any(|e| expands(e));
    set("Path", &joined, expand)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, value: &str, kind: &str) -> serde_json::Value {
        serde_json::json!({ "name": name, "value": value, "kind": kind })
    }

    #[test]
    fn parses_registry_rows_and_marks_protected_names() {
        let value = serde_json::json!([
            row("Path", r"C:\Tools;%USERPROFILE%\bin", "ExpandString"),
            row("CARGO_HOME", r"D:\cargo", "String"),
            row("", "ignored", "String"),
        ]);
        let dto = to_dto(parse_vars(&value));
        assert_eq!(dto.variables.len(), 2);
        // Sorted case-insensitively: CARGO_HOME before Path.
        assert_eq!(dto.variables[0].name, "CARGO_HOME");
        assert!(!dto.variables[0].protected);
        assert_eq!(dto.variables[1].kind, "expandString");
        assert!(dto.variables[1].protected);
    }

    #[test]
    fn a_single_object_is_normalised_to_one_variable() {
        let value = row("EDITOR", "code", "String");
        let vars = parse_vars(&value);
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0].value, "code");
    }

    #[test]
    fn splits_and_rejoins_path_without_empty_segments() {
        assert_eq!(split_path(r"C:\a;; D:\b ;"), vec![r"C:\a", r"D:\b"]);
        assert_eq!(
            join_path(&["C:\\a".into(), " ".into(), "D:\\b".into()]),
            r"C:\a;D:\b"
        );
    }

    #[test]
    fn path_entries_report_expansion_and_existence() {
        let dto = to_dto(vec![EnvVarDto {
            name: "Path".into(),
            value: r"C:\Windows;%LOCALAPPDATA%\bin".into(),
            kind: "expandString".into(),
            protected: true,
        }]);
        assert!(dto.path_expandable);
        assert_eq!(dto.path_entries.len(), 2);
        assert!(!dto.path_entries[0].expandable);
        assert_eq!(
            dto.path_entries[0].exists,
            std::path::Path::new(r"C:\Windows").exists()
        );
        assert!(dto.path_entries[1].expandable);
        assert!(
            dto.path_entries[1].exists,
            "a %VAR% entry is never claimed missing"
        );
    }

    #[test]
    fn rejects_names_that_could_escape_a_script() {
        assert!(valid_name("JAVA_HOME"));
        assert!(valid_name("ProgramFiles(x86)"));
        assert!(!valid_name("A;B"));
        assert!(!valid_name("A B'"));
        assert!(!valid_name(""));
        assert!(!valid_name("1ABC"));
        assert!(!valid_name("A=B"));
    }

    #[test]
    fn quoting_doubles_single_quotes() {
        assert_eq!(ps_quote("it's"), "'it''s'");
        assert_eq!(ps_quote("plain"), "'plain'");
    }

    #[test]
    fn critical_variables_are_protected_case_insensitively() {
        assert!(is_protected("path"));
        assert!(is_protected("SystemRoot"));
        assert!(is_protected(" ProgramFiles(x86) "));
        assert!(!is_protected("CARGO_HOME"));
    }

    /// Real-machine proof: the actual `HKCU\Environment` through the same script
    /// the command uses. Read-only. Ignored in CI.
    #[test]
    #[ignore]
    fn reads_this_machines_user_environment() {
        let dto = list().unwrap();
        println!(
            "{} variables, {} PATH entries (expandable: {})",
            dto.variables.len(),
            dto.path_entries.len(),
            dto.path_expandable
        );
        // Names and types only: a real environment holds API keys, and this
        // output ends up in terminals and CI logs.
        for variable in dto.variables.iter().take(8) {
            println!("  {} [{}]", variable.name, variable.kind);
        }
        for entry in dto.path_entries.iter().take(5) {
            println!("  PATH: {} (missing: {})", entry.entry, !entry.exists);
        }
        assert!(
            dto.variables
                .iter()
                .any(|v| v.name.eq_ignore_ascii_case("Path")),
            "every Windows user has a user PATH"
        );
    }

    #[test]
    fn duplicates_in_path_are_refused_before_touching_the_registry() {
        let err = set_path(&[r"C:\Tools".into(), r"c:\tools\".into()], false).unwrap_err();
        assert!(matches!(err, AppError::InvalidName(_)));
    }
}
