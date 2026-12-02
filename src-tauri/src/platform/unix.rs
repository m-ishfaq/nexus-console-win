//! macOS/Unix system snapshot for the Dashboard.
//!
//! Read-only shell-outs to tools every supported macOS ships (`ps`, `sysctl`,
//! `vm_stat`, `lsof`) plus one `statvfs` call. Nothing here starts a daemon.

use crate::platform::SystemMetrics;
use std::process::Command;

fn sh(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Sum of per-process %CPU (each relative to one core) ÷ core count → overall %.
fn cpu_percent() -> Option<f64> {
    let out = sh("ps", &["-A", "-o", "%cpu="])?;
    let sum: f64 = out
        .lines()
        .filter_map(|l| l.trim().parse::<f64>().ok())
        .sum();
    let cores = std::thread::available_parallelism().ok()?.get() as f64;
    (cores > 0.0).then(|| (sum / cores).clamp(0.0, 100.0))
}

fn memory_total() -> Option<u64> {
    sh("sysctl", &["-n", "hw.memsize"])?.trim().parse().ok()
}

/// Active + wired + compressed pages × page size. "Free" RAM being near zero is
/// normal on macOS; this is the honest "in use" number.
fn parse_vm_stat(out: &str) -> Option<u64> {
    let page_size = out
        .lines()
        .next()?
        .split("page size of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;

    let mut pages = 0u64;
    for key in [
        "Pages active",
        "Pages wired down",
        "Pages occupied by compressor",
    ] {
        if let Some(line) = out.lines().find(|l| l.trim_start().starts_with(key)) {
            if let Some(value) = line
                .split(':')
                .nth(1)
                .and_then(|v| v.trim().trim_end_matches('.').parse::<u64>().ok())
            {
                pages += value;
            }
        }
    }
    (pages > 0).then(|| pages * page_size)
}

fn memory_used() -> Option<u64> {
    parse_vm_stat(&sh("vm_stat", &[])?)
}

fn disk() -> Option<(u64, u64)> {
    let path = std::ffi::CString::new("/").ok()?;
    let mut vfs: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: valid NUL-terminated path + zeroed out-param, per statvfs(3).
    if unsafe { libc::statvfs(path.as_ptr(), &mut vfs) } != 0 {
        return None;
    }
    let total = vfs.f_blocks as u64 * vfs.f_frsize as u64;
    let free = vfs.f_bavail as u64 * vfs.f_frsize as u64;
    Some((free, total))
}

fn process_count() -> Option<u32> {
    let out = sh("ps", &["-A"])?;
    let count = out.lines().filter(|l| !l.trim().is_empty()).count();
    count.checked_sub(1).map(|n| n as u32) // header
}

fn listener_count() -> Option<u32> {
    let out = sh("lsof", &["-nP", "-iTCP", "-sTCP:LISTEN"])?;
    let count = out.lines().filter(|l| !l.trim().is_empty()).count();
    count.checked_sub(1).map(|n| n as u32) // header
}

pub fn system_metrics() -> SystemMetrics {
    let (disk_free, disk_total) = match disk() {
        Some((free, total)) => (Some(free), Some(total)),
        None => (None, None),
    };
    SystemMetrics {
        platform: std::env::consts::OS.to_string(),
        cpu_percent: cpu_percent(),
        memory_total_bytes: memory_total(),
        memory_used_bytes: memory_used(),
        disk_free_bytes: disk_free,
        disk_total_bytes: disk_total,
        process_count: process_count(),
        listener_count: listener_count(),
        last_updated: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real `vm_stat` header + counters, trimmed.
    const VM_STAT: &str = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
Pages free:                                12345.\n\
Pages active:                            1000000.\n\
Pages inactive:                           500000.\n\
Pages wired down:                         200000.\n\
Pages occupied by compressor:              50000.\n";

    #[test]
    fn counts_active_wired_and_compressed() {
        let bytes = parse_vm_stat(VM_STAT).unwrap();
        assert_eq!(bytes, (1_000_000 + 200_000 + 50_000) * 16_384);
    }

    #[test]
    fn missing_counters_degrade_gracefully() {
        let only_active = "Mach Virtual Memory Statistics: (page size of 4096 bytes)\n\
Pages active: 10.\n";
        assert_eq!(parse_vm_stat(only_active), Some(10 * 4096));
        assert_eq!(parse_vm_stat("garbage"), None);
    }
}
