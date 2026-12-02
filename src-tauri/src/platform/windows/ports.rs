//! Listening endpoints and their owning processes.
//!
//! `Get-NetTCPConnection` / `Get-NetUDPEndpoint` give the socket table with
//! owning PIDs; `Get-Process` enriches them with a friendly name and working set.

use super::ps;
use crate::error::AppResult;
use crate::platform::PortInfo;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Row {
    pid: i64,
    port: i64,
    proto: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mem: Option<i64>,
    #[serde(default)]
    addr: Option<String>,
}

fn script(listening_only: bool) -> String {
    let listen = if listening_only { "$true" } else { "$false" };
    format!(
        r#"$listen = {listen}
$procs = @{{}}
Get-Process -ErrorAction SilentlyContinue | ForEach-Object {{ $procs[[int]$_.Id] = [pscustomobject]@{{ n = $_.ProcessName; m = [int64]$_.WorkingSet64 }} }}
$rows = New-Object System.Collections.ArrayList
if ($listen) {{ $conns = Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue }} else {{ $conns = Get-NetTCPConnection -ErrorAction SilentlyContinue }}
foreach ($c in $conns) {{
  $p = $procs[[int]$c.OwningProcess]
  $name = ''; $mem = $null
  if ($p) {{ $name = $p.n; $mem = $p.m }}
  [void]$rows.Add([pscustomobject]@{{ pid = [int]$c.OwningProcess; port = [int]$c.LocalPort; proto = 'TCP'; name = $name; mem = $mem; addr = $c.LocalAddress }})
}}
if (-not $listen) {{
  foreach ($u in (Get-NetUDPEndpoint -ErrorAction SilentlyContinue)) {{
    $p = $procs[[int]$u.OwningProcess]
    $name = ''; $mem = $null
    if ($p) {{ $name = $p.n; $mem = $p.m }}
    [void]$rows.Add([pscustomobject]@{{ pid = [int]$u.OwningProcess; port = [int]$u.LocalPort; proto = 'UDP'; name = $name; mem = $mem; addr = $u.LocalAddress }})
  }}
}}
ConvertTo-Json -InputObject @($rows) -Compress"#
    )
}

/// All sockets (or only TCP listeners) enriched with process info.
pub fn list(listening_only: bool) -> AppResult<Vec<PortInfo>> {
    let value = ps::run_json(&script(listening_only))?;
    let rows: Vec<Row> = ps::as_array(value)
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Row>(v).ok())
        .collect();

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if row.pid <= 0 || row.port <= 0 || row.port > u16::MAX as i64 {
            continue;
        }
        out.push(PortInfo {
            pid: row.pid as u32,
            command: row.name.unwrap_or_default(),
            // Windows doesn't expose the socket owner without elevation.
            user: String::new(),
            port: row.port as u16,
            proto: row.proto,
            address: row.addr.filter(|a| !a.trim().is_empty()),
            cpu: None,
            memory_bytes: row.mem.filter(|m| *m >= 0).map(|m| m as u64),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_switches_udp_on_when_not_listening_only() {
        assert!(script(true).contains("Get-NetTCPConnection -State Listen"));
        assert!(script(true).contains("if (-not $listen)"));
        assert!(script(false).contains("Get-NetTCPConnection -ErrorAction"));
    }

    #[test]
    fn parses_rows() {
        let rows: Vec<Row> = serde_json::from_str::<Vec<Row>>(
            r#"[{"pid":1234,"port":3306,"proto":"TCP","name":"mysqld","mem":1048576,"addr":"127.0.0.1"}]"#,
        )
        .unwrap();
        assert_eq!(rows[0].pid, 1234);
        assert_eq!(rows[0].port, 3306);
        assert_eq!(rows[0].mem, Some(1048576));
        assert_eq!(rows[0].addr.as_deref(), Some("127.0.0.1"));
    }
}
