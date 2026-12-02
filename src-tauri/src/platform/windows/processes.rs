//! Process termination with the same safety rails as the macOS path.
//!
//! Windows has no SIGTERM. `taskkill` without `/F` asks the process to close;
//! console servers usually ignore it, so the UI's explicit "force" action maps to
//! `taskkill /T /F`. We never touch pid < 2 or Nexus itself, and never kill a
//! process tree unless the caller asked for it (always `/T` here because a dev
//! server's children are part of the same service).

use super::ps;
use crate::error::{AppError, AppResult};
use crate::platform::ProcessInfo;
use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::process::Command;

/// CREATE_NO_WINDOW — `taskkill` is a console program, so without this it flashes
/// a console window over the GUI on every stop/pause.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Deserialize)]
struct Row {
    #[serde(default)]
    pid: Option<i64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    cmd: Option<String>,
    #[serde(default)]
    parent: Option<i64>,
    #[serde(default)]
    threads: Option<i64>,
    #[serde(default)]
    handles: Option<i64>,
    #[serde(default)]
    cpu: Option<f64>,
    #[serde(default)]
    mem: Option<i64>,
    #[serde(default)]
    created: Option<i64>,
}

/// Two samples 300 ms apart over `Win32_Process`. CPU time is reported in 100 ns
/// units, so the delta divided by the elapsed time and the logical core count is
/// the same percentage Task Manager shows. Fixed script — nothing interpolated.
const LIST_SCRIPT: &str = r#"$cores = [Environment]::ProcessorCount
function Snap {
  $map = @{}
  Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | ForEach-Object {
    $created = $null
    if ($_.CreationDate) { $created = [int64]([DateTimeOffset]$_.CreationDate).ToUnixTimeMilliseconds() }
    $map[[int]$_.ProcessId] = [pscustomobject]@{
      pid = [int]$_.ProcessId; name = $_.Name; path = $_.ExecutablePath; cmd = $_.CommandLine;
      parent = [int]$_.ParentProcessId; threads = [int]$_.ThreadCount; handles = [int]$_.HandleCount;
      cpu = [double]$_.UserModeTime + [double]$_.KernelModeTime; mem = [int64]$_.WorkingSetSize;
      created = $created
    }
  }
  $map
}
$sw = [Diagnostics.Stopwatch]::StartNew()
$a = Snap
Start-Sleep -Milliseconds 300
$b = Snap
$sw.Stop()
$elapsed = [math]::Max($sw.Elapsed.TotalSeconds, 0.001)
$rows = New-Object System.Collections.ArrayList
foreach ($k in $b.Keys) {
  $x = $b[$k]
  $pct = $null
  if ($a.ContainsKey($k)) { $delta = ($x.cpu - $a[$k].cpu) / 10000000.0; $pct = [math]::Round(($delta / $elapsed / $cores) * 100, 1) }
  [void]$rows.Add([pscustomobject]@{ pid = $x.pid; name = $x.name; path = $x.path; cmd = $x.cmd; parent = $x.parent; threads = $x.threads; handles = $x.handles; cpu = $pct; mem = $x.mem; created = $x.created })
}
ConvertTo-Json -InputObject @($rows) -Compress"#;

/// All processes with a sampled CPU percentage.
pub fn list() -> AppResult<Vec<ProcessInfo>> {
    let value = ps::run_json(LIST_SCRIPT)?;
    let rows: Vec<Row> = ps::as_array(value)
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Row>(v).ok())
        .collect();
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let pid = row.pid.filter(|p| *p > 0 && *p <= u32::MAX as i64)? as u32;
            Some(ProcessInfo {
                pid,
                name: row.name.unwrap_or_default(),
                exe_path: row.path.filter(|p| !p.is_empty()),
                command_line: row.cmd.filter(|c| !c.is_empty()),
                cpu_percent: row.cpu.map(|c| c.clamp(0.0, 100.0)),
                memory_bytes: row.mem.filter(|m| *m >= 0).map(|m| m as u64),
                parent_pid: row.parent.filter(|p| *p > 0).map(|p| p as u32),
                threads: row.threads.filter(|t| *t >= 0).map(|t| t as u32),
                handles: row.handles.filter(|h| *h >= 0).map(|h| h as u32),
                started_at_ms: row.created.filter(|c| *c > 0),
            })
        })
        .collect())
}

const PARENT_SCRIPT: &str = r#"$rows = New-Object System.Collections.ArrayList
Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | ForEach-Object {
  [void]$rows.Add([pscustomobject]@{ pid = [int]$_.ProcessId; parent = [int]$_.ParentProcessId })
}
ConvertTo-Json -InputObject @($rows) -Compress"#;

#[derive(Debug, Deserialize)]
struct ParentRow {
    #[serde(default)]
    pid: Option<i64>,
    #[serde(default)]
    parent: Option<i64>,
}

/// pid → parent pid for everything currently running. Used to attribute a
/// listening port to the supervised project that owns it (the listener is often
/// a child of the shell the supervisor started, e.g. `cmd.exe /C php -S`).
pub fn parent_map() -> std::collections::HashMap<u32, u32> {
    let mut map = std::collections::HashMap::new();
    if let Ok(value) = ps::run_json(PARENT_SCRIPT) {
        for row in ps::as_array(value) {
            if let Ok(row) = serde_json::from_value::<ParentRow>(row) {
                if let (Some(pid), Some(parent)) = (row.pid, row.parent) {
                    if pid > 0 && parent > 0 {
                        map.insert(pid as u32, parent as u32);
                    }
                }
            }
        }
    }
    map
}

/// Terminate `pid`. `force` adds `/F` (unconditional kill) and is only ever set
/// by the UI after an explicit confirmation.
pub fn kill(pid: u32, force: bool) -> AppResult<()> {
    if pid < 2 {
        return Err(AppError::Forbidden("refusing to signal pid < 2".into()));
    }
    if pid == std::process::id() {
        return Err(AppError::Forbidden("refusing to kill Nexus Console".into()));
    }

    let mut cmd = Command::new("taskkill");
    cmd.creation_flags(CREATE_NO_WINDOW)
        .args(["/PID", &pid.to_string(), "/T"]);
    if force {
        cmd.arg("/F");
    }
    let out = cmd
        .output()
        .map_err(|e| AppError::Shell(format!("taskkill: {e}")))?;

    if out.status.success() {
        return Ok(());
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let text = format!("{stdout} {stderr}");
    let lower = text.to_lowercase();

    if lower.contains("access is denied") || text.contains("拒绝访问") {
        Err(AppError::Forbidden(
            "permission denied — this process needs administrator rights".into(),
        ))
    } else if lower.contains("not found") || lower.contains("no running instance") {
        Err(AppError::NotFound(format!(
            "no running process with pid {pid}"
        )))
    } else {
        Err(AppError::Shell(text.trim().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_unsafe_pids() {
        assert!(matches!(kill(0, false), Err(AppError::Forbidden(_))));
        assert!(matches!(kill(1, true), Err(AppError::Forbidden(_))));
        assert!(matches!(
            kill(std::process::id(), false),
            Err(AppError::Forbidden(_))
        ));
    }
}
