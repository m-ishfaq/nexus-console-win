// macOS-only internals still compiled on Windows to keep the command surface stable.
#![cfg_attr(windows, allow(dead_code))]
use crate::brew::{brew_error, run_brew, BrewLock, BREW_BUSY_MSG};
use crate::context::AppContext;
use crate::error::{AppError, AppResult};
use crate::util::{launchctl, lsof, ps, validate};
use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
#[cfg(not(windows))]
use tauri::Manager;
use tauri::{AppHandle, State};
#[cfg(windows)]
use tauri_plugin_notification::NotificationExt;

#[derive(Debug, Clone, serde::Deserialize)]
struct BrewEntry {
    name: String,
    status: String,
    file: Option<String>,
}

const SERVICES_CACHE_TTL: Duration = Duration::from_secs(60);

struct CachedList {
    entries: Vec<BrewEntry>,
    pid_map: HashMap<String, u32>,
    fetched_at: Instant,
}

/// Caches `brew services list --json` — the subprocess itself costs ~1s CPU /
/// ~1.6s wall, and re-running it on every 4s poll tick was the single biggest
/// CPU cost in the app. Reused while the launchctl pid map is unchanged (no
/// service started/stopped/crashed) and the TTL hasn't expired; explicitly
/// invalidated by every write command (covers installed/uninstalled formulas,
/// which don't move any pid).
#[derive(Default)]
pub struct ServicesCache(Mutex<Option<CachedList>>);

impl ServicesCache {
    pub fn invalidate(&self) {
        if let Ok(mut guard) = self.0.lock() {
            *guard = None;
        }
    }
}

fn cache_is_fresh(cached: &CachedList, pids: &HashMap<String, u32>) -> bool {
    cached.pid_map == *pids && cached.fetched_at.elapsed() < SERVICES_CACHE_TTL
}

/// Flat, Option-typed view of one brew service. Mirrored by the zod schema in JS.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceDto {
    pub name: String,
    pub status: String,
    pub pid: Option<u32>,
    pub cpu: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub uptime_secs: Option<u64>,
    pub port: Option<u16>,
    pub healthy: Option<bool>,
    pub plist: Option<String>,
    /// Services this one depends on, when the platform reports it (SCM on
    /// Windows). `null` when the platform has no such metadata.
    pub depends_on: Option<Vec<String>>,
}

#[cfg(windows)]
fn to_dto(s: crate::platform::ServiceInfo) -> ServiceDto {
    ServiceDto {
        name: s.name,
        status: s.status,
        pid: s.pid,
        cpu: s.cpu,
        memory_bytes: s.memory_bytes,
        uptime_secs: s.uptime_secs,
        port: s.port,
        healthy: s.healthy,
        plist: s.plist,
        depends_on: s.depends_on,
    }
}

#[cfg(windows)]
fn homebrew_unsupported<T>() -> AppResult<T> {
    Err(AppError::NotFound(
        "Homebrew is not available on Windows. Package management arrives with the \
         Winget / Chocolatey / Scoop adapters."
            .into(),
    ))
}

/// Windows: SCM + XAMPP services, mapped onto the same DTO the UI already
/// understands. No Homebrew, no launchctl.
#[cfg(windows)]
#[tauri::command]
pub async fn list_services(
    _ctx: State<'_, AppContext>,
    with_stats: bool,
    _app: AppHandle,
) -> AppResult<Vec<ServiceDto>> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::platform::windows::services::list(with_stats)
            .map(|rows| rows.into_iter().map(to_dto).collect())
    })
    .await
    .map_err(|e| AppError::Shell(format!("service task failed: {e}")))?
}

#[cfg(windows)]
#[tauri::command]
pub async fn start_service(
    name: String,
    _linked: bool,
    _ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    let started = tauri::async_runtime::spawn_blocking({
        let name = name.clone();
        move || crate::platform::windows::services::start(&name)
    })
    .await
    .map_err(|e| AppError::Shell(format!("service task failed: {e}")))?;
    if started.is_ok() {
        // Show native Windows notification
        let _ = app
            .notification()
            .builder()
            .title("Nexus")
            .body(format!("Service started: {name}"))
            .show();
        crate::commands::activity::record(
            &app,
            crate::commands::activity::Category::Service,
            "Service started",
            &name,
        );
    }
    started
}

#[cfg(windows)]
#[tauri::command]
pub async fn stop_service(
    name: String,
    _ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::STOP_SERVICE)?;
    let stopped = tauri::async_runtime::spawn_blocking({
        let name = name.clone();
        move || crate::platform::windows::services::stop(&name)
    })
    .await
    .map_err(|e| AppError::Shell(format!("service task failed: {e}")))?;
    if stopped.is_ok() {
        // Show native Windows notification
        let _ = app
            .notification()
            .builder()
            .title("Nexus")
            .body(format!("Service stopped: {name}"))
            .show();
        crate::commands::activity::record(
            &app,
            crate::commands::activity::Category::Service,
            "Service stopped",
            &name,
        );
    }
    stopped
}

#[cfg(windows)]
#[tauri::command]
pub async fn restart_service(
    name: String,
    _linked: bool,
    _ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::RESTART_SERVICE)?;
    tauri::async_runtime::spawn_blocking(move || crate::platform::windows::services::restart(&name))
        .await
        .map_err(|e| AppError::Shell(format!("service task failed: {e}")))?
}

#[cfg(windows)]
#[tauri::command]
pub async fn redis_service_action(app: AppHandle, action: String, name: String) -> AppResult<()> {
    // `start` is harmless; stopping a live Redis drops whatever is using it.
    if action == "stop" {
        crate::app_lock::guard(&app, crate::app_lock::STOP_SERVICE)?;
    }
    crate::platform::windows::services::redis_service_action(&action, &name)
}

/// Runs one refused start/stop/restart behind a single UAC prompt. The frontend
/// only calls this after the unelevated attempt returned `forbidden`, so the app
/// never asks for administrator rights speculatively (D-007).
#[cfg(windows)]
#[tauri::command]
pub async fn service_action_elevated(
    app: AppHandle,
    name: String,
    action: String,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::ELEVATED_SERVICE_ACTION)?;
    tauri::async_runtime::spawn_blocking(move || {
        let action = crate::platform::windows::elevate::ServiceAction::parse(&action)?;
        crate::platform::windows::elevate::run(action, &name)
    })
    .await
    .map_err(|e| AppError::Shell(format!("elevation task failed: {e}")))?
}

/// Registry vs ephemeral has no Windows analog yet — starting a service is
/// always persistent here, so this is a no-op rather than a lie.
#[cfg(windows)]
#[tauri::command]
pub async fn set_link_intent(
    _name: String,
    _linked: bool,
    _ctx: State<'_, AppContext>,
    _app: AppHandle,
) -> AppResult<()> {
    Ok(())
}

/// Windows: `winget install --id <id>`. Returns the id that was installed.
#[cfg(windows)]
#[tauri::command]
pub async fn install_formula(
    name: String,
    _ctx: State<'_, AppContext>,
    _app: AppHandle,
) -> AppResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::platform::windows::packages::install(&name)?;
        Ok(name)
    })
    .await
    .map_err(|e| AppError::Shell(format!("winget task failed: {e}")))?
}

/// Windows: `winget search <query>` → the package ids the UI can install.
#[cfg(windows)]
#[tauri::command]
pub async fn search_formulae(query: String, _ctx: State<'_, AppContext>) -> AppResult<Vec<String>> {
    if query.is_empty() || query.len() > 64 {
        return Err(AppError::InvalidName("invalid search query".into()));
    }
    tauri::async_runtime::spawn_blocking(move || crate::platform::windows::packages::search(&query))
        .await
        .map_err(|e| AppError::Shell(format!("winget task failed: {e}")))?
}

/// winget has no cheap "all published versions" query, and inventing one would
/// be worse than saying so.
#[cfg(windows)]
#[tauri::command]
pub async fn formula_versions(
    _name: String,
    _ctx: State<'_, AppContext>,
) -> AppResult<Vec<String>> {
    Err(AppError::NotFound(
        "winget does not expose a version list — it always installs the latest".into(),
    ))
}

/// Windows: uninstall through winget, behind the same native confirm as every
/// other destructive action (AGENTS: confirmation gates live in Rust).
#[cfg(windows)]
#[tauri::command]
pub async fn uninstall_formula(
    name: String,
    _ignore_dependents: bool,
    _ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::UNINSTALL_PACKAGE)?;
    tauri::async_runtime::spawn_blocking(move || {
        super::confirm_action(
            &app,
            &format!("Uninstall {name}?"),
            "This removes the program from Windows. Nexus does not keep a copy.",
            "Uninstall",
            true,
        )?;
        crate::platform::windows::packages::uninstall(&name)
    })
    .await
    .map_err(|e| AppError::Shell(format!("winget task failed: {e}")))?
}

/// Status + pid always; cpu/mem/health only when `with_stats` (skipped off the
/// Services tab so the sidebar badge stays cheap).
#[cfg(not(windows))]
/// `async` + `spawn_blocking` so brew/launchctl/ps/lsof run OFF the main thread —
/// a plain sync command would freeze the UI on every 4s poll (jank on tab switch).
#[tauri::command]
pub async fn list_services(
    ctx: State<'_, AppContext>,
    with_stats: bool,
    app: AppHandle,
) -> AppResult<Vec<ServiceDto>> {
    let brew_bin = ctx
        .brew_bin
        .as_ref()
        .ok_or_else(|| AppError::NotFound("Homebrew not found".into()))?
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cache = app.state::<ServicesCache>();
        let lock = app.state::<BrewLock>();
        collect_services(&cache, &lock, &brew_bin, with_stats)
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

/// Testable core (no Tauri State) — see `discovers_local_services`.
fn collect_services(
    cache: &ServicesCache,
    lock: &BrewLock,
    brew_bin: &str,
    with_stats: bool,
) -> AppResult<Vec<ServiceDto>> {
    let pids = launchctl::parse_launchctl(&run_launchctl());
    let entries = fetch_services_list(cache, lock, brew_bin, &pids)?;

    let (samples, listen_ports) = if with_stats && !pids.is_empty() {
        let ids: Vec<String> = pids.values().map(u32::to_string).collect();
        (
            ps::parse_ps(&run_ps(&ids)),
            lsof::parse_listening_ports(&run_lsof(&ids)),
        )
    } else {
        Default::default()
    };

    let services = entries
        .into_iter()
        .map(|e| {
            let pid = pids.get(&e.name).copied();
            let sample = pid.and_then(|p| samples.get(&p));
            // Real listening port from lsof; its presence is the health signal.
            let port = pid.and_then(|p| listen_ports.get(&p).copied());
            let healthy = if with_stats && e.status == "started" {
                Some(port.is_some())
            } else {
                None
            };
            ServiceDto {
                pid,
                cpu: sample.map(|s| s.cpu),
                memory_bytes: sample.map(|s| s.rss_bytes),
                uptime_secs: sample.map(|s| s.uptime_secs),
                port,
                healthy,
                plist: e.file,
                depends_on: None,
                name: e.name,
                status: e.status,
            }
        })
        .collect();
    Ok(services)
}

/// Last known list at any age — the fallback when brew is busy and we refuse to
/// start a competing process.
fn last_known(cache: &ServicesCache) -> Option<Vec<BrewEntry>> {
    cache.0.lock().ok()?.as_ref().map(|c| c.entries.clone())
}

/// Returns cached entries when the pid map is unchanged and the TTL hasn't
/// expired; otherwise re-runs `brew services list --json` and refreshes the cache.
fn fetch_services_list(
    cache: &ServicesCache,
    lock: &BrewLock,
    brew_bin: &str,
    pids: &HashMap<String, u32>,
) -> AppResult<Vec<BrewEntry>> {
    if let Ok(guard) = cache.0.lock() {
        if let Some(cached) = guard.as_ref() {
            if cache_is_fresh(cached, pids) {
                return Ok(cached.entries.clone());
            }
        }
    }

    // Every 4s this poll used to spawn `brew services list` regardless of what
    // else was running — so an install/start, or brew upgrading its own Ruby,
    // meant two brew processes fighting over brew's file lock ("lockf: already
    // locked", or a Ruby backtrace from a half-installed vendor Ruby). Take the
    // same BrewLock the mutations take, but `try_lock`: a `brew install` can run
    // for minutes and blocking here would freeze the poll (and the sidebar
    // badge) for all of it. Busy → serve the last known list, let the next tick
    // get the truth.
    let Ok(_guard) = lock.0.try_lock() else {
        return last_known(cache).ok_or_else(|| AppError::Busy(BREW_BUSY_MSG.into()));
    };

    let out = Command::new(brew_bin)
        .args(["services", "list", "--json"])
        // Same env as `run_brew` — this command builds its own `Command` (it
        // needs raw bytes for serde), so the vars don't come for free.
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_NO_ANALYTICS", "1")
        .output()
        .map_err(|e| AppError::Shell(format!("brew services list failed: {e}")))?;
    if !out.status.success() {
        // Stale data beats an error banner when brew is just mid-self-upgrade.
        let err = brew_error(&String::from_utf8_lossy(&out.stderr));
        if matches!(err, AppError::Busy(_)) {
            if let Some(entries) = last_known(cache) {
                return Ok(entries);
            }
        }
        return Err(err);
    }
    let entries: Vec<BrewEntry> = serde_json::from_slice(&out.stdout)
        .map_err(|e| AppError::Parse(format!("brew services json: {e}")))?;

    if let Ok(mut guard) = cache.0.lock() {
        *guard = Some(CachedList {
            entries: entries.clone(),
            pid_map: pids.clone(),
            fetched_at: Instant::now(),
        });
    }
    Ok(entries)
}

fn run_launchctl() -> String {
    Command::new("launchctl")
        .arg("list")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn run_ps(ids: &[String]) -> String {
    Command::new("ps")
        .args(["-o", "pid=,%cpu=,rss=,etime=", "-p", &ids.join(",")])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn run_lsof(ids: &[String]) -> String {
    Command::new("lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-a", "-p", &ids.join(",")])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

// ---- Write path (P3) -------------------------------------------------------

use crate::session::SessionServices;

fn brew_bin<'a>(ctx: &'a State<'_, AppContext>) -> AppResult<&'a str> {
    ctx.brew_bin
        .as_deref()
        .ok_or_else(|| AppError::NotFound("Homebrew not found".into()))
}

/// Track whether this service is app-started-ephemeral (stopped on quit) or not.
fn record_intent(session: &SessionServices, name: &str, linked: bool) {
    if linked {
        session.unmark(name); // registered → persists → never our quit-stop
    } else {
        session.mark_ephemeral(name);
    }
}

/// linked → `brew services start` (launchd-registered, persists); unlinked →
/// `brew services run` (ephemeral).
// async + spawn_blocking so the blocking `brew services …` subprocess (and the
// BrewLock hold) never runs on a tokio runtime thread — a plain sync command,
// or an async fn that blocks in its own body, would freeze the whole UI (the
// WebView can't paint the loader) until it returns. Same pattern as
// `list_services` above; state is reached via AppHandle since it must be moved
// into the 'static spawn_blocking closure.
#[cfg(not(windows))]
#[tauri::command]
pub async fn start_service(
    name: String,
    linked: bool,
    ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    validate::validate_formula(&name)?;
    let bin = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<BrewLock>();
        let _g = lock
            .0
            .lock()
            .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
        let action = if linked { "start" } else { "run" };
        // A wedged launchd label (bootstrapped-but-not-running) makes `brew
        // services start` fail with EIO 5 ("Bootstrap failed: 5"). brew's list
        // still reports it "stopped", so the UI only ever shows Start and never
        // a Stop to clear it — a deadlock. Bootout + retry once so Start
        // self-heals. ponytail: retry only on the failure path (happy path stays fast).
        if run_brew(&bin, &["services", action, &name]).is_err() {
            let _ = run_brew(&bin, &["services", "stop", &name]);
            run_brew(&bin, &["services", action, &name])?;
        }
        record_intent(&app.state::<SessionServices>(), &name, linked);
        app.state::<ServicesCache>().invalidate();
        Ok(())
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn stop_service(
    name: String,
    ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    validate::validate_formula(&name)?;
    let bin = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<BrewLock>();
        let _g = lock
            .0
            .lock()
            .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
        run_brew(&bin, &["services", "stop", &name])?;
        app.state::<SessionServices>().unmark(&name); // no longer running — nothing to quit-stop
        app.state::<ServicesCache>().invalidate();
        Ok(())
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn restart_service(
    name: String,
    linked: bool,
    ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    validate::validate_formula(&name)?;
    let bin = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<BrewLock>();
        let _g = lock
            .0
            .lock()
            .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
        run_brew(&bin, &["services", "stop", &name])?;
        let action = if linked { "start" } else { "run" };
        run_brew(&bin, &["services", action, &name])?;
        record_intent(&app.state::<SessionServices>(), &name, linked);
        app.state::<ServicesCache>().invalidate();
        Ok(())
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

/// macOS starts per-user launchd agents without elevation; the command exists so
/// the IPC surface is identical on every platform, and refuses rather than
/// pretending it did something.
#[cfg(not(windows))]
#[tauri::command]
pub async fn service_action_elevated(
    _app: AppHandle,
    _name: String,
    _action: String,
) -> AppResult<()> {
    Err(AppError::Forbidden(
        "per-action elevation is only used on Windows".into(),
    ))
}

/// The Windows-only Redis helper has no macOS analog — brew services already
/// covers redis there. Refuses rather than silently doing nothing.
#[cfg(not(windows))]
#[tauri::command]
pub async fn redis_service_action(
    _app: AppHandle,
    _action: String,
    _name: String,
) -> AppResult<()> {
    Err(AppError::NotFound(
        "Redis is managed through brew services on this platform".into(),
    ))
}

/// Migrate a RUNNING service between start (registered) and run (ephemeral).
#[cfg(not(windows))]
#[tauri::command]
pub async fn set_link_intent(
    name: String,
    linked: bool,
    ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    validate::validate_formula(&name)?;
    let bin = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<BrewLock>();
        let _g = lock
            .0
            .lock()
            .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
        run_brew(&bin, &["services", "stop", &name])?;
        let action = if linked { "start" } else { "run" };
        run_brew(&bin, &["services", action, &name])?;
        record_intent(&app.state::<SessionServices>(), &name, linked);
        app.state::<ServicesCache>().invalidate();
        Ok(())
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

/// `name` when brew actually ships it, otherwise the closest thing it does ship
/// (`elasticsearch` → `elastic/tap/elasticsearch-full`, `mongodb-community@7.0`
/// → `mongodb/brew/mongodb-community@7.0`). Falls back to `name` when the search
/// finds nothing, so the user sees brew's own error rather than ours.
fn resolve_installable(brew_bin: &str, name: &str) -> AppResult<String> {
    let base = validate::bare_formula(name.split('@').next().unwrap_or(name));
    let candidates = pick_versions(&run_brew(brew_bin, &["search", base])?, base);
    if candidates.iter().any(|c| c == name) {
        return Ok(name.to_string());
    }
    Ok(candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| name.to_string()))
}

/// Returns the formula that was actually installed — the card renames itself to
/// it, since it isn't always the name that was asked for.
#[cfg(not(windows))]
#[tauri::command]
pub async fn install_formula(
    name: String,
    ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<String> {
    validate::validate_formula(&name)?;
    let bin = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<BrewLock>();
        let _g = lock
            .0
            .lock()
            .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
        let target = resolve_installable(&bin, &name)?;
        run_brew(&bin, &["install", &target])?;
        app.state::<ServicesCache>().invalidate();
        Ok(target)
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

/// `brew search <query>` → formula/cask names (headers stripped).
#[cfg(not(windows))]
#[tauri::command]
pub async fn search_formulae(query: String, ctx: State<'_, AppContext>) -> AppResult<Vec<String>> {
    if query.is_empty() || query.len() > 64 {
        return Err(AppError::InvalidName("invalid search query".into()));
    }
    // `brew search` is a slow (cold: multi-second) subprocess. Run it off the
    // main thread so a sync command can't freeze the UI while it runs.
    let brew = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let out = run_brew(&brew, &["search", &query])?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("==>"))
            .map(String::from)
            .collect::<Vec<String>>())
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

/// `brew search <base>` output → the installable candidates for that service:
/// the base itself and its `@version` variants, base first. Names stay exactly
/// as brew printed them (tap-qualified where it is), since that's what
/// `brew install` needs back.
fn pick_versions(search_out: &str, base: &str) -> Vec<String> {
    let prefix = format!("{base}@");
    let pick = |keep: &dyn Fn(&str) -> bool| -> Vec<String> {
        search_out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("==>") && keep(validate::bare_formula(l)))
            .map(String::from)
            .collect()
    };
    let mut versions = pick(&|bare| bare == base || bare.starts_with(&prefix));
    if versions.is_empty() {
        // Core dropped some formulae and only a renamed tap build remains
        // (elasticsearch → elastic/tap/elasticsearch-full), so an exact match
        // finds nothing and the menu dead-ends on "No versions found". Fall back
        // to a prefix match on the bare name — a near-miss like `elasticvue`
        // still doesn't qualify.
        versions = pick(&|bare| bare.starts_with(base));
    }
    // Base first, then variants; stable otherwise.
    versions.sort_by_key(|v| (validate::bare_formula(v) != base, v.clone()));
    versions.dedup();
    versions
}

/// Available versions of a formula: the base + its `@version` variants
/// (e.g. redis → [redis, redis@8.2, redis@6.2]).
#[cfg(not(windows))]
#[tauri::command]
pub async fn formula_versions(name: String, ctx: State<'_, AppContext>) -> AppResult<Vec<String>> {
    validate::validate_formula(&name)?;
    // `brew search` is a slow (cold: multi-second) subprocess. Run it off the
    // main thread so opening the ⋯ menu never freezes the UI (the first-open lag).
    let brew = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        // Search by the bare name — `brew search mongodb/brew/x` matches only that
        // one formula, while the bare query lists every @version (tap-qualified,
        // which is exactly what install needs back).
        let base = validate::bare_formula(name.split('@').next().unwrap_or(&name)).to_string();
        let out = run_brew(&brew, &["search", &base])?;
        Ok(pick_versions(&out, &base))
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn uninstall_formula(
    name: String,
    ignore_dependents: bool,
    ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::UNINSTALL_PACKAGE)?;
    validate::validate_formula(&name)?;
    let bin = brew_bin(&ctx)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<BrewLock>();
        let _g = lock
            .0
            .lock()
            .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
        let mut args = vec!["uninstall"];
        if ignore_dependents {
            args.push("--ignore-dependencies");
        }
        args.push(&name);
        run_brew(&bin, &args)?;
        app.state::<ServicesCache>().invalidate();
        Ok(())
    })
    .await
    .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real `brew search` output, captured 2026-08-17.
    const REDIS_SEARCH: &str =
        "hiredis\niredis\nredis\nredis-leveldb\nredis@6.2\nredis@8.2\nredir\nredli\n";
    const ELASTICSEARCH_SEARCH: &str = "elastic/tap/elasticsearch-full\n\nelasticvue\n";

    #[test]
    fn versions_are_the_base_and_its_variants_only() {
        assert_eq!(
            pick_versions(REDIS_SEARCH, "redis"),
            ["redis", "redis@6.2", "redis@8.2"]
        );
    }

    #[test]
    fn falls_back_to_the_renamed_tap_build_when_core_has_none() {
        // `elasticsearch` no longer exists in core; only elastic/tap ships a
        // build. Without the fallback the ⋯ menu said "No versions found".
        assert_eq!(
            pick_versions(ELASTICSEARCH_SEARCH, "elasticsearch"),
            ["elastic/tap/elasticsearch-full"] // and never `elasticvue`
        );
    }

    #[test]
    fn parses_brew_services_json() {
        let json = include_str!("../../../fixtures/brew-services-list.json");
        let entries: Vec<BrewEntry> = serde_json::from_str(json).unwrap();
        let redis = entries.iter().find(|e| e.name == "redis").unwrap();
        assert_eq!(redis.status, "started");
        assert!(redis.file.is_some());
    }

    #[test]
    fn cache_is_fresh_tracks_pid_map_and_ttl() {
        let cached = CachedList {
            entries: vec![],
            pid_map: HashMap::from([("redis".to_string(), 100)]),
            fetched_at: Instant::now(),
        };
        assert!(cache_is_fresh(&cached, &cached.pid_map.clone()));

        let changed = HashMap::from([("redis".to_string(), 200)]);
        assert!(
            !cache_is_fresh(&cached, &changed),
            "a pid change (restart/crash) must invalidate the cache"
        );

        let expired = CachedList {
            fetched_at: Instant::now() - SERVICES_CACHE_TTL - Duration::from_secs(1),
            ..cached
        };
        assert!(!cache_is_fresh(&expired, &expired.pid_map.clone()));
    }

    #[test]
    fn busy_brew_serves_stale_instead_of_racing() {
        let cache = ServicesCache::default();
        let stale = vec![BrewEntry {
            name: "redis".into(),
            status: "started".into(),
            file: None,
        }];
        *cache.0.lock().unwrap() = Some(CachedList {
            entries: stale.clone(),
            pid_map: HashMap::new(),
            // Older than the TTL, so the fresh-cache path can't be what answers.
            fetched_at: Instant::now() - SERVICES_CACHE_TTL - Duration::from_secs(1),
        });

        let lock = BrewLock::default();
        let held = lock.0.lock().unwrap(); // stand in for an in-flight mutation
        let pids = HashMap::from([("redis".to_string(), 1)]);
        // "/nonexistent" would fail loudly if the lock check didn't short-circuit.
        let out = fetch_services_list(&cache, &lock, "/nonexistent/brew", &pids).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "redis");
        drop(held);
    }

    #[test]
    fn busy_brew_with_no_cache_reports_busy_not_failure() {
        let cache = ServicesCache::default();
        let lock = BrewLock::default();
        let held = lock.0.lock().unwrap();
        let err = fetch_services_list(&cache, &lock, "/nonexistent/brew", &HashMap::new())
            .expect_err("no cache + busy brew must error");
        assert!(
            matches!(err, AppError::Busy(_)),
            "must be Busy (calm UI), got {err:?}"
        );
        drop(held);
    }

    #[test]
    fn invalidate_clears_the_cache() {
        let cache = ServicesCache::default();
        *cache.0.lock().unwrap() = Some(CachedList {
            entries: vec![],
            pid_map: HashMap::new(),
            fetched_at: Instant::now(),
        });
        cache.invalidate();
        assert!(cache.0.lock().unwrap().is_none());
    }

    // Full orchestration against real brew on this Mac. Ignored in CI.
    // Run with: cargo test -- --ignored
    #[test]
    #[ignore]
    fn discovers_local_services() {
        let cache = ServicesCache::default();
        let lock = BrewLock::default();
        let services = collect_services(&cache, &lock, "/opt/homebrew/bin/brew", true).unwrap();
        let redis = services
            .iter()
            .find(|s| s.name == "redis")
            .expect("redis in brew services");
        println!("redis: {redis:?}");
        if redis.status == "started" {
            assert!(redis.cpu.is_some(), "running service has cpu sample");
            assert_eq!(redis.port, Some(6379));
        }
    }
}
