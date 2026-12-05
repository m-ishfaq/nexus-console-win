//! Startup profiles: named groups of project folders started in dependency order.
//!
//! Profiles are persisted as `profiles.json` in the app data directory next to
//! `settings.json`. "Running" is **derived** from the project supervisor rather
//! than stored, so a crash or a restart can never leave a profile claiming to be
//! running with nothing behind it.

use crate::commands::blocking;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Absolute project folders, launched in this order after dependencies.
    pub projects: Vec<String>,
    /// Profile ids that must be started before this one.
    pub dependencies: Vec<String>,
    /// Services to start when they are not already running (`mysql`, `apache`…).
    /// Not stopped again by this profile: services are shared infrastructure.
    #[serde(default)]
    pub services: Vec<String>,
    /// Open the first project in an editor after starting.
    #[serde(default)]
    pub open_in_ide: bool,
    /// Editor id (`vscode`, `cursor`, `qoder`); `None` means the default editor.
    #[serde(default)]
    pub ide: Option<String>,
    /// Open the first project's dev server in the default browser after it binds.
    #[serde(default)]
    pub open_in_browser: bool,
    /// Open the first project in its own `cmd.exe` window (not the in-app terminal).
    #[serde(default)]
    pub open_in_terminal: bool,
    /// Start this profile once, right after Nexus itself starts. Off by default:
    /// starting dev servers is never assumed.
    #[serde(default)]
    pub auto_start: bool,
    pub created_ms: u64,
}

/// What the editor sends to create or update a profile. Field-for-field the same
/// as `Profile` minus the identity/timestamp, so an update cannot move `id`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInput {
    pub name: String,
    pub projects: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub open_in_ide: bool,
    #[serde(default)]
    pub ide: Option<String>,
    #[serde(default)]
    pub open_in_browser: bool,
    #[serde(default)]
    pub open_in_terminal: bool,
    #[serde(default)]
    pub auto_start: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDto {
    pub id: String,
    pub name: String,
    pub projects: Vec<String>,
    pub dependencies: Vec<String>,
    pub services: Vec<String>,
    pub open_in_ide: bool,
    pub ide: Option<String>,
    pub open_in_browser: bool,
    pub open_in_terminal: bool,
    pub auto_start: bool,
    pub created_ms: u64,
    /// At least one of its projects is supervised right now.
    pub running: bool,
}

/// What starting or stopping a profile actually did.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRunDto {
    /// Projects acted on, in the order they were acted on.
    pub done: Vec<String>,
    /// `path: reason` for everything that failed. The rest still ran.
    pub failed: Vec<String>,
    /// Services this run started.
    pub services_started: Vec<String>,
    /// Services requested by the profile that were already running.
    pub services_running: Vec<String>,
    /// Services stopped by a profile stop (never the shared ones).
    pub services_stopped: Vec<String>,
    /// Services this stop left running because another profile still needs them.
    pub services_kept: Vec<String>,
    /// `http://127.0.0.1:PORT` opened in the browser, when asked for.
    pub opened_url: Option<String>,
    /// Non-fatal follow-up problems (editor missing, nothing bound to open).
    pub warnings: Vec<String>,
}

/// What Nexus knows about the services profiles asked for.
///
/// Two separate facts matter, and keeping them apart is what makes a profile
/// stop honest:
///
/// * **claims** — profiles that asked for the service during a start, whether
///   they were the one that brought it up or found it already running. A claim
///   lasts exactly as long as the profile is running.
/// * **starters** — profiles whose start actually brought the service up from
///   stopped. A service the user already had running before any profile touched
///   it has no starter, so a profile stop must never shut it down.
#[derive(Default)]
pub struct ProfileServiceLedger(std::sync::Mutex<LedgerState>);

#[derive(Default)]
struct LedgerState {
    claims: HashMap<String, Vec<String>>,
    starters: HashMap<String, Vec<String>>,
}

fn push_unique(owners: &mut Vec<String>, profile: &str) {
    if !owners.iter().any(|owner| owner == profile) {
        owners.push(profile.to_string());
    }
}

impl ProfileServiceLedger {
    /// `profile` asked for `service` in a start. `started` says whether *this*
    /// start is what brought it up; a second profile that finds it already
    /// running still gets a claim, so stopping that profile later can release
    /// the demand it never recorded otherwise.
    fn claim(&self, service: &str, profile: &str, started: bool) {
        if let Ok(mut state) = self.0.lock() {
            push_unique(
                state.claims.entry(service.to_string()).or_default(),
                profile,
            );
            if started {
                push_unique(
                    state.starters.entry(service.to_string()).or_default(),
                    profile,
                );
            }
        }
    }

    /// A profile stopped using the service: drop its claim, but remember who
    /// started the service until it is observed down (see [`Self::reconcile`]).
    fn release(&self, service: &str, profile: &str) {
        if let Ok(mut state) = self.0.lock() {
            if let Some(claims) = state.claims.get_mut(service) {
                claims.retain(|owner| owner != profile);
                if claims.is_empty() {
                    state.claims.remove(service);
                }
            }
        }
    }

    fn release_all(&self, profile: &str) {
        for service in self.claimed_by(profile) {
            self.release(&service, profile);
        }
    }

    fn claimants(&self, service: &str) -> Vec<String> {
        self.0
            .lock()
            .ok()
            .and_then(|state| state.claims.get(service).cloned())
            .unwrap_or_default()
    }

    /// Whether any profile start brought this service up from stopped.
    fn started_by_a_profile(&self, service: &str) -> bool {
        self.0
            .lock()
            .ok()
            .and_then(|state| state.starters.get(service).map(|owners| !owners.is_empty()))
            .unwrap_or(false)
    }

    /// Services this profile asked for during a start.
    fn claimed_by(&self, profile: &str) -> Vec<String> {
        self.0
            .lock()
            .map(|state| {
                state
                    .claims
                    .iter()
                    .filter(|(_, claims)| claims.iter().any(|owner| owner == profile))
                    .map(|(service, _)| service.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Forget services the machine now reports as down. A service the user
    /// stopped (or that crashed) is no longer ours to stop: if it comes back it
    /// comes back because the user started it, and a profile must leave it
    /// alone.
    fn reconcile(&self, statuses: &[(String, String)]) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        for (name, status) in statuses {
            if status != "started" {
                state.starters.remove(name);
            }
        }
    }
}

/// Desktop windows a profile start opened (its console and its IDE), kept as the
/// exact child processes Nexus spawned. Holding the child rather than a PID is
/// what makes closing them safe: the handle cannot be reused by another process.
#[derive(Default)]
pub struct ProfileWindowLedger(std::sync::Mutex<HashMap<String, OpenedWindows>>);

#[derive(Default)]
struct OpenedWindows {
    terminal: Option<std::process::Child>,
    editor: Option<std::process::Child>,
}

impl ProfileWindowLedger {
    fn record_terminal(&self, profile: &str, child: std::process::Child) {
        if let Ok(mut state) = self.0.lock() {
            state.entry(profile.to_string()).or_default().terminal = Some(child);
        }
    }

    fn record_editor(&self, profile: &str, child: std::process::Child) {
        if let Ok(mut state) = self.0.lock() {
            state.entry(profile.to_string()).or_default().editor = Some(child);
        }
    }

    /// Hand back (and forget) the windows recorded for this profile, so a stop
    /// never closes a window twice.
    fn take(&self, profile: &str) -> OpenedWindows {
        self.0
            .lock()
            .ok()
            .and_then(|mut state| state.remove(profile))
            .unwrap_or_default()
    }
}

/// Close a console window Nexus opened. Killing our own `cmd.exe` child is the
/// only reliable way to close an idle console, and it touches nothing the user
/// was running inside it that Nexus does not own — the project's dev server is a
/// separate supervised process stopped by `stop_project`.
fn close_terminal(mut child: std::process::Child) -> Result<(), String> {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return Ok(());
    }
    child
        .kill()
        .map_err(|e| format!("could not close the console window: {e}"))?;
    let _ = child.wait();
    Ok(())
}

/// Ask an editor window to close. Deliberately *not* forced: the editor runs its
/// normal close path, so unsaved buffers stay the user's decision. A process
/// that already exited (the launch was handed to an editor that was already
/// open) owns no window of ours, so there is nothing to close.
#[cfg(windows)]
fn close_editor(mut child: std::process::Child) -> Result<(), String> {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return Ok(());
    }
    let pid = child.id().to_string();
    let status = crate::commands::hidden_command("taskkill")
        .args(["/PID", &pid])
        .status()
        .map_err(|e| format!("could not ask the editor window to close: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("the editor window is still open (it may have unsaved changes)".to_string())
    }
}

#[cfg(not(windows))]
fn close_editor(mut child: std::process::Child) -> Result<(), String> {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return Ok(());
    }
    child
        .kill()
        .map_err(|e| format!("could not close the editor window: {e}"))?;
    let _ = child.wait();
    Ok(())
}

/// A service a stop leaves running, and the running profiles that still need
/// it — so the dialog can say *whose* work it is protecting, not just "in use".
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptServiceDto {
    pub service: String,
    /// Names of the running profiles that declare this service. Empty when the
    /// only thing holding it is another profile's start that has not been
    /// reconciled yet.
    pub used_by: Vec<String>,
}

/// A project a stop leaves running because another running profile still uses
/// it. Two profiles can share one dev server, so stopping one of them must not
/// take the other's server down.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptProjectDto {
    pub project: String,
    /// Names of the running profiles that also declare this project.
    pub used_by: Vec<String>,
}

/// What stopping a profile *could* also shut down, decided before anything runs
/// so the user can see exactly what they are agreeing to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStopPreviewDto {
    /// Brought up by a profile start, and no other running profile needs them.
    pub stoppable: Vec<String>,
    /// Brought up by a profile start but another running profile still needs it.
    pub kept: Vec<KeptServiceDto>,
    /// Projects this stop would leave running for another running profile.
    pub kept_projects: Vec<KeptProjectDto>,
}

fn store_path(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join("profiles.json"))
        .map_err(|e| AppError::Io(format!("no app data directory: {e}")))
}

fn load(path: &std::path::Path) -> AppResult<Vec<Profile>> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    // A corrupt file is reported, not silently replaced: the user's profiles are
    // theirs, and overwriting them loses data.
    serde_json::from_str(&raw)
        .map_err(|e| AppError::Parse(format!("profiles.json could not be read: {e}")))
}

fn save(path: &std::path::Path, profiles: &[Profile]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::Io(format!("could not create app data directory: {e}")))?;
    }
    let body = serde_json::to_string_pretty(profiles)
        .map_err(|e| AppError::Parse(format!("profiles could not be encoded: {e}")))?;
    // Write-then-rename so a crash can't truncate the user's profiles.
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, body)
        .map_err(|e| AppError::Io(format!("could not write profiles: {e}")))?;
    std::fs::rename(&temporary, path)
        .map_err(|e| AppError::Io(format!("could not replace profiles.json: {e}")))
}

fn validate_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidName("a profile needs a name".into()));
    }
    if trimmed.chars().count() > 60 {
        return Err(AppError::InvalidName(
            "profile names are limited to 60 characters".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_projects(projects: &[String]) -> AppResult<Vec<String>> {
    let mut unique = Vec::new();
    for project in projects {
        let path = std::path::Path::new(project);
        if !path.is_dir() {
            return Err(AppError::NotFound(format!(
                "no folder at {project} — projects must be existing folders"
            )));
        }
        let normalized = crate::project::display_path(path);
        if !unique.contains(&normalized) {
            unique.push(normalized);
        }
    }
    if unique.is_empty() {
        return Err(AppError::InvalidName(
            "a profile needs at least one project folder".into(),
        ));
    }
    Ok(unique)
}

/// Dependency-first order for `id`, including `id` itself.
/// Errors on an unknown dependency and on a cycle instead of guessing.
fn start_order(id: &str, profiles: &[Profile]) -> AppResult<Vec<String>> {
    fn visit(
        id: &str,
        profiles: &[Profile],
        done: &mut Vec<String>,
        visiting: &mut HashSet<String>,
    ) -> AppResult<()> {
        if done.iter().any(|seen| seen == id) {
            return Ok(());
        }
        if !visiting.insert(id.to_string()) {
            return Err(AppError::Parse(format!(
                "dependency cycle in profiles at “{id}”"
            )));
        }
        let profile = profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::NotFound(format!("Profile '{id}' not found")))?;
        for dependency in &profile.dependencies {
            visit(dependency, profiles, done, visiting)?;
        }
        visiting.remove(id);
        done.push(id.to_string());
        Ok(())
    }

    let mut order = Vec::new();
    visit(id, profiles, &mut order, &mut HashSet::new())?;
    Ok(order)
}

/// Services named by the given profiles, de-duplicated in start order.
fn service_order(profile_ids: &[String], profiles: &[Profile]) -> Vec<String> {
    let mut services: Vec<String> = Vec::new();
    for id in profile_ids {
        if let Some(profile) = profiles.iter().find(|p| &p.id == id) {
            for service in &profile.services {
                if !services.contains(service) {
                    services.push(service.clone());
                }
            }
        }
    }
    services
}

/// Each service a start would touch, with every profile in that start that
/// declares it. Starting "web" because it depends on "api" must not make "web"
/// the only profile on record for a database both of them asked for.
fn service_claims(order: &[String], profiles: &[Profile]) -> Vec<(String, Vec<String>)> {
    service_order(order, profiles)
        .into_iter()
        .map(|service| {
            let owners = order
                .iter()
                .filter(|profile_id| {
                    profiles
                        .iter()
                        .find(|profile| &profile.id == *profile_id)
                        .is_some_and(|profile| profile.services.contains(&service))
                })
                .cloned()
                .collect();
            (service, owners)
        })
        .collect()
}

/// `(name, status)` for every service this machine reports. Empty where the
/// platform has no service manager wired up — a profile then starts nothing.
fn service_statuses() -> Vec<(String, String)> {
    #[cfg(windows)]
    {
        crate::platform::windows::services::list(false)
            .map(|rows| rows.into_iter().map(|row| (row.name, row.status)).collect())
            .unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
async fn start_one_service(name: String) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::platform::windows::services::start(&name))
        .await
        .map_err(|e| AppError::Shell(format!("service task failed: {e}")))?
}

#[cfg(not(windows))]
async fn start_one_service(_name: String) -> AppResult<()> {
    Err(AppError::Unsupported(
        "starting services from a profile is not available on this platform yet".into(),
    ))
}

#[cfg(windows)]
async fn stop_one_service(name: String) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::platform::windows::services::stop(&name))
        .await
        .map_err(|e| AppError::Shell(format!("service task failed: {e}")))?
}

#[cfg(not(windows))]
async fn stop_one_service(_name: String) -> AppResult<()> {
    Err(AppError::Unsupported(
        "stopping services from a profile is not available on this platform yet".into(),
    ))
}

/// A profile counts as running while any of its projects is supervised.
fn is_running(profile: &Profile, running: &[String]) -> bool {
    profile.projects.iter().any(|path| running.contains(path))
}

/// Services a profile stop could touch, worked out from the ledger and the
/// machine's current service statuses.
struct ServicePolicy {
    stoppable: Vec<String>,
    kept: Vec<KeptServiceDto>,
}

/// Which of `id`'s services may be stopped now, and which must stay because
/// another running profile still needs them.
fn services_policy(
    id: &str,
    profiles: &[Profile],
    ledger: &ProfileServiceLedger,
    running: &[String],
    statuses: &[(String, String)],
) -> ServicePolicy {
    // A service the machine reports as down is not ours to stop any more.
    ledger.reconcile(statuses);

    let mut stoppable = Vec::new();
    let mut kept: Vec<KeptServiceDto> = Vec::new();
    let mut claimed = ledger.claimed_by(id);
    claimed.sort();
    for service in claimed {
        // Only a service that is actually up is a candidate — one already down
        // needs no stop and must not appear as a choice.
        let up = statuses
            .iter()
            .any(|(name, status)| name == &service && status == "started");
        if !up {
            continue;
        }
        // Never offer a service the user had running before any profile
        // touched it: Nexus did not start it, so Nexus does not stop it.
        if !ledger.started_by_a_profile(&service) {
            continue;
        }
        let claimed_elsewhere = ledger.claimants(&service).iter().any(|owner| owner != id);
        let used_by: Vec<String> = profiles
            .iter()
            .filter(|other| {
                other.id != id && is_running(other, running) && other.services.contains(&service)
            })
            .map(|other| other.name.clone())
            .collect();
        if claimed_elsewhere || !used_by.is_empty() {
            kept.push(KeptServiceDto { service, used_by });
        } else {
            stoppable.push(service);
        }
    }
    kept.sort_by(|a, b| a.service.cmp(&b.service));
    ServicePolicy { stoppable, kept }
}

/// Everything a stop of `id` would do, worked out once so the preview and the
/// stop itself can never disagree about what is safe.
struct StopPolicy {
    /// Projects to stop, dependents first.
    projects: Vec<String>,
    kept_projects: Vec<KeptProjectDto>,
    services: ServicePolicy,
}

fn stop_policy(
    id: &str,
    profiles: &[Profile],
    ledger: &ProfileServiceLedger,
    running: &[String],
    statuses: &[(String, String)],
) -> AppResult<StopPolicy> {
    let order = start_order(id, profiles)?;
    let mut projects = project_order(&order, profiles);
    projects.reverse();

    // A project another running profile declares is that profile's server as
    // much as ours, so it stays up. Profiles inside this stop (dependencies of
    // `id`) do not count: their projects are exactly what a stop of `id` has
    // always taken down with it, and they are only up because this profile was
    // started. Only projects the supervisor reports count as kept — one that is
    // already down cannot be lost.
    let mut kept_projects = Vec::new();
    projects.retain(|project| {
        if !running.contains(project) {
            return true;
        }
        let used_by: Vec<String> = profiles
            .iter()
            .filter(|other| {
                !order.contains(&other.id)
                    && is_running(other, running)
                    && other.projects.contains(project)
            })
            .map(|other| other.name.clone())
            .collect();
        if used_by.is_empty() {
            return true;
        }
        kept_projects.push(KeptProjectDto {
            project: project.clone(),
            used_by,
        });
        false
    });

    Ok(StopPolicy {
        projects,
        kept_projects,
        services: services_policy(id, profiles, ledger, running, statuses),
    })
}

/// Preview for the stop dialog: exactly what would shut down, and what would be
/// left alone (and why). Read-only.
#[tauri::command]
pub async fn profiles_stop_preview(app: AppHandle, id: String) -> AppResult<ProfileStopPreviewDto> {
    blocking(move || {
        let path = store_path(&app)?;
        let profiles = load(&path)?;
        if !profiles.iter().any(|profile| profile.id == id) {
            return Err(AppError::NotFound(format!("Profile '{id}' not found")));
        }
        let ledger = app.state::<ProfileServiceLedger>();
        let policy = stop_policy(
            &id,
            &profiles,
            &ledger,
            &running_projects(&app),
            &service_statuses(),
        )?;
        Ok(ProfileStopPreviewDto {
            stoppable: policy.services.stoppable,
            kept: policy.services.kept,
            kept_projects: policy.kept_projects,
        })
    })
    .await
}

/// How long to wait for a project's dev server to bind before moving on. Bounded
/// so a profile of workers (which never listen) still finishes quickly.
#[cfg(windows)]
const PORT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(windows)]
fn wait_for_port(pid: u32) -> Option<u16> {
    crate::commands::projects::wait_for_listener(pid, PORT_WAIT)
}

#[cfg(not(windows))]
fn wait_for_port(_pid: u32) -> Option<u16> {
    None
}

/// Projects of the given profiles, de-duplicated in start order.
fn project_order(profile_ids: &[String], profiles: &[Profile]) -> Vec<String> {
    let mut projects: Vec<String> = Vec::new();
    for id in profile_ids {
        if let Some(profile) = profiles.iter().find(|p| &p.id == id) {
            for project in &profile.projects {
                if !projects.contains(project) {
                    projects.push(project.clone());
                }
            }
        }
    }
    projects
}

fn running_projects(app: &AppHandle) -> Vec<String> {
    #[cfg(windows)]
    {
        app.state::<crate::platform::windows::supervisor::ProjectSupervisor>()
            .list()
            .into_iter()
            .map(|run| run.path)
            .collect()
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Vec::new()
    }
}

fn to_dto(profile: &Profile, running: &[String]) -> ProfileDto {
    ProfileDto {
        id: profile.id.clone(),
        name: profile.name.clone(),
        projects: profile.projects.clone(),
        dependencies: profile.dependencies.clone(),
        services: profile.services.clone(),
        open_in_ide: profile.open_in_ide,
        ide: profile.ide.clone(),
        open_in_browser: profile.open_in_browser,
        open_in_terminal: profile.open_in_terminal,
        auto_start: profile.auto_start,
        created_ms: profile.created_ms,
        running: profile.projects.iter().any(|p| running.contains(p)),
    }
}

/// Editor ids the launcher accepts. Anything else is refused rather than
/// silently replaced by the default editor.
const EDITORS: &[&str] = &["vscode", "cursor", "qoder"];

fn validated_ide(ide: Option<String>) -> AppResult<Option<String>> {
    match ide.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        None => Ok(None),
        Some(id) if EDITORS.contains(&id) => Ok(Some(id.to_string())),
        Some(other) => Err(AppError::InvalidName(format!("unknown editor: {other}"))),
    }
}

/// Service names are chosen from the live list in the UI, but they still cross
/// an IPC boundary, so they are checked here rather than trusted.
fn validate_services(services: &[String]) -> AppResult<Vec<String>> {
    let mut unique: Vec<String> = Vec::new();
    for service in services {
        let trimmed = service.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 120 {
            return Err(AppError::InvalidName(format!(
                "invalid service name: {service}"
            )));
        }
        if trimmed.chars().any(char::is_control) {
            return Err(AppError::InvalidName(
                "service names cannot contain control characters".into(),
            ));
        }
        if !unique.iter().any(|name| name == trimmed) {
            unique.push(trimmed.to_string());
        }
    }
    Ok(unique)
}

/// Validate an editor payload into the stored shape. Shared by create and
/// update so both paths can never disagree about what is allowed.
fn apply_input(input: ProfileInput, profiles: &[Profile]) -> AppResult<ProfileFields> {
    let name = validate_name(&input.name)?;
    let projects = validate_projects(&input.projects)?;
    let services = validate_services(&input.services)?;
    let ide = validated_ide(input.ide)?;

    let mut unique_deps = Vec::new();
    for dependency in input.dependencies {
        if !profiles.iter().any(|p| p.id == dependency) {
            return Err(AppError::NotFound(format!(
                "dependency profile '{dependency}' does not exist"
            )));
        }
        if !unique_deps.contains(&dependency) {
            unique_deps.push(dependency);
        }
    }

    Ok(ProfileFields {
        name,
        projects,
        dependencies: unique_deps,
        services,
        open_in_ide: input.open_in_ide,
        ide,
        open_in_browser: input.open_in_browser,
        open_in_terminal: input.open_in_terminal,
        auto_start: input.auto_start,
    })
}

struct ProfileFields {
    name: String,
    projects: Vec<String>,
    dependencies: Vec<String>,
    services: Vec<String>,
    open_in_ide: bool,
    ide: Option<String>,
    open_in_browser: bool,
    open_in_terminal: bool,
    auto_start: bool,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub async fn profiles_list(app: AppHandle) -> AppResult<Vec<ProfileDto>> {
    blocking(move || {
        let path = store_path(&app)?;
        let running = running_projects(&app);
        Ok(load(&path)?
            .iter()
            .map(|profile| to_dto(profile, &running))
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn profiles_create(app: AppHandle, input: ProfileInput) -> AppResult<ProfileDto> {
    blocking(move || {
        let path = store_path(&app)?;
        let mut profiles = load(&path)?;
        let fields = apply_input(input, &profiles)?;

        let profile = Profile {
            id: uuid::Uuid::new_v4().to_string(),
            name: fields.name,
            projects: fields.projects,
            dependencies: fields.dependencies,
            services: fields.services,
            open_in_ide: fields.open_in_ide,
            ide: fields.ide,
            open_in_browser: fields.open_in_browser,
            open_in_terminal: fields.open_in_terminal,
            auto_start: fields.auto_start,
            created_ms: now_ms(),
        };
        profiles.push(profile.clone());
        save(&path, &profiles)?;
        Ok(to_dto(&profile, &running_projects(&app)))
    })
    .await
}

/// Replace a profile's editable fields. The id and creation time never change,
/// and a profile cannot depend on itself.
#[tauri::command]
pub async fn profiles_update(
    app: AppHandle,
    id: String,
    input: ProfileInput,
) -> AppResult<ProfileDto> {
    blocking(move || {
        let path = store_path(&app)?;
        let mut profiles = load(&path)?;
        if !profiles.iter().any(|profile| profile.id == id) {
            return Err(AppError::NotFound(format!("Profile '{id}' not found")));
        }
        let fields = apply_input(input, &profiles)?;
        if fields.dependencies.contains(&id) {
            return Err(AppError::InvalidName(
                "a profile cannot depend on itself".into(),
            ));
        }

        let position = profiles
            .iter()
            .position(|profile| profile.id == id)
            .expect("checked above");
        profiles[position] = Profile {
            id: id.clone(),
            name: fields.name,
            projects: fields.projects,
            dependencies: fields.dependencies,
            services: fields.services,
            open_in_ide: fields.open_in_ide,
            ide: fields.ide,
            open_in_browser: fields.open_in_browser,
            open_in_terminal: fields.open_in_terminal,
            auto_start: fields.auto_start,
            created_ms: profiles[position].created_ms,
        };
        save(&path, &profiles)?;
        let updated = profiles[position].clone();
        Ok(to_dto(&updated, &running_projects(&app)))
    })
    .await
}

#[tauri::command]
pub async fn profiles_delete(app: AppHandle, id: String) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::DELETE_PROFILE)?;
    blocking(move || {
        let path = store_path(&app)?;
        let mut profiles = load(&path)?;
        let before = profiles.len();
        profiles.retain(|profile| profile.id != id);
        if profiles.len() == before {
            return Err(AppError::NotFound(format!("Profile '{id}' not found")));
        }
        // Remove the deleted id from other profiles so nothing dangles.
        for profile in &mut profiles {
            profile.dependencies.retain(|dependency| dependency != &id);
        }
        save(&path, &profiles)
    })
    .await
}

/// Start a profile: its services (when they are not already running), then its
/// dependencies and projects in order, then optionally the editor and browser.
/// One failure never stops the rest — everything that went wrong comes back in
/// the result.
#[tauri::command]
pub async fn profiles_start(app: AppHandle, id: String) -> AppResult<ProfileRunDto> {
    let (projects, claims, requested) = {
        let path = store_path(&app)?;
        let profiles = load(&path)?;
        let order = start_order(&id, &profiles)?;
        let requested = profiles.iter().find(|profile| profile.id == id).cloned();
        // Every profile in this start that *declares* the service gets the
        // claim, not only the one that was clicked.
        let claims = service_claims(&order, &profiles);
        (project_order(&order, &profiles), claims, requested)
    };

    let mut result = ProfileRunDto {
        done: Vec::new(),
        failed: Vec::new(),
        services_started: Vec::new(),
        services_running: Vec::new(),
        services_stopped: Vec::new(),
        services_kept: Vec::new(),
        opened_url: None,
        warnings: Vec::new(),
    };

    // Services first: a project usually needs its database before it boots.
    let statuses = service_statuses();
    for (service, owners) in claims {
        let already = statuses
            .iter()
            .any(|(name, status)| name == &service && status == "started");
        let ledger = app.state::<ProfileServiceLedger>();
        if already {
            // Already up — either the user's own service (no starter is
            // recorded, so it is never stopped by a profile) or another
            // profile's. Either way this start now needs it too.
            for owner in &owners {
                ledger.claim(&service, owner, false);
            }
            result.services_running.push(service);
            continue;
        }
        match start_one_service(service.clone()).await {
            Ok(()) => {
                // Only a start that brought it up is a starter — that is what
                // makes "stop what you started" honest later.
                for owner in &owners {
                    ledger.claim(&service, owner, true);
                }
                result.services_started.push(service);
            }
            Err(error) => result.failed.push(format!("service {service}: {error}")),
        }
    }

    // Each project is waited on until it binds (or the bounded wait runs out),
    // so the next project's port check sees this one's listener and moves to the
    // next free port instead of silently colliding.
    let mut listening: Vec<(String, u16)> = Vec::new();
    for project in projects {
        match crate::commands::projects::launch_project(app.clone(), project.clone(), None).await {
            Ok(pid) => {
                if let Some(port) = wait_for_port(pid) {
                    listening.push((project.clone(), port));
                }
                result.done.push(project);
            }
            Err(error) => result.failed.push(format!("{project}: {error}")),
        }
    }

    if let Some(profile) = requested {
        if profile.open_in_ide {
            if let Some(first) = profile.projects.first() {
                // Keep the child: a stop closes exactly this window and nothing
                // else on the desktop.
                match crate::commands::projects::launch_editor(first, profile.ide.as_deref()) {
                    Ok(child) => app.state::<ProfileWindowLedger>().record_editor(&id, child),
                    Err(error) => result
                        .warnings
                        .push(format!("could not open an editor: {error}")),
                }
            }
        }
        if profile.open_in_terminal {
            if let Some(first) = profile.projects.first() {
                match crate::commands::projects::launch_terminal(first) {
                    Ok(child) => app
                        .state::<ProfileWindowLedger>()
                        .record_terminal(&id, child),
                    Err(error) => result
                        .warnings
                        .push(format!("could not open a console window: {error}")),
                }
            }
        }
        if profile.open_in_browser {
            // The first project's own port, when it bound; otherwise the first
            // port that did bind. Nothing bound means no tab, and we say so.
            let port = profile
                .projects
                .first()
                .and_then(|first| {
                    listening
                        .iter()
                        .find(|(path, _)| path == first)
                        .map(|(_, port)| *port)
                })
                .or_else(|| listening.first().map(|(_, port)| *port));
            match port {
                Some(port) => match crate::commands::projects::open_project_url(port).await {
                    Ok(()) => result.opened_url = Some(format!("http://127.0.0.1:{port}")),
                    Err(error) => result
                        .warnings
                        .push(format!("could not open the browser: {error}")),
                },
                None => result
                    .warnings
                    .push("nothing was listening yet, so no browser tab was opened".to_string()),
            }
        }
    }

    crate::commands::activity::record(
        &app,
        crate::commands::activity::Category::Profile,
        "Profile started",
        &format!(
            "{id}: {} started, {} failed, {} service(s) started",
            result.done.len(),
            result.failed.len(),
            result.services_started.len()
        ),
    );
    crate::tray::refresh(&app);
    Ok(result)
}

/// Stop a profile's projects in reverse start order, and — only when asked — the
/// services that this profile start brought up and nothing else is using. A
/// project another still-running profile uses is left up and reported; stopping
/// it would take that profile's server down with it.
/// `confirmed` must be true for a service stop: the gate lives here, not in the
/// UI, so no caller can shut a shared database down by accident.
#[tauri::command]
pub async fn profiles_stop(
    app: AppHandle,
    id: String,
    stop_services: bool,
    confirmed: bool,
) -> AppResult<ProfileRunDto> {
    if stop_services && !confirmed {
        return Err(AppError::Forbidden(
            "stopping a profile's services needs explicit confirmation".into(),
        ));
    }
    let policy = {
        let path = store_path(&app)?;
        let profiles = load(&path)?;
        stop_policy(
            &id,
            &profiles,
            &app.state::<ProfileServiceLedger>(),
            &running_projects(&app),
            &service_statuses(),
        )?
    };

    let mut result = ProfileRunDto {
        done: Vec::new(),
        failed: Vec::new(),
        services_started: Vec::new(),
        services_running: Vec::new(),
        services_stopped: Vec::new(),
        services_kept: policy
            .services
            .kept
            .iter()
            .map(|kept| kept.service.clone())
            .collect(),
        opened_url: None,
        warnings: policy
            .kept_projects
            .iter()
            .map(|kept| {
                format!(
                    "left {} running — still used by {}",
                    kept.project,
                    kept.used_by.join(", ")
                )
            })
            .collect(),
    };
    for project in &policy.projects {
        match crate::commands::projects::stop_project(app.clone(), project.clone()).await {
            Ok(()) => result.done.push(project.clone()),
            Err(error) => result.failed.push(format!("{project}: {error}")),
        }
    }

    // The console and editor windows this profile opened exist only because of
    // it, so they are closed without asking. The browser tab is the one thing
    // Nexus cannot close: the browser owns it and killing the browser is not an
    // option, so nothing is claimed about it.
    let windows = app.state::<ProfileWindowLedger>().take(&id);
    if let Some(terminal) = windows.terminal {
        if let Err(error) = close_terminal(terminal) {
            result.warnings.push(error);
        }
    }
    if let Some(editor) = windows.editor {
        if let Err(error) = close_editor(editor) {
            result.warnings.push(error);
        }
    }

    // The profile is no longer running, so it no longer needs anything it
    // asked for — including the services the user chose to leave up. Dropping
    // the claims is what lets the *other* running profile (or a later stop) take
    // the last claim away and shut a service down cleanly.
    let ledger = app.state::<ProfileServiceLedger>();
    ledger.release_all(&id);

    if stop_services {
        for service in policy.services.stoppable {
            match stop_one_service(service.clone()).await {
                Ok(()) => result.services_stopped.push(service),
                Err(error) => result.failed.push(format!("service {service}: {error}")),
            }
        }
    }
    crate::commands::activity::record(
        &app,
        crate::commands::activity::Category::Profile,
        "Profile stopped",
        &format!(
            "{id}: {} stopped, {} failed",
            result.done.len(),
            result.failed.len()
        ),
    );
    crate::tray::refresh(&app);
    Ok(result)
}

/// Names of the profiles the supervisor reports as running, for the tray menu.
/// Read-only and cheap: one store read plus the supervisor's own list.
pub fn running_profile_names(app: &AppHandle) -> Vec<(String, String)> {
    let Ok(path) = store_path(app) else {
        return Vec::new();
    };
    let Ok(profiles) = load(&path) else {
        return Vec::new();
    };
    let running = running_projects(app);
    profiles
        .iter()
        .filter(|profile| is_running(profile, &running))
        .map(|profile| (profile.id.clone(), profile.name.clone()))
        .collect()
}

/// Profiles to start at launch, in store order. A profile that another auto-start
/// profile depends on is not started twice — the dependent's start order already
/// brings it up.
fn auto_start_plan(profiles: &[Profile]) -> Vec<String> {
    let mut covered: HashSet<String> = HashSet::new();
    let mut plan = Vec::new();
    for profile in profiles.iter().filter(|profile| profile.auto_start) {
        if covered.contains(&profile.id) {
            continue;
        }
        match start_order(&profile.id, profiles) {
            Ok(order) => covered.extend(order),
            // A broken profile is still attempted, so the failure is reported
            // once with its real reason instead of silently disappearing.
            Err(_) => {
                covered.insert(profile.id.clone());
            }
        }
        plan.push(profile.id.clone());
    }
    plan
}

/// Start every `auto_start` profile once, right after Nexus starts. Nothing here
/// can be confirmed interactively, so services are left alone and problems are
/// recorded in Activity instead of interrupting the launch.
pub async fn start_auto_profiles(app: AppHandle) {
    if !crate::settings::module_enabled(crate::settings::read(&app).as_ref(), "profiles") {
        return;
    }
    let profiles = match store_path(&app).and_then(|path| load(&path)) {
        Ok(profiles) => profiles,
        Err(error) => {
            crate::commands::activity::record(
                &app,
                crate::commands::activity::Category::Profile,
                "Auto-start could not read profiles",
                &error.to_string(),
            );
            return;
        }
    };
    for id in auto_start_plan(&profiles) {
        match profiles_start(app.clone(), id.clone()).await {
            Ok(run) => {
                if !run.failed.is_empty() {
                    crate::commands::activity::record(
                        &app,
                        crate::commands::activity::Category::Profile,
                        "Profile auto-start had failures",
                        &format!("{id}: {} step(s) failed", run.failed.len()),
                    );
                }
            }
            Err(error) => crate::commands::activity::record(
                &app,
                crate::commands::activity::Category::Profile,
                "Profile auto-start failed",
                &format!("{id}: {error}"),
            ),
        }
    }
    crate::tray::refresh(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, deps: &[&str], projects: &[&str]) -> Profile {
        Profile {
            id: id.into(),
            name: id.into(),
            projects: projects.iter().map(|p| p.to_string()).collect(),
            dependencies: deps.iter().map(|d| d.to_string()).collect(),
            services: Vec::new(),
            open_in_ide: false,
            ide: None,
            open_in_browser: false,
            open_in_terminal: false,
            auto_start: false,
            created_ms: 0,
        }
    }

    #[test]
    fn auto_start_starts_a_dependency_once_not_twice() {
        let mut base = profile("base", &[], &["C:/base"]);
        base.auto_start = true;
        let mut web = profile("web", &["base"], &["C:/web"]);
        web.auto_start = true;
        let quiet = profile("quiet", &[], &["C:/quiet"]);
        // "web" is considered first and its start order includes "base", so
        // "base" must not be started a second time.
        let plan = auto_start_plan(&[web, base, quiet]);
        assert_eq!(plan, vec!["web"]);
    }

    #[test]
    fn auto_start_is_off_for_profiles_saved_before_it_existed() {
        // The field is defaulted: an old profiles.json must keep loading.
        let raw = r#"[{"id":"a","name":"A","projects":["C:/a"],"dependencies":[],"createdMs":1}]"#;
        let profiles: Vec<Profile> = serde_json::from_str(raw).unwrap();
        assert!(!profiles[0].auto_start);
    }

    #[test]
    fn services_follow_start_order_without_duplicates() {
        let mut db = profile("db", &[], &["C:/a"]);
        db.services = vec!["mysql".into(), "apache".into()];
        let mut api = profile("api", &["db"], &["C:/b"]);
        api.services = vec!["mysql".into()];
        let profiles = vec![db, api];
        let order = start_order("api", &profiles).unwrap();
        assert_eq!(service_order(&order, &profiles), vec!["mysql", "apache"]);
    }

    fn with_services(id: &str, project: &str, services: &[&str]) -> Profile {
        let mut saved = profile(id, &[], &[project]);
        saved.services = services.iter().map(|name| name.to_string()).collect();
        saved
    }

    fn started(names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .map(|name| (name.to_string(), "started".to_string()))
            .collect()
    }

    #[test]
    fn a_dependency_also_owns_the_services_it_declared() {
        let mut db = profile("db", &[], &["C:/api"]);
        db.services = vec!["mysql".into()];
        let mut web = profile("web", &["db"], &["C:/web"]);
        web.services = vec!["mysql".into()];
        let profiles = vec![db, web];
        let order = start_order("web", &profiles).unwrap();
        assert_eq!(
            service_claims(&order, &profiles),
            vec![(
                "mysql".to_string(),
                vec!["db".to_string(), "web".to_string()]
            )]
        );
    }

    #[test]
    fn a_second_laravel_profile_keeps_the_first_stop_from_stranding_shared_services() {
        let api = with_services("api", "C:/api", &["apache", "mysql"]);
        let web = with_services("web", "C:/web", &["apache", "mysql"]);
        let profiles = vec![api, web];
        let ledger = ProfileServiceLedger::default();
        // "api" started both; "web" found them already up when it started.
        ledger.claim("apache", "api", true);
        ledger.claim("mysql", "api", true);
        ledger.claim("apache", "web", false);
        ledger.claim("mysql", "web", false);
        let both = vec!["C:/api".to_string(), "C:/web".to_string()];
        let statuses = started(&["apache", "mysql"]);

        let api_stop = services_policy("api", &profiles, &ledger, &both, &statuses);
        assert!(api_stop.stoppable.is_empty());
        assert_eq!(api_stop.kept.len(), 2);
        assert!(api_stop
            .kept
            .iter()
            .any(|kept| kept.service == "mysql" && kept.used_by == vec!["web".to_string()]));

        // Stopping "api" releases only its own demand, so "web" can still take
        // the shared services down when it stops.
        ledger.release_all("api");
        let web_stop = services_policy(
            "web",
            &profiles,
            &ledger,
            &["C:/web".to_string()],
            &statuses,
        );
        assert_eq!(web_stop.stoppable, vec!["apache", "mysql"]);
        assert!(web_stop.kept.is_empty());
    }

    #[test]
    fn a_project_another_running_profile_shares_is_left_running() {
        let api = profile("api", &[], &["C:/shared"]);
        let web = profile("web", &[], &["C:/web", "C:/shared"]);
        let profiles = vec![api, web];
        let ledger = ProfileServiceLedger::default();
        let running = vec!["C:/web".to_string(), "C:/shared".to_string()];

        let policy = stop_policy("api", &profiles, &ledger, &running, &[]).unwrap();
        assert!(policy.projects.is_empty());
        assert_eq!(
            policy.kept_projects,
            vec![KeptProjectDto {
                project: "C:/shared".into(),
                used_by: vec!["web".into()],
            }]
        );

        // "web" is gone, so nobody else needs the shared dev server.
        let policy = stop_policy("api", &profiles, &ledger, &["C:/web".to_string()], &[]).unwrap();
        assert_eq!(policy.projects, vec!["C:/shared"]);
        assert!(policy.kept_projects.is_empty());
    }

    #[test]
    fn a_dependency_still_goes_down_with_the_profile_that_started_it() {
        let api = profile("api", &[], &["C:/api"]);
        let web = profile("web", &["api"], &["C:/web"]);
        let profiles = vec![api, web];
        let ledger = ProfileServiceLedger::default();
        let running = vec!["C:/api".to_string(), "C:/web".to_string()];

        // "api" is part of this stop, so its project is not protected from it.
        let policy = stop_policy("web", &profiles, &ledger, &running, &[]).unwrap();
        assert_eq!(policy.projects, vec!["C:/web", "C:/api"]);
        assert!(policy.kept_projects.is_empty());
    }

    #[test]
    fn a_service_the_user_already_had_is_never_offered() {
        let api = with_services("api", "C:/api", &["mysql"]);
        let ledger = ProfileServiceLedger::default();
        // Found running: demanded, but Nexus never started it.
        ledger.claim("mysql", "api", false);
        let policy = services_policy(
            "api",
            &[api],
            &ledger,
            &["C:/api".to_string()],
            &started(&["mysql"]),
        );
        assert!(policy.stoppable.is_empty());
        assert!(policy.kept.is_empty());
    }

    #[test]
    fn a_service_that_went_down_is_no_longer_ours_to_stop() {
        let api = with_services("api", "C:/api", &["mysql"]);
        let ledger = ProfileServiceLedger::default();
        ledger.claim("mysql", "api", true);
        let down = vec![("mysql".to_string(), "stopped".to_string())];
        let policy = services_policy(
            "api",
            std::slice::from_ref(&api),
            &ledger,
            &["C:/api".to_string()],
            &down,
        );
        assert!(policy.stoppable.is_empty());

        // The user started it again by hand: a profile must leave it alone.
        let policy = services_policy(
            "api",
            &[api],
            &ledger,
            &["C:/api".to_string()],
            &started(&["mysql"]),
        );
        assert!(policy.stoppable.is_empty());
        assert!(policy.kept.is_empty());
    }

    #[test]
    fn service_names_are_validated() {
        assert_eq!(
            validate_services(&[" mysql ".into(), "mysql".into()]).unwrap(),
            vec!["mysql"]
        );
        assert!(validate_services(&["".into()]).is_err());
        assert!(validate_services(&["bad\nname".into()]).is_err());
    }

    #[test]
    fn only_known_editors_are_accepted() {
        assert_eq!(validated_ide(None).unwrap(), None);
        assert_eq!(validated_ide(Some(" ".into())).unwrap(), None);
        assert_eq!(
            validated_ide(Some("cursor".into())).unwrap(),
            Some("cursor".into())
        );
        assert!(validated_ide(Some("notapad".into())).is_err());
    }

    #[test]
    fn input_validation_shares_one_path_for_create_and_update() {
        let existing = vec![profile("other", &[], &["C:/a"])];
        let dir = std::env::temp_dir().to_string_lossy().to_string();
        let input = ProfileInput {
            name: "  Full stack ".into(),
            projects: vec![dir],
            dependencies: vec!["other".into(), "other".into()],
            services: vec!["mysql".into()],
            open_in_ide: true,
            ide: Some("vscode".into()),
            open_in_browser: true,
            open_in_terminal: true,
            auto_start: false,
        };
        let fields = apply_input(input, &existing).unwrap();
        assert_eq!(fields.name, "Full stack");
        assert_eq!(fields.dependencies, vec!["other"]);
        assert_eq!(fields.services, vec!["mysql"]);
        assert!(fields.open_in_ide && fields.open_in_browser);

        let ghost = ProfileInput {
            name: "x".into(),
            projects: vec!["Z:\\definitely\\not\\here".into()],
            dependencies: Vec::new(),
            services: Vec::new(),
            open_in_ide: false,
            ide: None,
            open_in_browser: false,
            open_in_terminal: false,
            auto_start: false,
        };
        assert!(apply_input(ghost, &existing).is_err());
    }

    #[test]
    fn orders_dependencies_before_dependents() {
        let profiles = vec![
            profile("db", &[], &["C:/a"]),
            profile("api", &["db"], &["C:/b"]),
            profile("web", &["api"], &["C:/c"]),
        ];
        assert_eq!(
            start_order("web", &profiles).unwrap(),
            vec!["db", "api", "web"]
        );
        assert_eq!(start_order("db", &profiles).unwrap(), vec!["db"]);
    }

    #[test]
    fn a_diamond_dependency_starts_once() {
        let profiles = vec![
            profile("base", &[], &["C:/a"]),
            profile("left", &["base"], &["C:/b"]),
            profile("right", &["base"], &["C:/c"]),
            profile("top", &["left", "right"], &["C:/d"]),
        ];
        assert_eq!(
            start_order("top", &profiles).unwrap(),
            vec!["base", "left", "right", "top"]
        );
        assert_eq!(
            project_order(&start_order("top", &profiles).unwrap(), &profiles),
            vec!["C:/a", "C:/b", "C:/c", "C:/d"]
        );
    }

    #[test]
    fn cycles_are_an_error_not_a_hang() {
        let profiles = vec![
            profile("a", &["b"], &["C:/a"]),
            profile("b", &["a"], &["C:/b"]),
        ];
        assert!(start_order("a", &profiles).is_err());
    }

    #[test]
    fn missing_dependency_is_an_error() {
        let profiles = vec![profile("a", &["ghost"], &["C:/a"])];
        assert!(start_order("a", &profiles).is_err());
        assert!(start_order("nope", &profiles).is_err());
    }

    #[test]
    fn shared_projects_are_not_started_twice() {
        let profiles = vec![
            profile("a", &[], &["C:/shared"]),
            profile("b", &[], &["C:/shared", "C:/b"]),
        ];
        assert_eq!(
            project_order(&["a".to_string(), "b".to_string()], &profiles),
            vec!["C:/shared", "C:/b"]
        );
    }

    #[test]
    fn names_are_validated() {
        assert!(validate_name("  ").is_err());
        assert!(validate_name(&"x".repeat(61)).is_err());
        assert_eq!(validate_name("  Backend  ").unwrap(), "Backend");
    }

    #[test]
    fn projects_must_exist_and_be_unique() {
        let dir = std::env::temp_dir();
        let existing = dir.to_string_lossy().to_string();
        let projects = validate_projects(&[existing.clone(), existing.clone()]).unwrap();
        assert_eq!(projects.len(), 1);
        assert!(validate_projects(&["Z:\\definitely\\not\\here".into()]).is_err());
        assert!(validate_projects(&[]).is_err());
    }

    #[test]
    fn store_round_trips_and_reports_corruption() {
        let dir = std::env::temp_dir().join(format!("nexus-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profiles.json");
        let _ = std::fs::remove_file(&path);

        assert!(load(&path).unwrap().is_empty());
        let profiles = vec![profile("a", &[], &["C:/a"])];
        save(&path, &profiles).unwrap();
        assert_eq!(load(&path).unwrap(), profiles);

        std::fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
