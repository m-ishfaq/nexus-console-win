//! One-shot system snapshot for the Dashboard.

use super::ps;
use crate::error::AppResult;
use crate::platform::SystemMetrics;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    #[serde(default)]
    cpu: Option<f64>,
    #[serde(default)]
    mem_total: Option<i64>,
    #[serde(default)]
    mem_free: Option<i64>,
    #[serde(default)]
    disk_free: Option<i64>,
    #[serde(default)]
    disk_total: Option<i64>,
    #[serde(default)]
    processes: Option<i64>,
    #[serde(default)]
    listeners: Option<i64>,
}

const SCRIPT: &str = r#"$cpu = $null
try { $cpu = (Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Measure-Object -Property LoadPercentage -Average).Average } catch {}
$os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
$disk = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='C:'" -ErrorAction SilentlyContinue
$procs = @(Get-Process -ErrorAction SilentlyContinue).Count
$listeners = $null
try { $listeners = @(Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue).Count } catch {}
[pscustomobject]@{
  cpu = $cpu
  memTotal = if ($os) { [int64]$os.TotalVisibleMemorySize * 1024 } else { $null }
  memFree = if ($os) { [int64]$os.FreePhysicalMemory * 1024 } else { $null }
  diskFree = if ($disk) { [int64]$disk.FreeSpace } else { $null }
  diskTotal = if ($disk) { [int64]$disk.Size } else { $null }
  processes = $procs
  listeners = $listeners
} | ConvertTo-Json -Compress"#;

fn non_negative(value: Option<i64>) -> Option<u64> {
    value.filter(|v| *v >= 0).map(|v| v as u64)
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn collect() -> AppResult<SystemMetrics> {
    let raw: Raw = serde_json::from_value(ps::run_json(SCRIPT)?)
        .map_err(|e| crate::error::AppError::Parse(format!("system metrics json: {e}")))?;

    let memory_used = match (non_negative(raw.mem_total), non_negative(raw.mem_free)) {
        (Some(total), Some(free)) => Some(total.saturating_sub(free)),
        _ => None,
    };

    Ok(SystemMetrics {
        platform: std::env::consts::OS.to_string(),
        cpu_percent: raw.cpu.map(|v| v.clamp(0.0, 100.0)),
        memory_total_bytes: non_negative(raw.mem_total),
        memory_used_bytes: memory_used,
        disk_free_bytes: non_negative(raw.disk_free),
        disk_total_bytes: non_negative(raw.disk_total),
        process_count: non_negative(raw.processes).map(|v| v as u32),
        listener_count: non_negative(raw.listeners).map(|v| v as u32),
        last_updated: now_millis(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_memory_is_derived_not_invented() {
        let raw: Raw = serde_json::from_str(
            r#"{"cpu":12.5,"memTotal":16000000000,"memFree":6000000000,"diskFree":100,"diskTotal":400,"processes":210,"listeners":14}"#,
        )
        .unwrap();
        assert_eq!(non_negative(raw.mem_total), Some(16_000_000_000));
        let used = non_negative(raw.mem_total).unwrap() - non_negative(raw.mem_free).unwrap();
        assert_eq!(used, 10_000_000_000);
    }

    #[test]
    fn negative_values_are_dropped() {
        assert_eq!(non_negative(Some(-1)), None);
        assert_eq!(non_negative(None), None);
        assert_eq!(non_negative(Some(0)), Some(0));
    }
}
