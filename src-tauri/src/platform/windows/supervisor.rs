//! Job-Object supervision + output capture for project dev servers.
//!
//! Why this exists: a dev server is a tree (`cmd` → `npm` → `node` → whatever the
//! tool spawns). Killing the PID we started leaves the rest orphaned, holding the
//! port. Windows Job Objects give one handle that owns the whole tree, so "stop"
//! means exactly "stop what we started" and nothing else.
//!
//! The process is created **suspended**, assigned to its job, then resumed. That
//! ordering is the point: a process that has already run can spawn children
//! before the assignment, and those children would escape.
//!
//! stdout/stderr go to one anonymous pipe and are read on a dedicated thread into
//! a bounded in-memory buffer — enough to answer "why did it fail?" without
//! letting a chatty server grow memory forever.

use crate::error::{AppError, AppResult};
use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::io::{BufReader, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows_sys::Win32::Foundation::{
    CloseHandle, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ResumeThread, TerminateProcess, WaitForSingleObject, CREATE_NEW_PROCESS_GROUP,
    CREATE_NO_WINDOW, CREATE_SUSPENDED, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};

/// Lines kept per project. A dev server can be extremely chatty; this is a
/// debugging window, not a log archive.
const MAX_LINES: usize = 400;
/// Projects whose output is retained after stop (least-recently-started goes first).
const MAX_LOG_OWNERS: usize = 32;
/// A line with no newline in sight must not grow without bound either.
const MAX_LINE_LEN: usize = 2_000;
const MAX_PENDING: usize = 8_192;

/// Owns a Win32 handle; closed exactly once.
struct OwnedHandle(HANDLE);

// SAFETY: a handle is an opaque kernel reference. It is never dereferenced here,
// only passed back to Win32, which is safe from any thread.
unsafe impl Send for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: handle came from a Win32 constructor and is owned by this value.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

impl OwnedHandle {
    /// Give up ownership of the raw handle without closing it — the receiver closes
    /// it exactly once. Without this, wrapping a handle that another owner (e.g. a
    /// `File`) also closes produces a double close and a dead handle.
    fn into_raw(self) -> HANDLE {
        let handle = self.0;
        std::mem::forget(self);
        handle
    }
}

struct Run {
    job: OwnedHandle,
    process: OwnedHandle,
    pid: u32,
    started: Instant,
}

pub struct ProjectRun {
    pub path: String,
    pub pid: u32,
    pub uptime_secs: u64,
}

/// Bounded rolling window of output lines. Pure so the splitting rules are tested
/// without spawning anything.
#[derive(Default)]
pub struct LogBuffer {
    lines: VecDeque<String>,
    /// Incomplete trailing line, held until its newline arrives.
    pending: String,
}

impl LogBuffer {
    pub fn ingest(&mut self, chunk: &str) {
        self.pending.push_str(&chunk.replace('\r', ""));
        while let Some(idx) = self.pending.find('\n') {
            let line: String = self.pending.drain(..=idx).collect();
            self.push_line(line.trim_end_matches('\n').to_string());
        }
        // No newline in sight: keep only the tail so a binary-spewing process
        // can't exhaust memory.
        if self.pending.len() > MAX_PENDING {
            let cut = self.pending.len() - MAX_PENDING;
            self.pending.drain(..cut);
        }
    }

    fn push_line(&mut self, mut line: String) {
        if line.len() > MAX_LINE_LEN {
            line.truncate(MAX_LINE_LEN);
            line.push('…');
        }
        self.lines.push_back(line);
        while self.lines.len() > MAX_LINES {
            self.lines.pop_front();
        }
    }

    /// Flush a trailing partial line so the UI shows the latest output of a
    /// process that prints without a final newline.
    pub fn snapshot(&self) -> Vec<String> {
        let mut out: Vec<String> = self.lines.iter().cloned().collect();
        if !self.pending.is_empty() {
            let mut tail = self.pending.clone();
            if tail.len() > MAX_LINE_LEN {
                tail.truncate(MAX_LINE_LEN);
                tail.push('…');
            }
            out.push(tail);
        }
        out
    }
}

#[derive(Default)]
struct State {
    runs: HashMap<String, Run>,
    logs: HashMap<String, Arc<Mutex<LogBuffer>>>,
    /// Start order for `logs`, oldest first — the eviction queue.
    order: VecDeque<String>,
}

#[derive(Default)]
pub struct ProjectSupervisor {
    state: Mutex<State>,
}

struct Spawned {
    process: OwnedHandle,
    thread: OwnedHandle,
    pid: u32,
    /// Read end of the child's combined stdout/stderr, if the pipe was created.
    output: Option<std::fs::File>,
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

/// Inheritable NUL device so a program that reads stdin gets EOF, not an
/// "invalid handle" error. Returned handle is closed once the child exists.
fn nul_handle() -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("NUL")
        .ok()?;
    // SAFETY: valid handle owned by `file`; marking it inheritable for the spawn.
    let ok = unsafe {
        SetHandleInformation(
            file.as_raw_handle() as HANDLE,
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        )
    };
    (ok != 0).then_some(file)
}

fn inheritable_pipe() -> AppResult<(OwnedHandle, OwnedHandle)> {
    let attrs = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 1,
    };
    let mut read: HANDLE = std::ptr::null_mut();
    let mut write: HANDLE = std::ptr::null_mut();
    // SAFETY: out-params are valid; `attrs` outlives the call.
    let ok = unsafe { CreatePipe(&mut read, &mut write, &attrs, 0) };
    if ok == 0 {
        return Err(AppError::Io("could not create an output pipe".into()));
    }
    // The child must inherit ONLY the write end; otherwise it could never see EOF.
    // SAFETY: `read` is a valid handle we own.
    unsafe {
        SetHandleInformation(read, HANDLE_FLAG_INHERIT, 0);
    }
    Ok((OwnedHandle(read), OwnedHandle(write)))
}

fn create_job() -> AppResult<OwnedHandle> {
    // SAFETY: null attributes + null name are documented as "unnamed job".
    let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if raw.is_null() {
        return Err(AppError::Io("could not create job object".into()));
    }
    let job = OwnedHandle(raw);

    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: `info` is the expected struct for this class and outlives the call.
    let ok = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        return Err(AppError::Io(
            "could not configure job object (kill-on-close)".into(),
        ));
    }
    Ok(job)
}

fn spawn_suspended(command: &str, dir: &Path) -> AppResult<Spawned> {
    // cmd /C so dev commands keep working if they use shell redirection or `&&`.
    let mut cmdline = wide(&format!("cmd.exe /C {command}"));
    let mut cwd = wide(&dir.display().to_string());

    let (read_end, write_end) = inheritable_pipe()?;
    let null = nul_handle();

    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    startup.dwFlags |= STARTF_USESTDHANDLES;
    startup.hStdOutput = write_end.0;
    startup.hStdError = write_end.0;
    startup.hStdInput = match &null {
        Some(handle) => handle.as_raw_handle() as HANDLE,
        None => std::ptr::null_mut(),
    };

    let mut process_info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: all pointers refer to live, correctly-sized buffers; the command line
    // buffer is mutable and NUL-terminated as CreateProcessW requires.
    let created = unsafe {
        CreateProcessW(
            std::ptr::null(),
            cmdline.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1, // inherit the NUL stdin + pipe write end
            CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP,
            std::ptr::null(),
            cwd.as_mut_ptr(),
            &startup,
            &mut process_info,
        )
    };
    // Parent's write end and the NUL handle must go now: the reader only sees EOF
    // once the child (and its children) have all closed their inherited copy.
    drop(write_end);
    drop(null);

    if created == 0 {
        return Err(AppError::Shell(format!(
            "could not start `{command}`: {}",
            std::io::Error::last_os_error()
        )));
    }

    // SAFETY: `into_raw` transfers the handle so `File` is the only owner and
    // closes it exactly once when the reader thread finishes.
    let output = Some(unsafe { std::fs::File::from_raw_handle(read_end.into_raw() as RawHandle) });

    Ok(Spawned {
        process: OwnedHandle(process_info.hProcess),
        thread: OwnedHandle(process_info.hThread),
        pid: process_info.dwProcessId,
        output,
    })
}

fn is_running(run: &Run) -> bool {
    // SAFETY: process handle is open for the lifetime of `run`.
    unsafe { WaitForSingleObject(run.process.0, 0) == WAIT_TIMEOUT }
}

/// Last-resort kill for a process that never joined a job.
fn force_terminate(process: &OwnedHandle) {
    // SAFETY: process handle is valid while `process` is alive.
    unsafe {
        TerminateProcess(process.0, 1);
    }
}

/// The on-disk half of a project's output. The in-memory buffer is a rolling
/// window for the UI; this file is the record that survives a restart. Rotation
/// keeps one previous file (`<name>.1.log`), so the disk cost is bounded.
pub struct ProjectLog {
    path: PathBuf,
    file: Option<std::fs::File>,
    written: u64,
}

const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl ProjectLog {
    fn open(path: PathBuf) -> std::io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        let mut written = file.metadata().map(|m| m.len()).unwrap_or(0);
        if written > 0 {
            // Make separate runs findable in one file.
            let marker = format!("\n--- started {} ---\n", now_ms());
            use std::io::Write;
            file.write_all(marker.as_bytes())?;
            written += marker.len() as u64;
        }
        Ok(Self {
            path,
            file: Some(file),
            written,
        })
    }

    fn append(&mut self, text: &str) {
        use std::io::Write;
        if self.written + text.len() as u64 > MAX_LOG_BYTES && self.rotate().is_err() {
            return; // a full disk must not kill the reader thread
        }
        if let Some(file) = self.file.as_mut() {
            if file.write_all(text.as_bytes()).is_ok() {
                self.written += text.len() as u64;
            }
        }
    }

    /// Rename the current file aside, then start a fresh one. The handle is
    /// closed first: Windows refuses to rename a file another handle has open.
    fn rotate(&mut self) -> std::io::Result<()> {
        self.file = None;
        let rotated = self.path.with_extension("1.log");
        let _ = std::fs::rename(&self.path, &rotated);
        self.file = Some(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)?,
        );
        self.written = 0;
        Ok(())
    }
}

fn read_output(file: std::fs::File, buffer: Arc<Mutex<LogBuffer>>, mut log: Option<ProjectLog>) {
    let mut reader = BufReader::new(file);
    let mut chunk = [0u8; 4096];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let text = String::from_utf8_lossy(&chunk[..n]);
                if let Ok(mut buffer) = buffer.lock() {
                    buffer.ingest(&text);
                }
                if let Some(log) = log.as_mut() {
                    log.append(&text);
                }
            }
        }
    }
}

/// A user-supplied dev command must be one runnable line: it is passed to
/// `cmd /C`, so an embedded newline would be silently ignored after the first.
pub fn validate_command(command: &str) -> AppResult<&str> {
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 {
        return Err(AppError::InvalidName(
            "dev command must be between 1 and 1024 characters".into(),
        ));
    }
    if trimmed.contains(['\n', '\r', '\0']) {
        return Err(AppError::InvalidName(
            "dev command must be a single line".into(),
        ));
    }
    Ok(trimmed)
}

impl ProjectSupervisor {
    /// Launch `command` in `dir`, owning the whole process tree. Returns the PID of
    /// the shell we started (children have their own).
    pub fn launch(
        &self,
        key: String,
        dir: &Path,
        command: &str,
        log_path: Option<PathBuf>,
    ) -> AppResult<u32> {
        let command = validate_command(command)?;
        if !dir.is_dir() {
            return Err(AppError::NotFound(format!(
                "project folder not found: {}",
                dir.display()
            )));
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| AppError::Io("supervisor lock poisoned".into()))?;

        if let Some(existing) = state.runs.get(&key) {
            if is_running(existing) {
                return Err(AppError::Busy(format!(
                    "project is already running (pid {})",
                    existing.pid
                )));
            }
            state.runs.remove(&key); // stale entry from a crashed server
        }

        let job = create_job()?;
        let spawned = spawn_suspended(command, dir)?;

        // SAFETY: both handles are valid and owned by us.
        let assigned = unsafe { AssignProcessToJobObject(job.0, spawned.process.0) };
        if assigned == 0 {
            // The process is still suspended. Closing handles does NOT terminate it,
            // so without this it would linger invisibly until reboot.
            force_terminate(&spawned.process);
            return Err(AppError::Io(format!(
                "could not put the project in a job object: {}",
                std::io::Error::last_os_error()
            )));
        }

        // SAFETY: valid primary-thread handle from CreateProcessW; resumed once.
        if unsafe { ResumeThread(spawned.thread.0) } == u32::MAX {
            force_terminate(&spawned.process);
            return Err(AppError::Io("could not resume the project process".into()));
        }

        let buffer = Arc::new(Mutex::new(LogBuffer::default()));
        // A log file is a bonus, never a launch requirement: an unwritable data
        // folder must not stop the dev server.
        let log = log_path.and_then(|path| ProjectLog::open(path).ok());
        if let Some(output) = spawned.output {
            let sink = Arc::clone(&buffer);
            // Reader dies on its own when the pipe hits EOF (process tree gone).
            let _ = std::thread::Builder::new()
                .name(format!("project-log-{}", spawned.pid))
                .spawn(move || read_output(output, sink, log));
        }

        state.logs.insert(key.clone(), buffer);
        if !state.order.contains(&key) {
            state.order.push_back(key.clone());
        }
        // Evict oldest logs that no longer belong to a running project.
        while state.order.len() > MAX_LOG_OWNERS {
            let Some(oldest) = state.order.pop_front() else {
                break;
            };
            if state.runs.contains_key(&oldest) {
                state.order.push_back(oldest);
                break;
            }
            state.logs.remove(&oldest);
        }

        state.runs.insert(
            key,
            Run {
                job,
                process: spawned.process,
                pid: spawned.pid,
                started: Instant::now(),
            },
        );
        Ok(spawned.pid)
    }

    /// Terminate the whole tree. Only processes in this job are affected. Output
    /// stays readable afterwards.
    pub fn stop(&self, key: &str) -> AppResult<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| AppError::Io("supervisor lock poisoned".into()))?;
        let Some(run) = state.runs.remove(key) else {
            return Ok(()); // already stopped — stopping twice is not an error
        };
        if !is_running(&run) {
            return Ok(());
        }
        // SAFETY: job handle is valid and owned; 1 is an arbitrary exit code.
        let ok = unsafe { TerminateJobObject(run.job.0, 1) };
        if ok == 0 {
            return Err(AppError::Shell(format!(
                "could not stop the project: {}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(())
    }

    /// Running projects, with stale entries pruned on the way out.
    pub fn list(&self) -> Vec<ProjectRun> {
        let Ok(mut state) = self.state.lock() else {
            return Vec::new();
        };
        state.runs.retain(|_, run| is_running(run));
        state
            .runs
            .iter()
            .map(|(path, run)| ProjectRun {
                path: path.clone(),
                pid: run.pid,
                uptime_secs: run.started.elapsed().as_secs(),
            })
            .collect()
    }

    /// Last `MAX_LINES` output lines for a project — including after it stopped.
    pub fn output(&self, key: &str) -> Vec<String> {
        let buffer = {
            let Ok(state) = self.state.lock() else {
                return Vec::new();
            };
            state.logs.get(key).cloned()
        };
        buffer
            .and_then(|buffer| buffer.lock().ok().map(|b| b.snapshot()))
            .unwrap_or_default()
    }

    /// App shutdown: kill every supervised tree so nothing outlives the window.
    pub fn shutdown(&self) {
        if let Ok(mut state) = self.state.lock() {
            for (_, run) in state.runs.drain() {
                // SAFETY: valid owned job handle; terminating an exited job is a no-op.
                unsafe {
                    TerminateJobObject(run.job.0, 1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_absurd_commands() {
        let sup = ProjectSupervisor::default();
        let dir = std::env::temp_dir();
        assert!(matches!(
            sup.launch("k".into(), &dir, "   ", None),
            Err(AppError::InvalidName(_))
        ));
        assert!(matches!(
            sup.launch("k".into(), &dir, &"x".repeat(2000), None),
            Err(AppError::InvalidName(_))
        ));
        assert!(validate_command("npm run dev\nmalicious").is_err());
        assert_eq!(validate_command("  npm run dev ").unwrap(), "npm run dev");
    }

    #[test]
    fn rejects_a_missing_folder() {
        let sup = ProjectSupervisor::default();
        assert!(matches!(
            sup.launch(
                "k".into(),
                Path::new(r"C:\definitely\not\here"),
                "npm run dev",
                None
            ),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn a_log_rotates_once_it_reaches_its_cap() {
        let dir = std::env::temp_dir().join(format!("nexus-project-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app-1234.log");
        let mut log = ProjectLog::open(path.clone()).unwrap();
        log.append(&"x".repeat(MAX_LOG_BYTES as usize - 8));
        assert!(path.is_file());
        log.append("more output\n");
        // The old contents moved aside; the live file started over.
        assert!(path.with_extension("1.log").is_file());
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            "more output\n".len() as u64
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stopping_a_project_that_was_never_started_is_ok() {
        assert!(ProjectSupervisor::default().stop("nope").is_ok());
    }

    #[test]
    fn log_buffer_joins_partial_lines() {
        let mut log = LogBuffer::default();
        log.ingest("ready in 3");
        log.ingest("42ms\ncompiled\n");
        assert_eq!(log.snapshot(), vec!["ready in 342ms", "compiled"]);
    }

    #[test]
    fn log_buffer_strips_carriage_returns() {
        let mut log = LogBuffer::default();
        log.ingest("one\r\ntwo\r\n");
        assert_eq!(log.snapshot(), vec!["one", "two"]);
    }

    #[test]
    fn log_buffer_is_bounded_and_drops_oldest() {
        let mut log = LogBuffer::default();
        for i in 0..(MAX_LINES + 25) {
            log.ingest(&format!("line {i}\n"));
        }
        let lines = log.snapshot();
        assert_eq!(lines.len(), MAX_LINES);
        assert_eq!(lines.first().unwrap(), "line 25");
        assert_eq!(lines.last().unwrap(), &format!("line {}", MAX_LINES + 24));
    }

    #[test]
    fn log_buffer_caps_a_line_with_no_newline() {
        let mut log = LogBuffer::default();
        log.ingest(&"x".repeat(MAX_PENDING * 2));
        assert!(log.snapshot()[0].len() <= MAX_LINE_LEN + 4);
    }
}
