//! Windows services and XAMPP components.
//!
//! Two adapters behind one DTO:
//! - **SCM** — `Get-CimInstance Win32_Service` for discovery, `sc.exe` for control.
//!   Only development-relevant services are surfaced; listing all ~200 system
//!   services would bury the ones a developer manages.
//! - **XAMPP** — discovered from disk (never assumed), with Apache/MySQL ports
//!   read from their real config files and control through the shipped binaries.
//!
//! Nothing here uninstalls software or edits configuration. Stop/start only.

use super::{ports, ps};
use crate::commands::on_path;
use crate::error::{AppError, AppResult};
use crate::platform::ServiceInfo;
use serde::Deserialize;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// CREATE_NO_WINDOW — keeps console tools from flashing a window in a GUI app.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const APACHE_SERVICE: &str = "xampp-apache";
const MYSQL_SERVICE: &str = "xampp-mysql";

/// System service names/paths that are plausibly part of a dev environment.
/// Matched case-insensitively against name + path.
const DEV_MARKERS: &[&str] = &[
    "mysql",
    "mariadb",
    "postgres",
    "redis",
    "mongo",
    "apache",
    "nginx",
    "caddy",
    "traefik",
    "docker",
    "xampp",
    "wamp",
    "httpd",
    "ollama",
    "memcached",
    "elastic",
    "rabbitmq",
    "valkey",
    "clickhouse",
    "kafka",
    "zookeeper",
    "minio",
    "meili",
    "typesense",
    "supabase",
    "prometheus",
    "grafana",
    "jenkins",
    "gitlab",
    "sonar",
    "sqlserver",
    "mssql",
    "php",
];

#[derive(Debug, Deserialize)]
struct ScmRow {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    pid: Option<i64>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    mem: Option<i64>,
    /// `Win32_Service.Dependencies` — services this one depends on. Elements are
    /// optional because an empty dependency list serializes as `[null]`, and a
    /// strict `Vec<String>` would reject the whole row (which is exactly how the
    /// SCM list once vanished from the Services tab).
    #[serde(default)]
    deps: Option<Vec<Option<String>>>,
}

#[derive(Debug, Deserialize)]
struct ProcRow {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    pid: Option<i64>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    mem: Option<i64>,
}

fn hidden(command: &mut Command) -> &mut Command {
    command.creation_flags(CREATE_NO_WINDOW)
}

// ---- XAMPP discovery --------------------------------------------------------

/// Candidate roots, in priority order. `XAMPP_HOME` wins; common drive letters
/// cover installs that aren't on C:.
fn xampp_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(env_root) = std::env::var("XAMPP_HOME") {
        if !env_root.trim().is_empty() {
            roots.push(PathBuf::from(env_root));
        }
    }
    for drive in ["C", "D", "E", "F"] {
        roots.push(PathBuf::from(format!("{drive}:\\xampp")));
    }
    roots
}

fn apache_exe(root: &Path) -> PathBuf {
    root.join("apache").join("bin").join("httpd.exe")
}

fn mysql_exe(root: &Path) -> PathBuf {
    root.join("mysql").join("bin").join("mysqld.exe")
}

fn my_ini(root: &Path) -> PathBuf {
    let bin = root.join("mysql").join("bin").join("my.ini");
    if bin.exists() {
        bin
    } else {
        root.join("mysql").join("my.ini")
    }
}

fn installed_root(component: &str) -> Option<PathBuf> {
    xampp_roots().into_iter().find(|root| {
        let exe = if component == "apache" {
            apache_exe(root)
        } else {
            mysql_exe(root)
        };
        exe.is_file()
    })
}

/// `Listen 80` / `Listen 0.0.0.0:8080` → 8080. First directive wins.
fn parse_apache_port(conf: &str) -> Option<u16> {
    conf.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            let rest = lower.strip_prefix("listen ")?.trim();
            Some(rest.split_whitespace().next()?.to_string())
        })
        .find_map(|addr| {
            // Strip the address when present: `0.0.0.0:8080`, `[::]:8080`.
            let port = addr.rsplit(':').next().unwrap_or(&addr);
            port.parse::<u16>().ok()
        })
}

/// `port=3306` / `port = 3306` in `my.ini`.
fn parse_mysql_port(ini: &str) -> Option<u16> {
    ini.lines().find_map(|line| {
        let trimmed = line.trim();
        if trimmed.starts_with(';') || trimmed.starts_with('#') {
            return None;
        }
        let rest = trimmed.to_ascii_lowercase();
        let rest = rest.strip_prefix("port")?.trim_start();
        let rest = rest.strip_prefix('=').unwrap_or(rest).trim();
        rest.split_whitespace()
            .next()
            .and_then(|v| v.parse::<u16>().ok())
    })
}

fn apache_port(root: &Path) -> Option<u16> {
    let conf = std::fs::read_to_string(root.join("apache").join("conf").join("httpd.conf")).ok()?;
    parse_apache_port(&conf)
}

fn mysql_port(root: &Path) -> Option<u16> {
    let ini = std::fs::read_to_string(my_ini(root)).ok()?;
    parse_mysql_port(&ini)
}

fn xampp_processes() -> Vec<ProcRow> {
    let script = r#"$rows = New-Object System.Collections.ArrayList
foreach ($p in (Get-CimInstance Win32_Process -Filter "Name='httpd.exe' OR Name='mysqld.exe'" -ErrorAction SilentlyContinue)) {
  $mem = $null
  try { $q = Get-Process -Id $p.ProcessId -ErrorAction Stop; $mem = [int64]$q.WorkingSet64 } catch {}
  [void]$rows.Add([pscustomobject]@{ name = $p.Name; pid = [int]$p.ProcessId; path = $p.ExecutablePath; mem = $mem })
}
ConvertTo-Json -InputObject @($rows) -Compress"#;
    ps::run_json(script)
        .map(ps::as_array)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| serde_json::from_value::<ProcRow>(v).ok())
        .collect()
}

fn process_under<'a>(procs: &'a [ProcRow], exe_name: &str, root: &Path) -> Option<&'a ProcRow> {
    let root_text = root.to_string_lossy().to_lowercase();
    procs.iter().find(|p| {
        let name_ok = p
            .name
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(exe_name));
        let path_ok = p
            .path
            .as_deref()
            .map(|path| path.to_lowercase().starts_with(&root_text))
            .unwrap_or(false);
        name_ok && path_ok
    })
}

// ---- discovery --------------------------------------------------------------

fn scm_rows() -> Vec<ScmRow> {
    let script = r#"$procs = @{}
Get-Process -ErrorAction SilentlyContinue | ForEach-Object { $procs[[int]$_.Id] = [int64]$_.WorkingSet64 }
$rows = New-Object System.Collections.ArrayList
foreach ($s in (Get-CimInstance Win32_Service -ErrorAction SilentlyContinue)) {
  $procId = [int]$s.ProcessId
  $mem = $null
  if ($procId -gt 0 -and $procs.ContainsKey($procId)) { $mem = $procs[$procId] }
  $deps = @($s.Dependencies | Where-Object { $_ -ne $null -and "$_" -ne '' })
  [void]$rows.Add([pscustomobject]@{ name = $s.Name; state = $s.State; pid = $procId; path = $s.PathName; mem = $mem; deps = $deps })
}
ConvertTo-Json -InputObject @($rows) -Compress"#;
    ps::run_json(script)
        .map(ps::as_array)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| serde_json::from_value::<ScmRow>(v).ok())
        .collect()
}

/// SCM entries that belong to an application's own plumbing, not to a dev
/// server you would start or stop. Docker Desktop's privileged helper
/// (`com.docker.service`) keeps running while the engine itself is stopped, so
/// listing it as a started service made the Dashboard claim Docker was up while
/// the Docker page correctly reported the engine down. Engine state is the
/// Docker module's job — a service row must not fake it.
const APP_HELPER_SERVICES: &[&str] = &["com.docker.service", "docker desktop service"];

fn is_dev_service(row: &ScmRow) -> bool {
    let name = row.name.as_deref().unwrap_or("").trim().to_lowercase();
    if APP_HELPER_SERVICES.contains(&name.as_str()) {
        return false;
    }
    let haystack = format!(
        "{} {}",
        row.name.as_deref().unwrap_or(""),
        row.path.as_deref().unwrap_or("")
    )
    .to_lowercase();
    DEV_MARKERS.iter().any(|marker| haystack.contains(marker))
}

fn pid_port_map() -> HashMap<u32, u16> {
    let mut map = HashMap::new();
    for port in ports::list(true).unwrap_or_default() {
        map.entry(port.pid).or_insert(port.port);
    }
    map
}

/// Discoverable services. `with_stats` adds the listening-port lookup, which is a
/// second process-table query and only worth paying for on the Services tab.
pub fn list(with_stats: bool) -> AppResult<Vec<ServiceInfo>> {
    let mut out = Vec::new();
    let xprocs = xampp_processes();
    let port_map = if with_stats {
        pid_port_map()
    } else {
        HashMap::new()
    };

    for (name, component, exe_name) in [
        (APACHE_SERVICE, "apache", "httpd.exe"),
        (MYSQL_SERVICE, "mysql", "mysqld.exe"),
    ] {
        let Some(root) = installed_root(component) else {
            continue;
        };
        let proc = process_under(&xprocs, exe_name, &root);
        let started = proc.is_some();
        out.push(ServiceInfo {
            name: name.to_string(),
            status: if started { "started" } else { "stopped" }.to_string(),
            pid: proc
                .and_then(|p| p.pid)
                .filter(|p| *p > 0)
                .map(|p| p as u32),
            cpu: None,
            memory_bytes: proc
                .and_then(|p| p.mem)
                .filter(|m| *m >= 0)
                .map(|m| m as u64),
            uptime_secs: None,
            port: if component == "apache" {
                apache_port(&root)
            } else {
                mysql_port(&root)
            },
            healthy: if started { Some(true) } else { None },
            plist: Some(
                if component == "apache" {
                    apache_exe(&root)
                } else {
                    mysql_exe(&root)
                }
                .display()
                .to_string(),
            ),
            // XAMPP components are plain processes, not SCM services — there is
            // no dependency metadata to report, and inventing a chain would lie.
            depends_on: None,
        });
    }

    // Include dev services from SCM that aren't XAMPP (redis, mongo, etc.)
    for row in scm_rows().into_iter().filter(is_dev_service) {
        let Some(name) = row.name.clone() else {
            continue;
        };
        let running = row
            .state
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("running"));
        let pid = row.pid.filter(|p| *p > 0).map(|p| p as u32);
        out.push(ServiceInfo {
            name,
            status: if running { "started" } else { "stopped" }.to_string(),
            pid,
            cpu: None,
            memory_bytes: row.mem.filter(|m| *m >= 0).map(|m| m as u64),
            uptime_secs: None,
            port: pid.and_then(|p| port_map.get(&p).copied()),
            healthy: if running { Some(true) } else { None },
            plist: row.path,
            depends_on: row
                .deps
                .map(|deps| {
                    deps.into_iter()
                        .flatten()
                        .map(|dep| dep.trim().to_string())
                        .filter(|dep| !dep.is_empty())
                        .collect::<Vec<_>>()
                })
                .filter(|deps| !deps.is_empty()),
        });
    }

    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
}

// ---- control ----------------------------------------------------------------

pub(super) fn validate_service_name(name: &str) -> AppResult<()> {
    let ok = !name.is_empty()
        && name.len() <= 128
        && name.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '$' | '@' | '+' | ' ')
        });
    if ok {
        Ok(())
    } else {
        Err(AppError::InvalidName(format!(
            "invalid service name: {name}"
        )))
    }
}

/// Cheap "is this real SCM service running?" probe, used to confirm that an
/// elevated action actually took effect (the elevated console is hidden, so its
/// output can't be read back). `None` means no such SCM service.
pub(super) fn is_running(name: &str) -> Option<bool> {
    validate_service_name(name).ok()?;
    let script = format!(
        "$s = Get-Service -Name '{name}' -ErrorAction SilentlyContinue; \
         if ($s) {{ $s.Status.ToString() }}"
    );
    let out = ps::run(&script).ok()?;
    let state = out.trim();
    if state.is_empty() {
        return None;
    }
    Some(state.eq_ignore_ascii_case("running"))
}

fn sc(action: &str, name: &str) -> AppResult<()> {
    validate_service_name(name)?;
    let mut cmd = Command::new("sc.exe");
    cmd.args([action, name]);
    let out = hidden(&mut cmd)
        .output()
        .map_err(|e| AppError::Shell(format!("sc.exe: {e}")))?;
    let text = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() && !text.contains("FAILED") {
        return Ok(());
    }
    let lower = text.to_lowercase();
    if lower.contains("access is denied") || text.contains("拒绝访问") {
        Err(AppError::Forbidden(
            "permission denied — this service needs administrator rights".into(),
        ))
    } else if lower.contains("does not exist") || text.contains("指定的服务") {
        Err(AppError::NotFound(format!("service not found: {name}")))
    } else {
        Err(AppError::Shell(text.trim().replace("\r\n", " ")))
    }
}

fn xampp_pid(component: &str) -> Option<(PathBuf, u32)> {
    let root = installed_root(component)?;
    let exe = if component == "apache" {
        "httpd.exe"
    } else {
        "mysqld.exe"
    };
    let procs = xampp_processes();
    let pid = process_under(&procs, exe, &root)?.pid?;
    (pid > 0).then_some((root, pid as u32))
}

/// Where the child's own stdout/stderr go. MariaDB writes to the console, not to
/// `data/*.err`, so without this the failure reason was invisible and the UI
/// quoted a stale line from the last time somebody else started the server.
fn start_log_path(component: &str, root: &Path) -> PathBuf {
    if component == "apache" {
        root.join("apache").join("logs").join("nexus-start.log")
    } else {
        root.join("mysql").join("data").join("nexus-start.log")
    }
}

/// Point a freshly built command's stdout/stderr at the component's start log.
/// Best-effort: if the log can't be created the process still launches.
fn capture_start_output(cmd: &mut Command, component: &str, root: &Path) {
    let log = start_log_path(component, root);
    if let Some(dir) = log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(file) = std::fs::File::create(&log) {
        if let Ok(err) = file.try_clone() {
            cmd.stdout(Stdio::from(file)).stderr(Stdio::from(err));
        }
    }
}

fn start_xampp(component: &str) -> AppResult<()> {
    let root = installed_root(component)
        .ok_or_else(|| AppError::NotFound(format!("XAMPP {component} not found")))?;
    let bat_path = root
        .join(component)
        .join("bin")
        .join(format!("{}.bat", component));
    // Try the .bat file first (XAMPP convention), then fall back to the exe
    if bat_path.is_file() {
        let mut cmd = Command::new("cmd");
        cmd.arg("/C")
            .arg(bat_path)
            .current_dir(root.join(component).join("bin"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hidden(&mut cmd)
            .spawn()
            .map_err(|e| AppError::Shell(format!("start {component} via .bat: {e}")))?;
        // .bat spawns a child process; mark as started immediately
        return Ok(());
    }
    // The binary belongs to the component being started. This used to resolve to
    // `httpd.exe` for both, so "Start MySQL" launched Apache with MariaDB's
    // arguments — it errored on port 80 and the UI reported MySQL as failed.
    let exe = if component == "apache" {
        apache_exe(&root)
    } else {
        mysql_exe(&root)
    };
    if component == "apache" {
        let bin_dir = root.join("apache").join("bin");
        let mut cmd = Command::new(exe);
        cmd.current_dir(&bin_dir).stdin(Stdio::null());
        capture_start_output(&mut cmd, component, &root);
        hidden(&mut cmd)
            .spawn()
            .map_err(|e| AppError::Shell(format!("start Apache: {e}")))?;
    } else {
        let mysql_dir = root.join("mysql").join("bin");
        let mut cmd = Command::new(exe);
        cmd.current_dir(&mysql_dir).stdin(Stdio::null());
        capture_start_output(&mut cmd, component, &root);
        // MariaDB only reads `--defaults-file` when it is the FIRST argument.
        // `--standalone --defaults-file=…` aborts with
        // "unknown variable 'defaults-file=…'" and the server never starts.
        let ini = my_ini(&root);
        if ini.exists() {
            cmd.arg(format!("--defaults-file={}", ini.display()));
        }
        cmd.arg("--standalone");
        hidden(&mut cmd)
            .spawn()
            .map_err(|e| AppError::Shell(format!("start MySQL: {e}")))?;
    }
    wait_until_running(component, &root)
}
/// `spawn()` succeeding only means Windows created the process — a daemon that
/// exits immediately (bad config, port taken) would otherwise be reported as a
/// successful start. Poll briefly for the component to still be alive and fail
/// with the log location when it isn't.
fn wait_until_running(component: &str, root: &Path) -> AppResult<()> {
    let exe_name = if component == "apache" {
        "httpd.exe"
    } else {
        "mysqld.exe"
    };
    // InnoDB recovery alone can take several seconds, and a server that is
    // merely slow is not a failure — wait up to ~18s before declaring it dead.
    for attempt in 0..24 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(750));
        }
        if process_under(&xampp_processes(), exe_name, root).is_some() {
            return Ok(());
        }
    }
    let logs = if component == "apache" {
        root.join("apache").join("logs")
    } else {
        root.join("mysql").join("data")
    };
    // The child's own console output is the freshest evidence — MySQL writes its
    // complaints there, not to `data/*.err`. Fall back to the engine's own log.
    let reason =
        tail_line(&start_log_path(component, root)).or_else(|| last_log_line(component, root));
    let start_log = start_log_path(component, root);
    Err(AppError::Shell(match reason {
        Some(line) => format!(
            "XAMPP {component} stopped right after starting: {line} (logs: {}, {})",
            start_log.display(),
            logs.display()
        ),
        None => format!(
            "XAMPP {component} stopped right after starting and logged nothing — see {} and {}",
            start_log.display(),
            logs.display()
        ),
    }))
}

/// Last non-empty line of a file, if it exists. Reads only the tail: these logs
/// can be megabytes.
fn tail_line(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let start = bytes.len().saturating_sub(8 * 1024);
    let text = String::from_utf8_lossy(&bytes[start..]);
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(300).collect())
}

/// Last non-empty line of a component's own log. MySQL names its log after the
/// host (`<hostname>.err`), so the newest `*.err` in the data directory wins.
fn last_log_line(component: &str, root: &Path) -> Option<String> {
    let path = if component == "apache" {
        root.join("apache").join("logs").join("error.log")
    } else {
        let dir = root.join("mysql").join("data");
        std::fs::read_dir(&dir)
            .ok()?
            .flatten()
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("err"))
            })
            .filter_map(|entry| {
                let modified = entry.metadata().ok()?.modified().ok()?;
                Some((modified, entry.path()))
            })
            .max_by_key(|(modified, _)| *modified)?
            .1
    };
    tail_line(&path)
}

fn stop_xampp(component: &str) -> AppResult<()> {
    let root = installed_root(component)
        .ok_or_else(|| AppError::NotFound(format!("XAMPP {component} not found")))?;
    // MySQL gets a clean shutdown first via mysqladmin; Apache has no equivalent
    // without a registered service, so it is terminated by its own PID.
    if component == "mysql" {
        let admin = root.join("mysql").join("bin").join("mysqladmin.exe");
        if admin.is_file() {
            let mut cmd = Command::new(&admin);
            cmd.args(["-u", "root", "shutdown"])
                .current_dir(root.join("mysql").join("bin"));
            let stopped = hidden(&mut cmd)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if stopped {
                return Ok(());
            }
        }
    }
    // Try .bat shutdown first, then fall back to PID kill
    let bat_path = match component {
        "apache" => root.join("apache").join("bin").join("stop.bat"),
        "mysql" => root.join("mysql").join("bin").join("stop.bat"),
        _ => return Ok(()),
    };
    if bat_path.is_file() {
        let mut cmd = Command::new("cmd");
        cmd.arg("/C")
            .arg(bat_path)
            .current_dir(root.join(component).join("bin"));
        let _ = hidden(&mut cmd).output();
        return Ok(());
    }
    match xampp_pid(component) {
        Some((_, pid)) => super::processes::kill(pid, true),
        None => Ok(()), // already stopped
    }
}

fn restart_xampp(component: &str) -> AppResult<()> {
    match stop_xampp(component) {
        Ok(()) | Err(AppError::NotFound(_)) => {}
        Err(e) => return Err(e),
    }
    std::thread::sleep(std::time::Duration::from_millis(700));
    start_xampp(component)
}

pub fn start(name: &str) -> AppResult<()> {
    match name {
        APACHE_SERVICE => start_xampp("apache"),
        MYSQL_SERVICE => start_xampp("mysql"),
        other => sc("start", other),
    }
}

pub fn stop(name: &str) -> AppResult<()> {
    match name {
        APACHE_SERVICE => stop_xampp("apache"),
        MYSQL_SERVICE => stop_xampp("mysql"),
        other => sc("stop", other),
    }
}

pub fn restart(name: &str) -> AppResult<()> {
    match name {
        APACHE_SERVICE => restart_xampp("apache"),
        MYSQL_SERVICE => restart_xampp("mysql"),
        other => {
            let _ = sc("stop", other);
            std::thread::sleep(std::time::Duration::from_millis(700));
            sc("start", other)
        }
    }
}

/// Redis on Windows is typically a service or winget install.
/// Try SCM first, then check if redis-cli is available.
pub fn redis_service_action(action: &str, name: &str) -> AppResult<()> {
    // Try as a Windows service first.
    sc(action, name)?;
    // Post-action: verify port 6379 is listening
    let port_map = pid_port_map();
    let redis_running = port_map.values().any(|&p| p == 6379);
    if !redis_running {
        // If SCM said success but port isn't open, try launching redis-server
        let redis_exe = on_path(&["redis-server.exe"]);
        if let Some(exe) = redis_exe {
            let mut cmd = Command::new(exe);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.spawn().map_err(|e| AppError::Io(e.to_string()))?;
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real-machine XAMPP start through the exact code path the UI uses.
    /// Ignored by default because it spawns a database server.
    #[test]
    #[ignore]
    fn starts_and_stops_xampp_mysql() {
        let _ = stop_xampp("mysql");
        start_xampp("mysql").expect("start MySQL through the app path");
        assert!(xampp_pid("mysql").is_some(), "mysqld should be running");
        stop_xampp("mysql").expect("stop MySQL");
        assert!(xampp_pid("mysql").is_none(), "mysqld should be stopped");
    }

    #[test]
    fn parses_apache_listen_forms() {
        assert_eq!(parse_apache_port("Listen 80"), Some(80));
        assert_eq!(parse_apache_port("Listen 0.0.0.0:8080"), Some(8080));
        assert_eq!(parse_apache_port("Listen [::]:443\nListen 80"), Some(443));
        assert_eq!(parse_apache_port("# Listen 80"), None);
    }

    #[test]
    fn parses_mysql_port_forms() {
        assert_eq!(parse_mysql_port("[mysqld]\nport=3306"), Some(3306));
        assert_eq!(parse_mysql_port("[mysqld]\nport = 3307\n"), Some(3307));
        assert_eq!(parse_mysql_port("; port=9999"), None);
        assert_eq!(parse_mysql_port("[mysqld]\ndatadir=x"), None);
    }

    #[test]
    fn rejects_injection_in_service_names() {
        assert!(validate_service_name("MySQL80").is_ok());
        assert!(validate_service_name("xampp-apache").is_ok());
        assert!(validate_service_name("a; rm -rf /").is_err());
        assert!(validate_service_name("../../etc").is_err());
        assert!(validate_service_name("").is_err());
    }

    #[test]
    fn dev_marker_filter() {
        let dev = ScmRow {
            name: Some("MySQL80".into()),
            state: Some("Running".into()),
            pid: Some(1),
            path: None,
            mem: None,
            deps: None,
        };
        let sys = ScmRow {
            name: Some("Spooler".into()),
            state: Some("Running".into()),
            pid: Some(2),
            path: Some("C:\\Windows\\System32\\spoolsv.exe".into()),
            mem: None,
            deps: None,
        };
        assert!(is_dev_service(&dev));
        assert!(!is_dev_service(&sys));

        // Docker Desktop's helper keeps running with the engine stopped — it is
        // not a dev service, the Docker module reports engine state instead.
        let docker_helper = ScmRow {
            name: Some("com.docker.service".into()),
            state: Some("Running".into()),
            pid: Some(4),
            path: Some("C:\\Program Files\\Docker\\Docker\\com.docker.service".into()),
            mem: None,
            deps: None,
        };
        assert!(!is_dev_service(&docker_helper));

        // Newer markers keep working the same way.
        for name in [
            "kafka",
            "SQLSERVERAGENT",
            "jenkins",
            "Grafana",
            "MinIO",
            "php-cgi",
        ] {
            let row = ScmRow {
                name: Some(name.into()),
                state: Some("Running".into()),
                pid: Some(3),
                path: None,
                mem: None,
                deps: None,
            };
            assert!(is_dev_service(&row), "{name} should be dev-relevant");
        }
    }
}
