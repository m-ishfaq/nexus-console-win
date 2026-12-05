//! Windows Doctor probes — read-only, one hidden PowerShell call each.
//!
//! These replace the Phase 0 stubs. Every probe reads state Windows already
//! keeps; none of them changes a setting, starts a service or elevates. Parsers
//! are pure functions so the report logic is testable without a live machine.

// On macOS only the (empty) `#[cfg(not(windows))]` run stubs are compiled; the
// parsers and findings below still exist for the unit tests, so silence the
// non-test dead-code pass rather than deleting the Windows logic.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
use super::probe_failed;
use super::{Finding, Platform, Probe, Scope, Severity, Tag};

const WINDOWS: &[Platform] = &[Platform::Windows];

fn always() -> bool {
    true
}

pub const MEMORY_PRESSURE: Probe = Probe {
    id: "win_memory_pressure",
    scope: Scope::System,
    platforms: WINDOWS,
    available: always,
    run: run_memory_pressure,
};

pub const POWER_PLAN: Probe = Probe {
    id: "win_power_plan",
    scope: Scope::System,
    platforms: WINDOWS,
    available: always,
    run: run_power_plan,
};

pub const STARTUP_LOAD: Probe = Probe {
    id: "win_startup_load",
    scope: Scope::Startup,
    platforms: WINDOWS,
    available: always,
    run: run_startup_load,
};

pub const PENDING_REBOOT: Probe = Probe {
    id: "win_pending_reboot",
    scope: Scope::System,
    platforms: WINDOWS,
    available: always,
    run: run_pending_reboot,
};

pub const DEFENDER: Probe = Probe {
    id: "win_defender",
    scope: Scope::System,
    platforms: WINDOWS,
    available: always,
    run: run_defender,
};

pub const DEVELOPER_MODE: Probe = Probe {
    id: "win_developer_mode",
    scope: Scope::System,
    platforms: WINDOWS,
    available: always,
    run: run_developer_mode,
};

pub const LONG_PATHS: Probe = Probe {
    id: "win_long_paths",
    scope: Scope::System,
    platforms: WINDOWS,
    available: always,
    run: run_long_paths,
};

pub const FAST_STARTUP: Probe = Probe {
    id: "win_fast_startup",
    scope: Scope::System,
    platforms: WINDOWS,
    available: always,
    run: run_fast_startup,
};

pub const DISK_HEALTH: Probe = Probe {
    id: "win_disk_health",
    scope: Scope::Disk,
    platforms: WINDOWS,
    available: always,
    run: run_disk_health,
};

// --- memory_pressure ---------------------------------------------------------

const MEMORY_YELLOW: f64 = 80.0;
const MEMORY_RED: f64 = 90.0;

/// `"123456 1048576"` — free and total physical memory, in kilobytes.
fn parse_memory_pair(raw: &str) -> Option<(u64, u64)> {
    let mut parts = raw.split_whitespace();
    let free = parts.next()?.parse::<u64>().ok()?;
    let total = parts.next()?.parse::<u64>().ok()?;
    (total > 0 && free <= total).then_some((free, total))
}

fn memory_severity(used_percent: f64) -> Severity {
    if used_percent >= MEMORY_RED {
        Severity::Red
    } else if used_percent >= MEMORY_YELLOW {
        Severity::Yellow
    } else {
        Severity::Green
    }
}

fn memory_finding(free: u64, total: u64) -> Finding {
    let used_percent = ((total - free) as f64 / total as f64) * 100.0;
    let severity = memory_severity(used_percent);
    let gib = |kb: u64| format!("{:.1} GB", kb as f64 / 1_048_576.0);
    let summary = format!(
        "Memory is {:.0}% used ({})",
        used_percent,
        match severity {
            Severity::Green => "healthy",
            Severity::Yellow => "getting tight",
            Severity::Red => "under pressure",
        }
    );
    let explain = format!(
        "{} of {} physical memory is in use. Windows starts paging when this stays \
         near the top, and everything on the machine slows down together.",
        gib(total - free),
        gib(total)
    );
    Finding {
        probe_id: MEMORY_PRESSURE.id,
        scope: MEMORY_PRESSURE.scope,
        severity,
        tag: Tag::Speed,
        summary,
        explain,
        guide: (severity != Severity::Green).then(|| {
            vec![
                "Open Task Manager → Processes and sort by Memory".into(),
                "Close or restart the largest idle app".into(),
                "Check the Ports tab for stray dev servers holding memory".into(),
            ]
        }),
        fix: None,
    }
}

#[cfg(windows)]
fn run_memory_pressure() -> Vec<Finding> {
    let script = "$os = Get-CimInstance Win32_OperatingSystem; \
                  '{0} {1}' -f $os.FreePhysicalMemory, $os.TotalVisibleMemorySize";
    let Some(raw) = crate::platform::windows::ps::run(script).ok() else {
        return vec![probe_failed(
            &MEMORY_PRESSURE,
            Tag::Speed,
            "read physical memory usage",
        )];
    };
    match parse_memory_pair(&raw) {
        Some((free, total)) => vec![memory_finding(free, total)],
        None => vec![probe_failed(
            &MEMORY_PRESSURE,
            Tag::Speed,
            "understand the memory report",
        )],
    }
}

#[cfg(not(windows))]
fn run_memory_pressure() -> Vec<Finding> {
    vec![]
}

// --- power_plan --------------------------------------------------------------

/// `"Power Scheme GUID: 381b4222-… (Balanced)"` → `"Balanced"`.
fn parse_power_plan(raw: &str) -> Option<String> {
    let start = raw.find('(')?;
    let end = raw.rfind(')')?;
    let name = raw[start + 1..end].trim();
    (!name.is_empty()).then(|| name.to_string())
}

fn power_plan_finding(plan: &str) -> Finding {
    // Windows' own "Power saver" plan caps CPU frequency — the same trap as
    // macOS Low Power Mode.
    let throttling = plan.eq_ignore_ascii_case("power saver");
    Finding {
        probe_id: POWER_PLAN.id,
        scope: POWER_PLAN.scope,
        severity: if throttling {
            Severity::Yellow
        } else {
            Severity::Green
        },
        tag: Tag::Speed,
        summary: if throttling {
            format!("Power plan is “{plan}” — the CPU is being held back")
        } else {
            format!("Power plan is “{plan}”")
        },
        explain: if throttling {
            "Power saver reduces the maximum CPU state and screen brightness. On a \
             plugged-in desktop or laptop it makes builds and dev servers noticeably \
             slower for no benefit."
                .to_string()
        } else {
            "The active plan does not cap CPU performance.".to_string()
        },
        guide: throttling.then(|| {
            vec![
                "Open Control Panel → Power Options".into(),
                "Choose “Balanced” or “High performance”".into(),
            ]
        }),
        fix: None,
    }
}

#[cfg(windows)]
fn run_power_plan() -> Vec<Finding> {
    let out = crate::commands::hidden_command("powercfg")
        .args(["/getactivescheme"])
        .output();
    let Ok(out) = out else {
        return vec![probe_failed(
            &POWER_PLAN,
            Tag::Speed,
            "read the active power plan",
        )];
    };
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    match parse_power_plan(&text) {
        Some(plan) => vec![power_plan_finding(&plan)],
        None => vec![probe_failed(
            &POWER_PLAN,
            Tag::Speed,
            "understand the power plan report",
        )],
    }
}

#[cfg(not(windows))]
fn run_power_plan() -> Vec<Finding> {
    vec![]
}

// --- startup_load ------------------------------------------------------------

const STARTUP_YELLOW: usize = 20;
const STARTUP_RED: usize = 40;

/// First line is the count, the second the names joined by `|`.
fn parse_startup(raw: &str) -> Option<(usize, Vec<String>)> {
    let mut lines = raw.lines().map(str::trim).filter(|line| !line.is_empty());
    let count = lines.next()?.parse::<usize>().ok()?;
    let names: Vec<String> = lines
        .next()
        .map(|line| {
            line.split('|')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some((count, names))
}

fn startup_finding(count: usize, names: &[String]) -> Finding {
    let severity = if count >= STARTUP_RED {
        Severity::Red
    } else if count >= STARTUP_YELLOW {
        Severity::Yellow
    } else {
        Severity::Green
    };
    let preview: Vec<&str> = names.iter().take(5).map(String::as_str).collect();
    Finding {
        probe_id: STARTUP_LOAD.id,
        scope: STARTUP_LOAD.scope,
        severity,
        tag: Tag::Speed,
        summary: format!("{count} startup item{}", if count == 1 { "" } else { "s" }),
        explain: if preview.is_empty() {
            "Nothing is registered to start with Windows besides what Task Manager \
             reports as enabled."
                .to_string()
        } else {
            format!(
                "Registered to start with Windows, which lengthens login. Examples: {}.",
                preview.join(", ")
            )
        },
        guide: (severity != Severity::Green).then(|| {
            vec![
                "Open Task Manager → Startup apps".into(),
                "Disable entries you don't need at login (nothing is uninstalled)".into(),
            ]
        }),
        fix: None,
    }
}

#[cfg(windows)]
fn run_startup_load() -> Vec<Finding> {
    let script = "$items = @(Get-CimInstance Win32_StartupCommand | \
                  Select-Object -ExpandProperty Name); \
                  $items.Count; $items -join '|'";
    let Some(raw) = crate::platform::windows::ps::run(script).ok() else {
        return vec![probe_failed(
            &STARTUP_LOAD,
            Tag::Speed,
            "list startup programs",
        )];
    };
    match parse_startup(&raw) {
        Some((count, names)) => vec![startup_finding(count, &names)],
        None => vec![probe_failed(
            &STARTUP_LOAD,
            Tag::Speed,
            "understand the startup list",
        )],
    }
}

#[cfg(not(windows))]
fn run_startup_load() -> Vec<Finding> {
    vec![]
}

// --- pending_reboot ----------------------------------------------------------

/// Three flags, pipe-separated (`True|False|False`). Any `True` means pending.
fn parse_pending_reboot(raw: &str) -> Option<bool> {
    let flags: Vec<bool> = raw
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| part.eq_ignore_ascii_case("true"))
        .collect();
    (!flags.is_empty()).then(|| flags.iter().any(|flag| *flag))
}

fn pending_reboot_finding(pending: bool) -> Finding {
    Finding {
        probe_id: PENDING_REBOOT.id,
        scope: PENDING_REBOOT.scope,
        severity: if pending {
            Severity::Yellow
        } else {
            Severity::Green
        },
        tag: Tag::Info,
        summary: if pending {
            "A restart is pending".into()
        } else {
            "No restart is pending".into()
        },
        explain: if pending {
            "Windows has updates or file replacements waiting for a reboot. Until it \
             happens, some installers and services can fail in confusing ways."
                .to_string()
        } else {
            "No servicing, update or file-replacement reboot is queued.".to_string()
        },
        guide: pending.then(|| vec!["Restart Windows when convenient".into()]),
        fix: None,
    }
}

#[cfg(windows)]
fn run_pending_reboot() -> Vec<Finding> {
    let script = "@(\
        (Test-Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending'), \
        (Test-Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired'), \
        (Test-Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\PendingFileRenameOperations')\
        ) -join '|'";
    let Some(raw) = crate::platform::windows::ps::run(script).ok() else {
        return vec![probe_failed(
            &PENDING_REBOOT,
            Tag::Info,
            "check for a pending restart",
        )];
    };
    match parse_pending_reboot(&raw) {
        Some(pending) => vec![pending_reboot_finding(pending)],
        None => vec![probe_failed(
            &PENDING_REBOOT,
            Tag::Info,
            "understand the restart check",
        )],
    }
}

#[cfg(not(windows))]
fn run_pending_reboot() -> Vec<Finding> {
    vec![]
}

// --- defender ----------------------------------------------------------------

/// `"True|False"` → (real-time protection, antivirus enabled).
fn parse_defender(raw: &str) -> Option<(bool, bool)> {
    let mut parts = raw.split('|').map(str::trim);
    let realtime = parts.next()?.eq_ignore_ascii_case("true");
    let antivirus = parts.next()?.eq_ignore_ascii_case("true");
    Some((realtime, antivirus))
}

fn defender_finding(realtime: bool, antivirus: bool) -> Finding {
    let off = antivirus && !realtime;
    Finding {
        probe_id: DEFENDER.id,
        scope: DEFENDER.scope,
        severity: if off { Severity::Red } else { Severity::Green },
        tag: Tag::Info,
        summary: if !antivirus {
            "Windows Defender antivirus is off".into()
        } else if off {
            "Defender real-time protection is off".into()
        } else {
            "Defender real-time protection is on".into()
        },
        explain: if !antivirus {
            "No antivirus is active according to Windows Security. Downloads, npm \
             packages and installers are unscanned on this machine."
                .to_string()
        } else if off {
            "Another security product may have taken over, or the setting was turned \
             off. Without real-time scanning, a malicious package install runs unchecked."
                .to_string()
        } else {
            "Downloads and installed packages are scanned as they are written.".to_string()
        },
        guide: (off || !antivirus)
            .then(|| vec!["Open Windows Security → Virus & threat protection".into()]),
        fix: None,
    }
}

#[cfg(windows)]
fn run_defender() -> Vec<Finding> {
    let script = "$s = Get-MpComputerStatus -ErrorAction SilentlyContinue; \
                  if ($null -eq $s) { '' } else { \
                    ('{0}|{1}' -f $s.RealTimeProtectionEnabled, $s.AntivirusEnabled) }";
    let Some(raw) = crate::platform::windows::ps::run(script).ok() else {
        return vec![probe_failed(
            &DEFENDER,
            Tag::Info,
            "read the Defender status",
        )];
    };
    match parse_defender(&raw) {
        Some((realtime, antivirus)) => vec![defender_finding(realtime, antivirus)],
        None => vec![probe_failed(
            &DEFENDER,
            Tag::Info,
            "understand the Defender report",
        )],
    }
}

#[cfg(not(windows))]
fn run_defender() -> Vec<Finding> {
    vec![]
}

// --- developer_mode / long_paths / fast_startup ------------------------------

/// A registry DWORD probe: `"1"`/`"0"`, absent or unreadable → `None`.
fn parse_registry_flag(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

/// The on/off copy for a boolean setting probe.
struct FlagCopy {
    on_summary: &'static str,
    off_summary: &'static str,
    on_explain: &'static str,
    off_explain: &'static str,
}

fn flag_finding(
    probe: &'static Probe,
    enabled: bool,
    copy: FlagCopy,
    tag: Tag,
    guide: Vec<String>,
) -> Finding {
    Finding {
        probe_id: probe.id,
        scope: probe.scope,
        severity: if enabled {
            Severity::Green
        } else {
            Severity::Yellow
        },
        tag,
        summary: if enabled {
            copy.on_summary
        } else {
            copy.off_summary
        }
        .to_string(),
        explain: if enabled {
            copy.on_explain
        } else {
            copy.off_explain
        }
        .to_string(),
        guide: (!enabled).then_some(guide),
        fix: None,
    }
}

fn developer_mode_finding(enabled: bool) -> Finding {
    flag_finding(
        &DEVELOPER_MODE,
        enabled,
        FlagCopy {
            on_summary: "Developer Mode is on",
            off_summary: "Developer Mode is off",
            on_explain: "Windows allows sideloaded apps and symlinks without elevation.",
            off_explain: "Without Developer Mode, npm/pnpm link and some build tools need \
                          an elevated shell to create symlinks. Most other work is unaffected.",
        },
        Tag::Info,
        vec![
            "Settings → System → For developers".into(),
            "Turn on Developer Mode".into(),
        ],
    )
}

fn long_paths_finding(enabled: bool) -> Finding {
    flag_finding(
        &LONG_PATHS,
        enabled,
        FlagCopy {
            on_summary: "Long paths are enabled",
            off_summary: "Long paths are disabled (260-character limit)",
            on_explain: "Deep node_modules and build output can exceed the old path limit safely.",
            off_explain: "Windows still enforces the legacy 260-character path limit for many \
                          tools. Deeply nested node_modules or build folders can fail with \
                          confusing \"path too long\" errors.",
        },
        Tag::Info,
        vec![
            "Open gpedit.msc → Computer Configuration → Administrative Templates → System → Filesystem".into(),
            "Enable Win32 long paths (or set HKLM\\SYSTEM\\CurrentControlSet\\Control\\FileSystem\\LongPathsEnabled to 1)".into(),
        ],
    )
}

fn fast_startup_finding(enabled: bool) -> Finding {
    Finding {
        probe_id: FAST_STARTUP.id,
        scope: FAST_STARTUP.scope,
        severity: if enabled {
            Severity::Yellow
        } else {
            Severity::Green
        },
        tag: Tag::Info,
        summary: if enabled {
            "Fast Startup is on".into()
        } else {
            "Fast Startup is off".into()
        },
        explain: if enabled {
            "Fast Startup hibernates the kernel on shutdown instead of fully restarting. \
             Services and drivers can keep stale state, which makes \"shut down and start\" \
             behave differently from a real restart (use Restart when changing dev tooling)."
                .to_string()
        } else {
            "Shutdown and restart both fully reload the kernel, so services start from a \
             clean state."
                .to_string()
        },
        guide: enabled.then(|| {
            vec![
                "Control Panel → Power Options → Choose what the power buttons do".into(),
                "Turn off “Turn on fast startup”".into(),
            ]
        }),
        fix: None,
    }
}

#[cfg(windows)]
fn registry_flag(path: &str, name: &str) -> Option<bool> {
    let script =
        format!("(Get-ItemProperty '{path}' -Name '{name}' -ErrorAction SilentlyContinue).{name}");
    crate::platform::windows::ps::run(&script)
        .ok()
        .and_then(|raw| parse_registry_flag(&raw))
}

#[cfg(windows)]
fn run_developer_mode() -> Vec<Finding> {
    match registry_flag(
        "HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AppModelUnlock",
        "AllowDevelopmentWithoutDevLicense",
    ) {
        Some(enabled) => vec![developer_mode_finding(enabled)],
        None => vec![probe_failed(
            &DEVELOPER_MODE,
            Tag::Info,
            "read the Developer Mode setting",
        )],
    }
}

#[cfg(not(windows))]
fn run_developer_mode() -> Vec<Finding> {
    vec![]
}

#[cfg(windows)]
fn run_long_paths() -> Vec<Finding> {
    match registry_flag(
        "HKLM:\\SYSTEM\\CurrentControlSet\\Control\\FileSystem",
        "LongPathsEnabled",
    ) {
        Some(enabled) => vec![long_paths_finding(enabled)],
        None => vec![probe_failed(
            &LONG_PATHS,
            Tag::Info,
            "read the long-path setting",
        )],
    }
}

#[cfg(not(windows))]
fn run_long_paths() -> Vec<Finding> {
    vec![]
}

#[cfg(windows)]
fn run_fast_startup() -> Vec<Finding> {
    match registry_flag(
        "HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Power",
        "HiberbootEnabled",
    ) {
        Some(enabled) => vec![fast_startup_finding(enabled)],
        None => vec![probe_failed(
            &FAST_STARTUP,
            Tag::Info,
            "read the Fast Startup setting",
        )],
    }
}

#[cfg(not(windows))]
fn run_fast_startup() -> Vec<Finding> {
    vec![]
}

// --- disk_health -------------------------------------------------------------

/// `"Disk 0=Healthy|Samsung SSD=Warning"` → (name, status) pairs.
fn parse_disk_health(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .flat_map(|line| line.split('|'))
        .filter_map(|entry| {
            let (name, status) = entry.split_once('=')?;
            let name = name.trim();
            let status = status.trim();
            (!name.is_empty() && !status.is_empty()).then(|| (name.to_string(), status.to_string()))
        })
        .collect()
}

fn disk_health_finding(disks: &[(String, String)]) -> Finding {
    let unhealthy: Vec<&(String, String)> = disks
        .iter()
        .filter(|(_, status)| {
            !status.eq_ignore_ascii_case("healthy") && !status.eq_ignore_ascii_case("unknown")
        })
        .collect();
    let names: Vec<String> = disks.iter().map(|(name, _)| name.clone()).collect();
    Finding {
        probe_id: DISK_HEALTH.id,
        scope: DISK_HEALTH.scope,
        severity: if unhealthy.is_empty() {
            Severity::Green
        } else {
            Severity::Red
        },
        tag: Tag::Info,
        summary: if unhealthy.is_empty() {
            format!(
                "{} disk{} reported healthy",
                disks.len(),
                if disks.len() == 1 { "" } else { "s" }
            )
        } else {
            format!(
                "{} disk{} report a problem",
                unhealthy.len(),
                if unhealthy.len() == 1 { "" } else { "s" }
            )
        },
        explain: if unhealthy.is_empty() {
            format!(
                "Storage health as reported by Windows: {}.",
                names.join(", ")
            )
        } else {
            format!(
                "Windows flags: {}. Back up anything important before the drive fails \
                 outright and check the vendor's diagnostic tool.",
                unhealthy
                    .iter()
                    .map(|(name, status)| format!("{name} ({status})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        },
        guide: (!unhealthy.is_empty()).then(|| {
            vec![
                "Back up important projects now".into(),
                "Check the drive's SMART data in the vendor tool or CrystalDiskInfo".into(),
            ]
        }),
        fix: None,
    }
}

#[cfg(windows)]
fn run_disk_health() -> Vec<Finding> {
    let script = "Get-PhysicalDisk -ErrorAction SilentlyContinue | \
                  ForEach-Object { '{0}={1}' -f $_.FriendlyName, $_.HealthStatus }";
    let Some(raw) = crate::platform::windows::ps::run(script).ok() else {
        return vec![probe_failed(
            &DISK_HEALTH,
            Tag::Info,
            "read physical disk health",
        )];
    };
    let disks = parse_disk_health(&raw);
    if disks.is_empty() {
        return vec![probe_failed(
            &DISK_HEALTH,
            Tag::Info,
            "understand the disk health report",
        )];
    }
    vec![disk_health_finding(&disks)]
}

#[cfg(not(windows))]
fn run_disk_health() -> Vec<Finding> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_memory_pairs() {
        assert_eq!(
            parse_memory_pair("2097152 8388608\n"),
            Some((2_097_152, 8_388_608))
        );
        assert_eq!(
            parse_memory_pair("1048576 1048576"),
            Some((1_048_576, 1_048_576))
        );
        assert_eq!(parse_memory_pair(""), None);
        assert_eq!(parse_memory_pair("junk"), None);
        // Free larger than total is a broken report, not a reading.
        assert_eq!(parse_memory_pair("9000 8000"), None);
        assert_eq!(parse_memory_pair("0 0"), None);
    }

    #[test]
    fn classifies_memory_pressure() {
        assert_eq!(memory_severity(91.0), Severity::Red);
        assert_eq!(memory_severity(85.0), Severity::Yellow);
        assert_eq!(memory_severity(40.0), Severity::Green);
        let finding = memory_finding(1_048_576, 8_388_608); // 1 of 8 GB free
        assert_eq!(finding.severity, Severity::Yellow);
        assert!(finding.summary.contains("88%"));
        assert!(finding.guide.is_some());
    }

    #[test]
    fn reads_the_power_plan_name() {
        let raw = "Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)";
        assert_eq!(parse_power_plan(raw), Some("Balanced".into()));
        assert_eq!(parse_power_plan("no parentheses here"), None);
        assert_eq!(parse_power_plan("garbage ()"), None);

        let saver = power_plan_finding("Power saver");
        assert_eq!(saver.severity, Severity::Yellow);
        assert!(saver.summary.contains("held back"));
        assert_eq!(power_plan_finding("Balanced").severity, Severity::Green);
    }

    #[test]
    fn parses_startup_counts_and_names() {
        assert_eq!(
            parse_startup("3\nOneDrive|Steam|Docker Desktop\r\n"),
            Some((
                3,
                vec![
                    "OneDrive".to_string(),
                    "Steam".into(),
                    "Docker Desktop".into()
                ]
            ))
        );
        assert_eq!(parse_startup("0\n"), Some((0, Vec::new())));
        assert_eq!(parse_startup("nope"), None);

        assert_eq!(startup_finding(25, &[]).severity, Severity::Yellow);
        assert_eq!(startup_finding(45, &[]).severity, Severity::Red);
        assert_eq!(startup_finding(3, &[]).severity, Severity::Green);
        assert!(startup_finding(3, &["A".into(), "B".into()])
            .explain
            .contains("A, B"));
    }

    #[test]
    fn parses_new_windows_settings() {
        assert_eq!(parse_defender("True|True"), Some((true, true)));
        assert_eq!(parse_defender("False|True"), Some((false, true)));
        assert_eq!(parse_defender("junk"), None);
        assert_eq!(defender_finding(false, true).severity, Severity::Red);
        assert_eq!(defender_finding(true, true).severity, Severity::Green);

        assert_eq!(parse_registry_flag("1\r\n"), Some(true));
        assert_eq!(parse_registry_flag("0"), Some(false));
        assert_eq!(parse_registry_flag(""), None);
        assert_eq!(developer_mode_finding(false).severity, Severity::Yellow);
        assert_eq!(long_paths_finding(false).severity, Severity::Yellow);
        assert!(long_paths_finding(true).guide.is_none());
        assert_eq!(fast_startup_finding(true).severity, Severity::Yellow);

        let disks = parse_disk_health("Samsung SSD=Healthy|Disk 1=Warning");
        assert_eq!(disks.len(), 2);
        assert_eq!(disk_health_finding(&disks).severity, Severity::Red);
        assert_eq!(
            disk_health_finding(&parse_disk_health("SSD=Healthy")).severity,
            Severity::Green
        );
    }

    #[test]
    fn parses_pending_reboot_flags() {
        assert_eq!(parse_pending_reboot("True|False|False"), Some(true));
        assert_eq!(parse_pending_reboot("false|false|false"), Some(false));
        assert_eq!(parse_pending_reboot(""), None);
        assert_eq!(parse_pending_reboot("||"), None);
        assert_eq!(pending_reboot_finding(true).severity, Severity::Yellow);
        assert_eq!(pending_reboot_finding(false).severity, Severity::Green);
    }

    /// Real-machine proof: prints what the Windows probes report here.
    #[test]
    #[ignore]
    fn windows_probes_report_on_this_machine() {
        for probe in [
            MEMORY_PRESSURE,
            POWER_PLAN,
            STARTUP_LOAD,
            PENDING_REBOOT,
            DEFENDER,
            DEVELOPER_MODE,
            LONG_PATHS,
            FAST_STARTUP,
            DISK_HEALTH,
        ] {
            let findings = (probe.run)();
            assert_eq!(findings.len(), 1, "{} should report one line", probe.id);
            let finding = &findings[0];
            println!(
                "{:?} {:?} — {}",
                finding.severity, probe.id, finding.summary
            );
        }
    }
}
