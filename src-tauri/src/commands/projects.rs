//! Projects: read-only folder inspection + the native folder picker.
//!
//! Registration is persisted by the frontend (like services/sessions), so nothing
//! here writes to disk. Launching and process supervision arrive with the Job
//! Object work, not here.

use crate::error::{AppError, AppResult};
use crate::project::{self, ProjectInfo};
use serde::Serialize;
#[cfg(windows)]
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub async fn detect_project(path: String) -> AppResult<ProjectInfo> {
    // Stat + parse package files off the main thread; a network share can be slow.
    tauri::async_runtime::spawn_blocking(move || project::detect(Path::new(&path)))
        .await
        .map_err(|e| AppError::Io(format!("project detection failed: {e}")))?
}

/// Read-only git summary for a project folder. Everything comes from git's own
/// output: a folder that is not a repository reports `isRepo: false` and no
/// fields, and a missing `git` is an error, never a made-up clean tree.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGitStatus {
    pub is_repo: bool,
    /// `None` on a detached HEAD.
    pub branch: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: u32,
    pub unstaged: u32,
    pub untracked: u32,
    /// HEAD's short hash, subject and commit time, when there is a commit.
    pub last_commit: Option<GitCommit>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommit {
    pub hash: String,
    pub subject: String,
    pub committed_ms: i64,
}

impl ProjectGitStatus {
    fn not_a_repo() -> Self {
        Self {
            is_repo: false,
            branch: None,
            ahead: 0,
            behind: 0,
            staged: 0,
            unstaged: 0,
            untracked: 0,
            last_commit: None,
        }
    }
}

/// How many changed paths git's porcelain v2 output reports. Pure, so the
/// counting rules are testable without a repository on disk.
#[derive(Debug, Default, PartialEq)]
struct GitCounts {
    branch: Option<String>,
    ahead: u32,
    behind: u32,
    staged: u32,
    unstaged: u32,
    untracked: u32,
}

fn parse_git_status(text: &str) -> GitCounts {
    let mut counts = GitCounts::default();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            // `(detached)` is git's word for "no branch", not a branch name.
            counts.branch = (head != "(detached)").then(|| head.to_string());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            for part in ab.split_whitespace() {
                if let Some(n) = part.strip_prefix('+').and_then(|n| n.parse().ok()) {
                    counts.ahead = n;
                } else if let Some(n) = part.strip_prefix('-').and_then(|n| n.parse().ok()) {
                    counts.behind = n;
                }
            }
        } else if line.starts_with("1 ") || line.starts_with("2 ") || line.starts_with("u ") {
            // `XY` starts at byte 2 for every changed-entry line.
            let mut xy = line[2..].chars();
            let x = xy.next().unwrap_or('.');
            let y = xy.next().unwrap_or('.');
            if x != '.' {
                counts.staged += 1;
            }
            if y != '.' {
                counts.unstaged += 1;
            }
        } else if line.starts_with("? ") {
            counts.untracked += 1;
        }
    }
    counts
}

fn git_error(output: &std::process::Output) -> AppError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stderr
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("git failed without saying why");
    AppError::Shell(format!("git: {message}"))
}

fn git_status_blocking(dir: &Path) -> AppResult<ProjectGitStatus> {
    let dir = dir
        .to_str()
        .ok_or_else(|| AppError::InvalidName("project path is not valid UTF-8".into()))?;

    // Ask git rather than looking for `.git`: a project folder that sits inside
    // a larger repository is still a working tree, and a worktree/submodule has
    // `.git` as a file. Anything other than "not a repository" is a real error
    // (git missing, dubious ownership) and must be shown, not hidden.
    let probe = super::hidden_command("git")
        .args(["-C", dir, "rev-parse", "--is-inside-work-tree"])
        .output()
        .map_err(|e| AppError::Shell(format!("could not run git: {e}")))?;
    if !probe.status.success() {
        let stderr = String::from_utf8_lossy(&probe.stderr).to_lowercase();
        return if stderr.contains("not a git repository") {
            Ok(ProjectGitStatus::not_a_repo())
        } else {
            Err(git_error(&probe))
        };
    }
    if String::from_utf8_lossy(&probe.stdout).trim() != "true" {
        // A bare repository has no working tree to describe.
        return Ok(ProjectGitStatus::not_a_repo());
    }

    let status = super::hidden_command("git")
        .args([
            "-C",
            dir,
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
        ])
        .output()
        .map_err(|e| AppError::Shell(format!("could not run git: {e}")))?;
    if !status.status.success() {
        return Err(git_error(&status));
    }
    let counts = parse_git_status(&String::from_utf8_lossy(&status.stdout));

    // A repository with no commits yet has no HEAD; that is a valid state, so a
    // failed `log` simply means "no last commit" instead of an error.
    let last_commit = super::hidden_command("git")
        .args(["-C", dir, "log", "-1", "--format=%h%x1f%s%x1f%ct"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let mut fields = text.split('\u{1f}');
            let hash = fields.next()?.to_string();
            let subject = fields.next()?.to_string();
            let secs: i64 = fields.next()?.trim().parse().ok()?;
            Some(GitCommit {
                hash,
                subject,
                committed_ms: secs * 1000,
            })
        });

    Ok(ProjectGitStatus {
        is_repo: true,
        branch: counts.branch,
        ahead: counts.ahead,
        behind: counts.behind,
        staged: counts.staged,
        unstaged: counts.unstaged,
        untracked: counts.untracked,
        last_commit,
    })
}

#[tauri::command]
pub async fn git_status(path: String) -> AppResult<ProjectGitStatus> {
    tauri::async_runtime::spawn_blocking(move || git_status_blocking(Path::new(&path)))
        .await
        .map_err(|e| AppError::Shell(format!("git task failed: {e}")))?
}

/// Open the local dev server in the default browser. The URL is built here from
/// a port — the frontend never supplies an arbitrary URL.
#[tauri::command]
pub async fn open_project_url(port: u16) -> AppResult<()> {
    if port == 0 {
        return Err(AppError::InvalidName("invalid port".into()));
    }
    let url = format!("http://127.0.0.1:{port}");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| AppError::Shell(format!("could not open the browser: {e}")))
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map(|_| ())
            .map_err(|e| AppError::Shell(format!("could not open the browser: {e}")))
    }
}

/// Editors this app can open a folder in, in default-preference order.
fn editors() -> &'static [(&'static str, &'static [&'static str])] {
    &[
        ("vscode", &["code.cmd", "code.exe", "code"]),
        ("cursor", &["cursor.cmd", "cursor.exe", "cursor"]),
        ("qoder", &["qoder.cmd", "qoder.exe", "qoder"]),
    ]
}

/// Well-known GUI executables, tried before the PATH shims. The shims are
/// console scripts (`code.cmd`); spawning them through `cmd` is fragile, and
/// some installs (Cursor, Qoder) never add a shim to PATH at all.
#[cfg(windows)]
fn installed_gui(editor: &str) -> Option<PathBuf> {
    let relative: &[&str] = match editor {
        "vscode" => &[
            "Programs/Microsoft VS Code/Code.exe",
            "Microsoft VS Code/Code.exe",
        ],
        "cursor" => &[
            "Programs/cursor/Cursor.exe",
            "Programs/Cursor/Cursor.exe",
            "Cursor/Cursor.exe",
        ],
        "qoder" => &["Programs/Qoder/Qoder.exe", "Qoder/Qoder.exe"],
        _ => &[],
    };
    let roots = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"];
    roots.iter().find_map(|var| {
        let root = std::env::var_os(var)?;
        relative.iter().find_map(|rel| {
            let candidate = PathBuf::from(&root).join(rel);
            candidate.is_file().then_some(candidate)
        })
    })
}

#[cfg(not(windows))]
fn installed_gui(_editor: &str) -> Option<PathBuf> {
    None
}

/// Launch `exe` with the folder as its argument. `.cmd`/`.bat` shims need
/// `cmd`, and the whole command is passed as one pre-quoted string: `cmd /C`
/// re-parses its own line and a naive `arg()` pair makes it eat the quotes.
fn spawn_editor(exe: &Path, dir: &Path) -> AppResult<std::process::Child> {
    let is_script = exe
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    let mut cmd = if is_script {
        let mut cmd = std::process::Command::new("cmd.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(format!("\"\"{}\" \"{}\"\"", exe.display(), dir.display()));
        }
        #[cfg(not(windows))]
        {
            cmd.args(["/C", &exe.to_string_lossy(), &dir.to_string_lossy()]);
        }
        cmd
    } else {
        let mut cmd = std::process::Command::new(exe);
        cmd.arg(dir);
        cmd
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| AppError::Shell(format!("could not open the editor: {e}")))
}

/// Spawn an editor window for `path` and hand back the child, so a caller that
/// needs to close the window later (a profile stop) owns the exact process it
/// started instead of guessing from a PID on the machine.
pub(crate) fn launch_editor(path: &str, editor: Option<&str>) -> AppResult<std::process::Child> {
    let dir = Path::new(path);
    if !dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "project folder not found: {path}"
        )));
    }
    if let Some(id) = editor {
        if !editors().iter().any(|(known, _)| *known == id) {
            return Err(AppError::InvalidName(format!("unknown editor: {id}")));
        }
    }
    let wanted: Vec<&str> = match editor {
        Some(id) => vec![id],
        None => editors().iter().map(|(id, _)| *id).collect(),
    };

    // Prefer a real GUI executable; fall back to whatever shim is on PATH.
    let mut exe = None;
    for id in &wanted {
        if let Some(gui) = installed_gui(id) {
            exe = Some(gui);
            break;
        }
    }
    if exe.is_none() {
        let names: Vec<&str> = wanted
            .iter()
            .flat_map(|id| {
                editors()
                    .iter()
                    .find(|(known, _)| known == id)
                    .map(|(_, names)| names.iter().copied())
                    .unwrap_or_default()
            })
            .collect();
        exe = super::on_path(&names);
    }
    let exe = exe.ok_or_else(|| {
        AppError::NotFound("no supported editor found (VS Code, Cursor, or Qoder)".into())
    })?;
    spawn_editor(&exe, dir)
}

/// Open a project folder in an installed editor (VS Code, Cursor, Qoder).
/// `editor` is an optional id; only known ids are accepted and the path must be
/// a real directory. Nothing is interpolated into a shell script. Returns the
/// spawned process id.
#[tauri::command]
pub async fn open_project_in_editor(path: String, editor: Option<String>) -> AppResult<u32> {
    launch_editor(&path, editor.as_deref()).map(|child| child.id())
}

/// Spawn the project's own `cmd.exe` window and hand back the child so the
/// owner (a profile stop) can close exactly this window later.
pub(crate) fn launch_terminal(path: &str) -> AppResult<std::process::Child> {
    let dir = Path::new(path);
    if !dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "project folder not found: {path}"
        )));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        let mut cmd = std::process::Command::new("cmd.exe");
        // One pre-quoted line: cmd re-parses its own syntax, so the path must be
        // quoted by us and never handed to shell interpolation.
        cmd.raw_arg(format!("/K cd /d \"{}\"", dir.display()))
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map_err(|e| AppError::Shell(format!("could not open a console: {e}")))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(AppError::Unsupported(
            "opening an external terminal is only wired up on Windows.".into(),
        ))
    }
}

/// Open the folder in its own console window — a real `cmd.exe` window the user
/// owns, not the in-app terminal. `CREATE_NEW_CONSOLE` is deliberate: the GUI is
/// a windowless process, so without it the shell would inherit no console and
/// vanish.
#[tauri::command]
pub async fn open_project_in_terminal(path: String) -> AppResult<u32> {
    launch_terminal(&path).map(|child| child.id())
}

/// Native folder picker. `Ok(None)` means the user cancelled — not an error.
#[tauri::command]
pub async fn pick_project_folder(app: AppHandle) -> AppResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Select a project folder")
            .blocking_pick_folder();
        picked
            .and_then(|file| file.into_path().ok())
            .map(|path: PathBuf| project::display_path(&path))
    })
    .await
    .map_err(|e| AppError::Shell(format!("folder picker failed: {e}")))
}

/// The UI always echoes the command back, so "a command was supplied" is not an
/// override. Only a command that differs from the detected one is.
#[cfg(windows)]
fn command_overrides(command: Option<&str>, detected: Option<&str>) -> bool {
    match (command, detected) {
        (Some(custom), Some(detected)) => custom != detected,
        (Some(_), None) => true,
        _ => false,
    }
}

/// Does `pid` have any of `ancestors` in its parent chain? Bounded so a corrupt
/// parent map can never loop forever. Pure, so it is testable without processes.
#[cfg(windows)]
fn has_ancestor(mut pid: u32, ancestors: &[u32], parents: &HashMap<u32, u32>) -> bool {
    for _ in 0..64 {
        match parents.get(&pid) {
            Some(&parent) if parent > 1 => {
                if ancestors.contains(&parent) {
                    return true;
                }
                pid = parent;
            }
            _ => return false,
        }
    }
    false
}

/// Pids of our own runs of *this* project only. Every other supervised run is a
/// different project, whose listener is a genuine port conflict.
#[cfg(windows)]
fn own_roots(path: &str, runs: &[(String, u32)]) -> Vec<u32> {
    runs.iter()
        .filter(|(run_path, _)| run_path.eq_ignore_ascii_case(path))
        .map(|(_, pid)| *pid)
        .collect()
}

/// The roots plus every running descendant — a supervised shell's children own
/// the sockets, so checking only the parent pid would report our own dev server
/// as a foreign conflict.
#[cfg(windows)]
fn with_descendants(roots: &[u32], parents: &HashMap<u32, u32>) -> Vec<u32> {
    roots
        .iter()
        .copied()
        .chain(
            parents
                .keys()
                .copied()
                .filter(|pid| has_ancestor(*pid, roots, parents)),
        )
        .collect()
}

/// The port a supervised run actually listens on, if any. Exact pid first, then
/// a descendant (`cmd.exe /C php -S` → the php.exe child owns the socket).
#[cfg(windows)]
fn listener_port_for(
    root: u32,
    listeners: &[crate::platform::PortInfo],
    parents: &HashMap<u32, u32>,
) -> Option<u16> {
    listeners
        .iter()
        .find(|row| row.pid == root)
        .or_else(|| {
            listeners
                .iter()
                .find(|row| has_ancestor(row.pid, &[root], parents))
        })
        .map(|row| row.port)
}

/// The first listener on `port` that isn't one of our own supervised runs. Pure
/// over the socket rows so the rule is testable without a live port.
#[cfg(windows)]
fn conflicting_listener(
    port: u16,
    listeners: &[crate::platform::PortInfo],
    own_pids: &[u32],
) -> Option<(String, u32)> {
    listeners
        .iter()
        .find(|row| {
            row.port == port && row.pid != std::process::id() && !own_pids.contains(&row.pid)
        })
        .map(|row| (row.command.clone(), row.pid))
}

/// First free TCP port at or after `start`, scanning a bounded range. Pure over
/// the listener rows so it is testable without binding anything.
#[cfg(windows)]
fn next_free_port(start: u16, listeners: &[crate::platform::PortInfo]) -> Option<u16> {
    (start..=start.saturating_add(100))
        .filter(|port| *port > 0)
        .find(|port| listeners.iter().all(|row| row.port != *port))
}

/// Rewrite an explicit port in a dev command: `host:PORT`, `:PORT`,
/// `--port PORT`, `--port=PORT`, `-p PORT`. Returns `None` when the command names
/// no explicit port — there is nothing safe to rewrite, so the caller refuses
/// instead of guessing at framework-specific flags.
#[cfg(windows)]
fn with_port(command: &str, old: u16, new: u16) -> Option<String> {
    let old_s = old.to_string();
    let new_s = new.to_string();
    let tokens: Vec<String> = command.split_whitespace().map(str::to_string).collect();
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut changed = false;
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        if token == "--port" || token == "-p" {
            out.push(token.clone());
            if tokens.get(i + 1).is_some_and(|next| next == &old_s) {
                out.push(new_s.clone());
                changed = true;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(rest) = token.strip_prefix("--port=") {
            if rest == old_s {
                out.push(format!("--port={new_s}"));
                changed = true;
                i += 1;
                continue;
            }
        }
        if let Some(idx) = token.rfind(&format!(":{old_s}")) {
            let after = &token[idx + 1 + old_s.len()..];
            let digit_follows = after.starts_with(|c: char| c.is_ascii_digit());
            if !digit_follows {
                out.push(format!("{}:{new_s}{after}", &token[..idx]));
                changed = true;
                i += 1;
                continue;
            }
        }
        out.push(token.clone());
        i += 1;
    }
    changed.then(|| out.join(" "))
}

/// One foreign listener squatting on a port a managed service wants.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortConflictDto {
    pub port: u16,
    pub name: String,
    pub pid: u32,
}

/// For each requested port, the first listener that is neither this process nor
/// one of `own_pids` (the supervised runs the app started). One query for all
/// ports keeps the Dashboard to a single IPC call.
#[tauri::command]
pub async fn check_port_conflicts(
    ports: Vec<u16>,
    own_pids: Vec<u32>,
) -> Result<Vec<PortConflictDto>, AppError> {
    #[cfg(windows)]
    {
        let listeners = crate::platform::windows::ports::list(true).unwrap_or_default();
        let mut conflicts = Vec::new();
        for port in ports {
            if let Some((name, pid)) = conflicting_listener(port, &listeners, &own_pids) {
                conflicts.push(PortConflictDto { port, name, pid });
            }
        }
        Ok(conflicts)
    }
    #[cfg(not(windows))]
    {
        let _ = (ports, own_pids);
        Ok(Vec::new())
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRunDto {
    pub path: String,
    pub pid: u32,
    pub uptime_secs: u64,
    /// The port this run's process tree actually listens on — not the port the
    /// folder inspection merely predicted.
    pub port: Option<u16>,
}

/// Start a project's dev command inside a Job Object. Without an explicit
/// override the command is re-derived in Rust from the folder; an override is
/// whatever the user typed and is validated as a single line. Either way the
/// whole process tree belongs to the job.
#[cfg(windows)]
#[tauri::command]
pub async fn launch_project(
    app: AppHandle,
    path: String,
    command: Option<String>,
) -> AppResult<u32> {
    tauri::async_runtime::spawn_blocking(move || {
        let folder = crate::project::display_path(Path::new(&path));
        let info = project::detect(Path::new(&path))?;
        let overridden = command_overrides(command.as_deref(), info.dev_command.as_deref());
        let mut command = match command {
            Some(custom) => {
                crate::platform::windows::supervisor::validate_command(&custom)?.to_string()
            }
            // Not an error the UI should guess around: no command means we cannot
            // start this project, and saying so beats starting something arbitrary.
            None => info.dev_command.clone().ok_or_else(|| {
                AppError::NotFound("no dev command detected for this project".into())
            })?,
        };

        // A port already taken makes the dev server die inside its own output
        // where the user finds it later. Detect that up front and move the run
        // to the next free port when the command names an explicit one (the
        // usual case: `php -S host:8000`, `--port 3000`). Only the *detected*
        // command implies the detected port — a user override may legitimately
        // run somewhere else, so no rewrite is guessed there.
        let mut moved_from: Option<(u16, u16)> = None;
        if !overridden {
            if let Some(port) = info.port {
                let supervisor =
                    app.state::<crate::platform::windows::supervisor::ProjectSupervisor>();
                // Only this project's own run may be ignored. Another
                // supervised project holding the port is a *real* conflict: two
                // checkouts that both declare 8000 must not both be launched at
                // 8000, where the second dies on bind and looks "started".
                let runs: Vec<(String, u32)> = supervisor
                    .list()
                    .into_iter()
                    .map(|run| (run.path, run.pid))
                    .collect();
                let roots = own_roots(&folder, &runs);
                let parents = crate::platform::windows::processes::parent_map();
                let own = with_descendants(&roots, &parents);
                let listeners = crate::platform::windows::ports::list(true).unwrap_or_default();
                if let Some((name, pid)) = conflicting_listener(port, &listeners, &own) {
                    let who = if name.is_empty() {
                        format!("pid {pid}")
                    } else {
                        format!("{name} (pid {pid})")
                    };
                    match next_free_port(port.saturating_add(1), &listeners)
                        .and_then(|next| with_port(&command, port, next).map(|cmd| (next, cmd)))
                    {
                        Some((next, rewritten)) => {
                            command = rewritten;
                            moved_from = Some((port, next));
                        }
                        None => {
                            return Err(AppError::Busy(format!(
                                "port {port} is already in use by {who} and the dev command has \
                                 no explicit port to move — stop it on the Ports tab, or set a \
                                 different dev command for this project"
                            )));
                        }
                    }
                }
            }
        }

        // The full log lives beside the app's own data, so a failure can still be
        // read after a restart. Failing to create it never blocks the launch.
        let log_path = crate::commands::project_logs::log_path(&app, &folder).ok();
        let pid = app
            .state::<crate::platform::windows::supervisor::ProjectSupervisor>()
            .launch(folder.clone(), Path::new(&folder), &command, log_path)?;
        let detail = match moved_from {
            Some((old, new)) => format!("{folder} — pid {pid} (port {old} busy → {new})"),
            None => format!("{folder} — pid {pid}"),
        };
        crate::commands::activity::record(
            &app,
            crate::commands::activity::Category::Project,
            "Project started",
            &detail,
        );
        Ok(pid)
    })
    .await
    .map_err(|e| AppError::Shell(format!("launch task failed: {e}")))?
}

/// Wait until a supervised process tree holds a listening socket, and report
/// which port it got. Launching a dev server is asynchronous — binding happens
/// a moment after the process starts — so a caller that wants the *real* port
/// (or that must not start the next project on the same port) has to wait for
/// it instead of guessing.
#[cfg(windows)]
pub fn wait_for_listener(pid: u32, timeout: std::time::Duration) -> Option<u16> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let listeners = crate::platform::windows::ports::list(true).unwrap_or_default();
        let parents = crate::platform::windows::processes::parent_map();
        if let Some(port) = listener_port_for(pid, &listeners, &parents) {
            return Some(port);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

#[cfg(windows)]
#[tauri::command]
pub async fn stop_project(app: AppHandle, path: String) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<crate::platform::windows::supervisor::ProjectSupervisor>()
            .stop(&path)?;
        crate::commands::activity::record(
            &app,
            crate::commands::activity::Category::Project,
            "Project stopped",
            &path,
        );
        Ok(())
    })
    .await
    .map_err(|e| AppError::Shell(format!("stop task failed: {e}")))?
}

#[cfg(windows)]
#[tauri::command]
pub async fn list_project_runs(app: AppHandle) -> AppResult<Vec<ProjectRunDto>> {
    tauri::async_runtime::spawn_blocking(move || {
        let runs = app
            .state::<crate::platform::windows::supervisor::ProjectSupervisor>()
            .list();
        // Attribute real listeners to each run's process tree so the card can
        // show the port that is actually open (or none, when the server failed
        // to bind).
        let listeners = crate::platform::windows::ports::list(true).unwrap_or_default();
        let parents = crate::platform::windows::processes::parent_map();
        Ok(runs
            .into_iter()
            .map(|run| ProjectRunDto {
                port: listener_port_for(run.pid, &listeners, &parents),
                path: run.path,
                pid: run.pid,
                uptime_secs: run.uptime_secs,
            })
            .collect())
    })
    .await
    .map_err(|e| AppError::Shell(format!("run list task failed: {e}")))?
}

#[cfg(windows)]
#[tauri::command]
pub async fn project_output(app: AppHandle, path: String) -> AppResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(app
            .state::<crate::platform::windows::supervisor::ProjectSupervisor>()
            .output(&path))
    })
    .await
    .map_err(|e| AppError::Shell(format!("output task failed: {e}")))?
}

/// macOS supervision is not implemented yet; the command surface is identical so
/// the Projects page doesn't grow platform branches.
#[cfg(not(windows))]
#[tauri::command]
pub async fn launch_project(
    _app: AppHandle,
    _path: String,
    _command: Option<String>,
) -> AppResult<u32> {
    Err(AppError::NotFound(
        "project supervision is not available on this platform yet".into(),
    ))
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn stop_project(_app: AppHandle, _path: String) -> AppResult<()> {
    Err(AppError::NotFound(
        "project supervision is not available on this platform yet".into(),
    ))
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn list_project_runs(_app: AppHandle) -> AppResult<Vec<serde_json::Value>> {
    Ok(Vec::new())
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn project_output(_app: AppHandle, _path: String) -> AppResult<Vec<String>> {
    Ok(Vec::new())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::platform::PortInfo;

    fn listener(pid: u32, port: u16, command: &str) -> PortInfo {
        PortInfo {
            pid,
            command: command.into(),
            user: String::new(),
            port,
            proto: "TCP".into(),
            address: None,
            cpu: None,
            memory_bytes: None,
        }
    }

    #[test]
    fn finds_a_foreign_listener_on_the_port() {
        let rows = vec![listener(10, 5173, "node"), listener(11, 3000, "other")];
        assert_eq!(
            conflicting_listener(5173, &rows, &[]),
            Some(("node".to_string(), 10))
        );
    }

    #[test]
    fn ignores_our_own_supervised_runs() {
        let rows = vec![listener(10, 5173, "node")];
        assert_eq!(conflicting_listener(5173, &rows, &[10]), None);
    }

    #[test]
    fn another_projects_run_is_a_real_conflict() {
        // Two Laravel checkouts that both declare 8000: the second launch must
        // see the first one's listener, not ignore it just because we started it.
        let runs = vec![
            ("C:\\work\\app-one".to_string(), 10u32),
            ("C:\\work\\app-two".to_string(), 11u32),
        ];
        let own = own_roots("C:\\work\\app-two", &runs);
        assert_eq!(own, vec![11]);
        let rows = vec![listener(10, 8000, "php")];
        assert_eq!(
            conflicting_listener(8000, &rows, &own),
            Some(("php".to_string(), 10))
        );
        // Relaunching the same project ignores its own listener.
        let rows = vec![listener(11, 8000, "php")];
        assert_eq!(conflicting_listener(8000, &rows, &own), None);
    }

    #[test]
    fn a_free_port_is_not_a_conflict() {
        let rows = vec![listener(10, 3000, "node")];
        assert_eq!(conflicting_listener(5173, &rows, &[]), None);
    }

    /// Real-machine proof for the "open in IDE" button: resolve VS Code and
    /// actually start it. Opens a window on this machine — ignored in CI.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn opens_a_real_editor() {
        let exe = installed_gui("vscode").expect("VS Code must resolve from LOCALAPPDATA");
        println!("resolved {}", exe.display());
        let child = spawn_editor(&exe, &std::env::temp_dir()).expect("editor must start");
        // Leaving the window open is the point of this test; the handle is what
        // a caller keeps when it needs to close that window later.
        std::mem::forget(child);
    }

    /// Real-machine proof: this project is a git repository, so the summary must
    /// come back as a repo with real git data (not an invented clean tree).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn reads_a_real_repositorys_status() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let status = git_status_blocking(root).expect("git must answer");
        println!("{status:?}");
        assert!(status.is_repo);
        assert!(status.branch.is_some() || status.last_commit.is_some());
    }

    #[test]
    fn porcelain_v2_counts_changes_and_branch_tracking() {
        let text = "\
# branch.oid abc123
# branch.head main
# branch.upstream origin/main
# branch.ab +2 -3
1 .M N... 100644 100644 100644 aaa bbb src/a.ts
1 M. N... 100644 100644 100644 aaa bbb src/b.ts
2 R. N... 100644 100644 100644 aaa bbb src/c.ts\tsrc/d.ts
1 MM N... 100644 100644 100644 aaa bbb src/e.ts
? new.txt
! ignored.txt
";
        let counts = parse_git_status(text);
        assert_eq!(counts.branch.as_deref(), Some("main"));
        assert_eq!((counts.ahead, counts.behind), (2, 3));
        // staged: b (M.), c (R.), e (M); unstaged: a (.M), e (M).
        assert_eq!(counts.staged, 3);
        assert_eq!(counts.unstaged, 2);
        assert_eq!(counts.untracked, 1);
    }

    #[test]
    fn a_detached_head_has_no_branch_name() {
        let text = "# branch.head (detached)\n# branch.ab +0 -0\n";
        assert_eq!(parse_git_status(text).branch, None);
    }

    #[test]
    fn rewrites_explicit_ports_only() {
        assert_eq!(
            with_port("php -S 127.0.0.1:8000", 8000, 8001).as_deref(),
            Some("php -S 127.0.0.1:8001")
        );
        assert_eq!(
            with_port("php artisan serve --port=8000", 8000, 8001).as_deref(),
            Some("php artisan serve --port=8001")
        );
        assert_eq!(
            with_port("npm run dev -- --port 3000", 3000, 3001).as_deref(),
            Some("npm run dev -- --port 3001")
        );
        assert_eq!(
            with_port("vite -p 5173", 5173, 5174).as_deref(),
            Some("vite -p 5174")
        );
        // Nothing to rewrite → the caller must ask instead of guessing.
        assert_eq!(with_port("npm run dev", 3000, 3001), None);
        // A longer port that merely starts with the old one is not touched.
        assert_eq!(with_port("php -S 127.0.0.1:80000", 8000, 8001), None);
    }

    #[test]
    fn picks_the_next_port_nobody_listens_on() {
        let rows = vec![listener(1, 8000, "php"), listener(2, 8001, "node")];
        assert_eq!(next_free_port(8000, &rows), Some(8002));
        assert_eq!(next_free_port(8001, &rows), Some(8002));
    }

    #[test]
    fn echoed_command_is_not_an_override() {
        // Regression: the Start button sends the detected command back, which
        // used to mark it "overridden" and skip the port-conflict check.
        assert!(!command_overrides(
            Some("php -S 127.0.0.1:8000"),
            Some("php -S 127.0.0.1:8000")
        ));
        assert!(command_overrides(
            Some("php -S 127.0.0.1:9000"),
            Some("php -S 127.0.0.1:8000")
        ));
        assert!(!command_overrides(None, Some("php -S 127.0.0.1:8000")));
        assert!(command_overrides(Some("node server.js"), None));
    }

    #[test]
    fn descendants_follow_the_parent_chain() {
        let parents = HashMap::from([(10, 4), (11, 10), (12, 11), (20, 1)]);
        assert!(has_ancestor(12, &[4], &parents));
        assert!(has_ancestor(11, &[4], &parents));
        assert!(!has_ancestor(20, &[4], &parents));
        // A cycle must terminate instead of looping.
        let cyclic = HashMap::from([(1, 2), (2, 1)]);
        assert!(!has_ancestor(1, &[9], &cyclic));

        let all = with_descendants(&[4], &parents);
        for pid in [4, 10, 11, 12] {
            assert!(all.contains(&pid), "missing {pid}");
        }
        assert!(!all.contains(&20));
    }

    #[test]
    fn attributes_a_child_listener_to_its_run() {
        let parents = HashMap::from([(11, 4)]);
        let rows = vec![listener(11, 8000, "php")];
        assert_eq!(listener_port_for(4, &rows, &parents), Some(8000));
        // No listener anywhere in the tree → no port claimed.
        assert_eq!(listener_port_for(99, &rows, &parents), None);
    }
}
