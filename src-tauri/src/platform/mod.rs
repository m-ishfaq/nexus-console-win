//! The OS boundary.
//!
//! Everything that talks to the operating system in a way that differs between
//! macOS and Windows lives under here (or is reached through a `#[cfg]` branch in
//! the command that needs it). Domain modules and commands consume the plain
//! records below, so the frontend sees one stable DTO shape on every platform.
//!
//! Phase 0 only implements the foundational Windows providers: ports, processes,
//! services (SCM + XAMPP) and a few system reads. Later phases add project
//! supervision, Docker, packages and richer diagnostics behind the same boundary.

use serde::Serialize;

#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;

/// One listening/established endpoint with its owning process.
/// Field-for-field mirror of the frontend `portDtoSchema`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortInfo {
    pub pid: u32,
    pub command: String,
    pub user: String,
    pub port: u16,
    pub proto: String,
    /// Local bind address (`0.0.0.0`, `127.0.0.1`, `::1`) when the OS reports
    /// it — it tells you whether a server is reachable from the network.
    pub address: Option<String>,
    pub cpu: Option<f64>,
    pub memory_bytes: Option<u64>,
}

/// One live system snapshot. Every field is optional on purpose: a metric that
/// cannot be read on this machine renders as "—", never as a fabricated zero.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetrics {
    pub platform: String,
    pub cpu_percent: Option<f64>,
    pub memory_total_bytes: Option<u64>,
    pub memory_used_bytes: Option<u64>,
    pub disk_free_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
    pub process_count: Option<u32>,
    pub listener_count: Option<u32>,
    /// When this snapshot was taken (Unix millis). The UI labels the numbers
    /// with it so "Last updated" reflects the sample, not the render.
    pub last_updated: u64,
}

/// One running process, as the Processes tab shows it. CPU is a sampled
/// percentage across all cores; every field is optional where Windows may not
/// report it (protected processes hide path/command line).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub command_line: Option<String>,
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub parent_pid: Option<u32>,
    pub threads: Option<u32>,
    pub handles: Option<u32>,
    /// Process creation time, unix epoch milliseconds. Drives uptime; null when
    /// the OS hides it (protected processes).
    pub started_at_ms: Option<i64>,
}

/// One manageable service. `status` follows the brew vocabulary the frontend
/// already understands (`started` / `stopped` / `error`), so `mapStatus()` in
/// `shared/brew/reconcile.ts` keeps working unchanged.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceInfo {
    pub name: String,
    pub status: String,
    pub pid: Option<u32>,
    pub cpu: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub uptime_secs: Option<u64>,
    pub port: Option<u16>,
    pub healthy: Option<bool>,
    /// Executable/registration path — the analog of a brew service's plist.
    pub plist: Option<String>,
    /// Names of services this one declares a dependency on (SCM `Dependencies`).
    /// `None` when the source has no dependency metadata (e.g. XAMPP processes).
    pub depends_on: Option<Vec<String>>,
}
