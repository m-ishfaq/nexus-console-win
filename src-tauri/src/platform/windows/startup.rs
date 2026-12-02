//! Programs Windows starts at sign-in: the four `Run` keys and the two Startup
//! folders.
//!
//! Only the **current user's** `Run` entries are switchable here. Disabling one
//! moves its value into a sibling key (`...\RunNexusDisabled`) instead of
//! deleting it, so the name, command and value type all survive and enabling it
//! again puts the identical value back. Machine-wide entries and folder
//! shortcuts are listed read-only: they need administrator rights or a file move,
//! and the UI says so rather than offering a button that cannot work.

use super::ps;
use crate::error::{AppError, AppResult};
use serde::Serialize;

const RUN_USER: &str = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_USER_DISABLED: &str = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\RunNexusDisabled";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItemDto {
    /// Stable identity, produced by this module — the only thing the toggle
    /// command accepts, so nothing user-supplied reaches a script.
    pub id: String,
    pub name: String,
    /// Registry value data or the shortcut's full path, as Windows stores it.
    pub command: String,
    /// `user`, `machine` or `machine32` (the 32-bit view of a 64-bit machine).
    pub scope: String,
    /// `registry` or `folder`.
    pub source: String,
    pub enabled: bool,
    /// False when this app will not change it — `reason` says why.
    pub editable: bool,
    pub reason: Option<String>,
}

fn ps_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn item_id(source: &str, scope: &str, name: &str) -> String {
    format!("{source}|{scope}|{name}")
}

const LIST_SCRIPT: &str = "\
$rows = New-Object System.Collections.ArrayList\n\
$sources = @(\n\
  @{ path = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'; scope = 'user'; enabled = $true },\n\
  @{ path = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\RunNexusDisabled'; scope = 'user'; enabled = $false },\n\
  @{ path = 'HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'; scope = 'machine'; enabled = $true },\n\
  @{ path = 'HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run'; scope = 'machine32'; enabled = $true }\n\
)\n\
foreach ($s in $sources) {\n\
  if (Test-Path -LiteralPath $s.path) {\n\
    $key = Get-Item -LiteralPath $s.path\n\
    foreach ($n in ($key.GetValueNames() | Where-Object { $_ -ne '' })) {\n\
      [void]$rows.Add([pscustomobject]@{\n\
        source = 'registry'; scope = $s.scope; name = $n\n\
        command = [string]$key.GetValue($n, '', 'DoNotExpandEnvironmentNames')\n\
        enabled = $s.enabled\n\
      })\n\
    }\n\
  }\n\
}\n\
$folders = @(\n\
  @{ folder = [Environment]::GetFolderPath('Startup'); scope = 'user' },\n\
  @{ folder = [Environment]::GetFolderPath('CommonStartup'); scope = 'machine' }\n\
)\n\
foreach ($f in $folders) {\n\
  if ($f.folder -and (Test-Path -LiteralPath $f.folder)) {\n\
    foreach ($i in (Get-ChildItem -LiteralPath $f.folder -File -ErrorAction SilentlyContinue)) {\n\
      if ($i.Name -ieq 'desktop.ini') { continue }\n\
      [void]$rows.Add([pscustomobject]@{\n\
        source = 'folder'; scope = $f.scope; name = $i.Name\n\
        command = $i.FullName; enabled = $true\n\
      })\n\
    }\n\
  }\n\
}\n\
ConvertTo-Json -InputObject @($rows) -Compress -Depth 3";

fn parse_rows(value: &serde_json::Value) -> Vec<StartupItemDto> {
    let mut items: Vec<StartupItemDto> = Vec::new();
    for row in ps::as_array(value.clone()) {
        let name = match row.get("name").and_then(|v| v.as_str()) {
            Some(name) if !name.trim().is_empty() => name.trim().to_string(),
            _ => continue,
        };
        let source = match row.get("source").and_then(|v| v.as_str()) {
            Some(source) => source.to_string(),
            None => continue,
        };
        let scope = row
            .get("scope")
            .and_then(|v| v.as_str())
            .unwrap_or("user")
            .to_string();
        let command = row
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let enabled = row.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        let id = item_id(&source, &scope, &name);

        let reason = if source == "registry" && scope == "user" {
            None
        } else if source == "folder" {
            Some(
                "Startup-folder shortcuts are enabled by the file itself — remove it from the folder to stop it starting."
                    .to_string(),
            )
        } else {
            Some(
                "Machine-wide entries need administrator rights; change this one from Task Manager → Startup."
                    .to_string(),
            )
        };
        let editable = reason.is_none();

        // An entry present in both Run and the disabled key (a leftover) shows as
        // enabled once, not twice.
        match items.iter_mut().find(|existing| existing.id == id) {
            Some(existing) => existing.enabled |= enabled,
            None => items.push(StartupItemDto {
                id,
                name,
                command,
                scope,
                source,
                enabled,
                editable,
                reason,
            }),
        }
    }
    items.sort_by(|a, b| {
        b.enabled.cmp(&a.enabled).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
    items
}

pub fn list() -> AppResult<Vec<StartupItemDto>> {
    Ok(parse_rows(&ps::run_json(LIST_SCRIPT)?))
}

/// Flip one user `Run` value. `id` must be one this module produced.
pub fn set_enabled(id: &str, enabled: bool) -> AppResult<()> {
    let mut parts = id.splitn(3, '|');
    let (Some(source), Some(scope), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(AppError::InvalidName(format!(
            "unknown startup entry: {id}"
        )));
    };
    if source != "registry" || scope != "user" || name.trim().is_empty() {
        return Err(AppError::Unsupported(
            "Only current-user registry entries can be switched from here.".into(),
        ));
    }

    // Ask Windows for the value rather than trusting the id: a stale id (the
    // value was deleted meanwhile) must fail loudly, not create an empty entry.
    let (from, to) = if enabled {
        (RUN_USER_DISABLED, RUN_USER)
    } else {
        (RUN_USER, RUN_USER_DISABLED)
    };
    let script = format!(
        "\
$from = {from}\n\
$to = {to}\n\
$name = {name}\n\
if (-not (Test-Path -LiteralPath $from)) {{ exit 3 }}\n\
$src = Get-Item -LiteralPath $from\n\
if ($src.GetValueNames() -notcontains $name) {{ exit 4 }}\n\
$raw = $src.GetValue($name, '', 'DoNotExpandEnvironmentNames')\n\
$kind = $src.GetValueKind($name).ToString()\n\
if (-not (Test-Path -LiteralPath $to)) {{ New-Item -Path $to -Force | Out-Null }}\n\
New-ItemProperty -Path $to -Name $name -Value ([string]$raw) -PropertyType $kind -Force | Out-Null\n\
Remove-ItemProperty -Path $from -Name $name\n\
exit 0",
        from = ps_quote(from),
        to = ps_quote(to),
        name = ps_quote(name),
    );
    let (code, _stdout, stderr) = ps::run_status(&script)?;
    match code {
        0 => Ok(()),
        3 | 4 => Err(AppError::NotFound(format!(
            "{name} is no longer in the {} Run key — refresh the list",
            if enabled { "disabled" } else { "startup" }
        ))),
        other => Err(AppError::Shell(if stderr.trim().is_empty() {
            format!("Windows refused the change (exit {other})")
        } else {
            stderr.trim().to_string()
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(source: &str, scope: &str, name: &str, enabled: bool) -> serde_json::Value {
        serde_json::json!({
            "source": source, "scope": scope, "name": name,
            "command": r"C:\Tools\app.exe", "enabled": enabled
        })
    }

    #[test]
    fn only_user_registry_entries_are_editable() {
        let items = parse_rows(&serde_json::json!([
            row("registry", "user", "Spotify", true),
            row("registry", "machine", "OneDrive", true),
            row("folder", "user", "shortcut.lnk", true),
        ]));
        assert_eq!(items.len(), 3);
        let user = items.iter().find(|i| i.name == "Spotify").unwrap();
        assert!(user.editable);
        assert!(user.reason.is_none());
        assert_eq!(user.id, "registry|user|Spotify");

        let machine = items.iter().find(|i| i.name == "OneDrive").unwrap();
        assert!(!machine.editable);
        assert!(machine.reason.as_deref().unwrap().contains("administrator"));
    }

    #[test]
    fn disabled_entries_sort_after_enabled_ones() {
        let items = parse_rows(&serde_json::json!([
            row("registry", "user", "aaa-disabled", false),
            row("registry", "user", "zzz-enabled", true),
        ]));
        assert_eq!(items[0].name, "zzz-enabled");
        assert!(!items[1].enabled);
    }

    #[test]
    fn an_entry_in_both_keys_appears_once_and_enabled() {
        let items = parse_rows(&serde_json::json!([
            row("registry", "user", "Dupe", true),
            row("registry", "user", "Dupe", false),
        ]));
        assert_eq!(items.len(), 1);
        assert!(items[0].enabled);
    }

    #[test]
    fn rows_without_a_usable_name_are_skipped() {
        let items = parse_rows(&serde_json::json!([
            serde_json::json!({ "source": "registry", "scope": "user", "name": "  " }),
            serde_json::json!({ "scope": "user", "name": "NoSource" }),
        ]));
        assert!(items.is_empty());
    }

    /// Real-machine proof: the actual Run keys and Startup folders. Read-only.
    /// Ignored in CI.
    #[test]
    #[ignore]
    fn lists_this_machines_startup_entries() {
        let items = list().unwrap();
        println!("{} startup entries", items.len());
        for item in items.iter().take(15) {
            println!(
                "  [{}] {} {} -> {} (editable: {})",
                if item.enabled { "on" } else { "off" },
                item.scope,
                item.name,
                item.command,
                item.editable
            );
        }
        for item in items.iter() {
            assert_eq!(item.id, item_id(&item.source, &item.scope, &item.name));
        }
    }

    #[test]
    fn toggling_rejects_ids_this_module_did_not_produce() {
        for id in [
            "registry|machine|OneDrive",
            "folder|user|x.lnk",
            "nonsense",
            "registry|user|",
        ] {
            let err = set_enabled(id, false).unwrap_err();
            assert!(
                matches!(err, AppError::Unsupported(_) | AppError::InvalidName(_)),
                "{id} produced {err:?}"
            );
        }
    }
}
