//! Small system reads used by the dashboard and Doctor probes.

use super::ps;

/// Free bytes on a drive (`"C:"`). `None` when the drive doesn't exist or the
/// query failed — callers must report "couldn't read" rather than assume zero.
pub fn disk_free_bytes(drive: &str) -> Option<u64> {
    let letter = drive
        .trim_end_matches([':', '\\', '/'])
        .to_ascii_uppercase();
    if letter.len() != 1 || !letter.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let script = format!(
        "Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='{letter}:'\" | Select-Object FreeSpace | ConvertTo-Json -Compress"
    );
    let value = ps::run_json(&script).ok()?;
    value.get("FreeSpace")?.as_u64()
}

/// Current CPU utilisation (0–100) averaged across cores.
/// Consumed by the Phase 1 dashboard / system monitor.
#[allow(dead_code)]
pub fn cpu_load_percent() -> Option<f64> {
    let script = "Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Measure-Object -Property LoadPercentage -Average | Select-Object -ExpandProperty Average";
    ps::run(script)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| (0.0..=100.0).contains(v))
}

/// Total physical memory in bytes.
/// Consumed by the Phase 1 dashboard / system monitor.
#[allow(dead_code)]
pub fn total_memory_bytes() -> Option<u64> {
    let script =
        "Get-CimInstance Win32_ComputerSystem | Select-Object TotalPhysicalMemory | ConvertTo-Json -Compress";
    let value = ps::run_json(script).ok()?;
    value.get("TotalPhysicalMemory")?.as_u64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_drive_names() {
        assert_eq!(disk_free_bytes("C:\\Windows"), None);
        assert_eq!(disk_free_bytes(".."), None);
        assert_eq!(disk_free_bytes(""), None);
    }
}
