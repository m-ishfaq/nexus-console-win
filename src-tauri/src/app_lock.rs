//! App lock — an optional password gate in front of destructive actions.
//!
//! Threat model, stated honestly: this is a **convenience gate**, not disk
//! encryption. It stops someone using an already-open Nexus window from
//! uninstalling software, editing PATH/hosts, deleting vault entries or running
//! destructive SQL while you are away. It does **not** protect the data against
//! anyone with access to your Windows account or the app-data folder — those
//! files remain readable, and the lock file can be removed. That is why the
//! Settings copy says so instead of implying more.
//!
//! Storage: `app-lock.json` in the app data folder records the chosen method.
//! A password lock holds only an Argon2id verifier (salt + hash), never the
//! password. A Windows Hello lock holds no secret at all — the OS owns the PIN /
//! biometric data and only returns a yes/no result. A missing file means the
//! lock is off. A corrupt file fails OPEN (the app stays usable) and is reported
//! as `corrupted` so Settings can offer to set it again; failing closed would
//! brick every destructive action on a disk error while adding no real
//! protection.
//!
//! Every guarded command calls [`guard`] in Rust, so the frontend cannot skip
//! the check. The frontend only supplies the password a user types, or asks the
//! OS to run the Hello prompt.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::Argon2;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::error::{AppError, AppResult};
use crate::platform::{hello_availability, hello_verify, HelloOutcome};

const FILE: &str = "app-lock.json";
const VERSION: u32 = 1;
const SALT_LEN: usize = 16;
const HASH_LEN: usize = 32;
const MIN_PASSWORD: usize = 8;
const MAX_PASSWORD: usize = 128;
const MAX_FAILURES: u32 = 5;
const FAILURE_COOLDOWN: Duration = Duration::from_secs(30);
/// A "once" unlock is consumed by the next guarded action. The short window
/// lets the frontend retry the command it just had refused.
const SINGLE_USE_WINDOW: Duration = Duration::from_secs(120);

// --- protected-action registry ---------------------------------------------
//
// This is the app-wide answer to "what is dangerous". Keeping the ids here (and
// using the constants at every guard call) means the Settings page lists exactly
// what is enforced, instead of two lists drifting apart.

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectedAction {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

pub const END_PROCESS: &str = "end_process";
pub const KILL_PROCESS: &str = "kill_process";
pub const STOP_SERVICE: &str = "stop_service";
pub const RESTART_SERVICE: &str = "restart_service";
pub const ELEVATED_SERVICE_ACTION: &str = "elevated_service_action";
pub const UPGRADE_PACKAGE: &str = "upgrade_package";
pub const UPGRADE_ALL_PACKAGES: &str = "upgrade_all_packages";
pub const UNINSTALL_PACKAGE: &str = "uninstall_package";
pub const DELETE_PROFILE: &str = "delete_profile";
pub const RESTORE_CONFIG: &str = "restore_config";
pub const SAVE_HOSTS: &str = "save_hosts";
pub const SET_ENV: &str = "set_env";
pub const DELETE_ENV: &str = "delete_env";
pub const SET_PATH: &str = "set_path";
pub const TOGGLE_STARTUP: &str = "toggle_startup";
pub const DOCTOR_FIX: &str = "doctor_fix";
pub const VSCODE_CLEANUP: &str = "vscode_cleanup";
pub const VSCODE_VACUUM: &str = "vscode_vacuum";
pub const TEMP_CLEAN: &str = "temp_clean";
pub const FILE_DELETE: &str = "file_delete";
pub const CLEAR_ACTIVITY: &str = "clear_activity";
pub const DELETE_CHAT: &str = "delete_chat";
pub const DELETE_LIVE_CHAT: &str = "delete_live_chat";
pub const SET_CHAT_RETENTION: &str = "set_chat_retention";
pub const DELETE_CREDENTIAL: &str = "delete_credential";
pub const DELETE_CREDENTIALS: &str = "delete_credentials";
pub const REVEAL_CREDENTIAL: &str = "reveal_credential";
pub const EXPORT_CREDENTIALS: &str = "export_credentials";
pub const IMPORT_CREDENTIALS: &str = "import_credentials";
pub const DESTRUCTIVE_SQL: &str = "destructive_sql";
pub const IMPORT_DATABASE: &str = "import_database";
pub const DELETE_DB_CONNECTION: &str = "delete_db_connection";
pub const STOP_CONTAINER: &str = "stop_container";
pub const TERMINATE_DISTRO: &str = "terminate_distro";
pub const SHUTDOWN_WSL: &str = "shutdown_wsl";

pub const PROTECTED: &[ProtectedAction] = &[
    ProtectedAction {
        id: END_PROCESS,
        label: "End a process",
        group: "Processes",
    },
    ProtectedAction {
        id: KILL_PROCESS,
        label: "Kill a process by port",
        group: "Processes",
    },
    ProtectedAction {
        id: STOP_SERVICE,
        label: "Stop a service",
        group: "Services",
    },
    ProtectedAction {
        id: RESTART_SERVICE,
        label: "Restart a service",
        group: "Services",
    },
    ProtectedAction {
        id: ELEVATED_SERVICE_ACTION,
        label: "Run a service action as administrator",
        group: "Services",
    },
    ProtectedAction {
        id: UPGRADE_PACKAGE,
        label: "Upgrade a package",
        group: "Packages",
    },
    ProtectedAction {
        id: UPGRADE_ALL_PACKAGES,
        label: "Upgrade all packages",
        group: "Packages",
    },
    ProtectedAction {
        id: UNINSTALL_PACKAGE,
        label: "Uninstall a package",
        group: "Packages",
    },
    ProtectedAction {
        id: DELETE_PROFILE,
        label: "Delete a startup profile",
        group: "Projects & configuration",
    },
    ProtectedAction {
        id: RESTORE_CONFIG,
        label: "Restore configuration",
        group: "Projects & configuration",
    },
    ProtectedAction {
        id: SAVE_HOSTS,
        label: "Edit the hosts file",
        group: "System",
    },
    ProtectedAction {
        id: SET_ENV,
        label: "Set an environment variable",
        group: "System",
    },
    ProtectedAction {
        id: DELETE_ENV,
        label: "Delete an environment variable",
        group: "System",
    },
    ProtectedAction {
        id: SET_PATH,
        label: "Change PATH",
        group: "System",
    },
    ProtectedAction {
        id: TOGGLE_STARTUP,
        label: "Enable or disable a startup program",
        group: "System",
    },
    ProtectedAction {
        id: DOCTOR_FIX,
        label: "Run a Doctor fix",
        group: "Cleanup & history",
    },
    ProtectedAction {
        id: VSCODE_CLEANUP,
        label: "Clean up VS Code caches",
        group: "Cleanup & history",
    },
    ProtectedAction {
        id: VSCODE_VACUUM,
        label: "Compact VS Code databases",
        group: "Cleanup & history",
    },
    ProtectedAction {
        id: TEMP_CLEAN,
        label: "Delete temporary files",
        group: "Cleanup & history",
    },
    ProtectedAction {
        id: FILE_DELETE,
        label: "Move a file to the Recycle Bin",
        group: "Cleanup & history",
    },
    ProtectedAction {
        id: CLEAR_ACTIVITY,
        label: "Clear the activity log",
        group: "Cleanup & history",
    },
    ProtectedAction {
        id: DELETE_CHAT,
        label: "Delete archived chats",
        group: "AI chats",
    },
    ProtectedAction {
        id: DELETE_LIVE_CHAT,
        label: "Delete live chats",
        group: "AI chats",
    },
    ProtectedAction {
        id: SET_CHAT_RETENTION,
        label: "Change chat retention",
        group: "AI chats",
    },
    ProtectedAction {
        id: DELETE_CREDENTIAL,
        label: "Delete a vault entry",
        group: "Vault",
    },
    ProtectedAction {
        id: DELETE_CREDENTIALS,
        label: "Delete vault entries",
        group: "Vault",
    },
    ProtectedAction {
        id: REVEAL_CREDENTIAL,
        label: "Reveal a password",
        group: "Vault",
    },
    ProtectedAction {
        id: EXPORT_CREDENTIALS,
        label: "Export the vault",
        group: "Vault",
    },
    ProtectedAction {
        id: IMPORT_CREDENTIALS,
        label: "Import into the vault",
        group: "Vault",
    },
    ProtectedAction {
        id: DESTRUCTIVE_SQL,
        label: "Run destructive SQL",
        group: "Databases",
    },
    ProtectedAction {
        id: IMPORT_DATABASE,
        label: "Import into a database",
        group: "Databases",
    },
    ProtectedAction {
        id: DELETE_DB_CONNECTION,
        label: "Delete a saved database connection",
        group: "Databases",
    },
    ProtectedAction {
        id: STOP_CONTAINER,
        label: "Stop a container",
        group: "Containers & WSL",
    },
    ProtectedAction {
        id: TERMINATE_DISTRO,
        label: "Terminate a WSL distro",
        group: "Containers & WSL",
    },
    ProtectedAction {
        id: SHUTDOWN_WSL,
        label: "Shut down WSL",
        group: "Containers & WSL",
    },
];

fn action_label(id: &str) -> Option<&'static str> {
    PROTECTED.iter().find(|a| a.id == id).map(|a| a.label)
}

// --- public DTOs ------------------------------------------------------------

/// How the app lock proves the user. Stored in the lock file so a later launch
/// remembers the choice. A legacy file with no `method` field is a password
/// lock (the only method before Hello existed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LockMethod {
    #[default]
    Password,
    Hello,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLockStatus {
    pub enabled: bool,
    pub locked: bool,
    /// The whole app is locked — the UI shows the lock screen until the user
    /// unlocks. Starts true at launch when a lock is on, and `lock_now` sets it.
    pub entry_locked: bool,
    pub grace_secs: u64,
    /// `None` while the lock is off.
    pub method: Option<LockMethod>,
    /// The lock file existed but could not be read. The lock is off (fail open)
    /// and Settings offers to set it again.
    pub corrupted: bool,
    pub protected: &'static [ProtectedAction],
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockResult {
    pub unlocked: bool,
    pub message: Option<String>,
    pub retry_after_ms: Option<u64>,
    pub status: AppLockStatus,
}

// --- stored file ------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LockFile {
    version: u32,
    /// Absent in files written before Hello existed → password.
    #[serde(default)]
    method: LockMethod,
    /// Hex-encoded 16-byte salt. Empty for a Hello lock.
    salt: String,
    /// Hex-encoded 32-byte Argon2id output. Empty for a Hello lock.
    hash: String,
    grace_secs: u64,
}

struct Inner {
    file: Option<LockFile>,
    corrupted: bool,
    /// The app entry gate. Independent of the per-action grace window.
    entry_locked: bool,
    unlock: Option<Unlock>,
    failures: u32,
    blocked_until: Option<Instant>,
}

struct Unlock {
    until: Instant,
    /// `grace_secs == 0` — allow exactly one guarded action, then lock again.
    single_use: bool,
}

/// Process-wide lock state, managed by Tauri.
pub struct AppLock {
    path: PathBuf,
    inner: Mutex<Inner>,
}

impl AppLock {
    pub fn new(dir: PathBuf) -> Self {
        let path = dir.join(FILE);
        let (file, corrupted) = read_file(&path);
        let entry_locked = file.is_some();
        Self {
            path,
            inner: Mutex::new(Inner {
                file,
                corrupted,
                entry_locked,
                unlock: None,
                failures: 0,
                blocked_until: None,
            }),
        }
    }

    pub fn status(&self) -> AppLockStatus {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        status_of(&inner)
    }

    pub fn enable(&self, password: &str) -> AppResult<AppLockStatus> {
        validate_password(password)?;
        let mut inner = self.lock()?;
        if inner.file.is_some() {
            return Err(AppError::Forbidden(
                "App lock is already on — change the password instead.".into(),
            ));
        }
        let file = make_file(password, 0)?;
        write_file(&self.path, &file)?;
        inner.file = Some(file);
        inner.corrupted = false;
        // The current session stays open; the next launch starts locked.
        inner.entry_locked = false;
        inner.unlock = None;
        inner.failures = 0;
        inner.blocked_until = None;
        Ok(status_of(&inner))
    }

    pub fn change(&self, current: &str, new_password: &str) -> AppResult<AppLockStatus> {
        validate_password(new_password)?;
        let mut inner = self.lock()?;
        let Some(file) = inner.file.clone() else {
            return Err(AppError::Forbidden("App lock is not on.".into()));
        };
        if file.method != LockMethod::Password {
            return Err(AppError::Forbidden(
                "This lock uses Windows Hello. Switch it to a password first.".into(),
            ));
        }
        // Deliberately NOT `AppError::Locked`: that kind makes the IPC layer
        // open the global unlock prompt. A wrong current password belongs in
        // the Settings dialog that asked for it. The shared failure counter
        // means this path cannot bypass the cooldown that `unlock` enforces.
        verify_current(&mut inner, current, &file)?;
        let grace = file.grace_secs;
        let next = make_file(new_password, grace)?;
        write_file(&self.path, &next)?;
        inner.file = Some(next);
        inner.unlock = None;
        Ok(status_of(&inner))
    }

    pub fn disable(&self, current: Option<&str>) -> AppResult<AppLockStatus> {
        // Hello shows a system dialog, so the mutex must be released while it is
        // open; the file is re-read afterwards to refuse if it changed.
        let file = {
            let inner = self.lock()?;
            match inner.file.clone() {
                Some(file) => file,
                None => return Ok(status_of(&inner)),
            }
        };

        if file.method == LockMethod::Password {
            let mut inner = self.lock()?;
            let Some(latest) = inner.file.clone() else {
                return Ok(status_of(&inner));
            };
            if latest.method != LockMethod::Password {
                return Err(AppError::Forbidden(
                    "The lock method changed. Try again.".into(),
                ));
            }
            let Some(password) = current.filter(|p| !p.is_empty()) else {
                return Err(AppError::Forbidden(
                    "Enter the current password to turn the lock off.".into(),
                ));
            };
            verify_current(&mut inner, password, &latest)?;
            self.remove_file(&mut inner)?;
            return Ok(status_of(&inner));
        }

        ensure_hello_available()?;
        verify_hello("Turn off the Nexus app lock")?;

        let mut inner = self.lock()?;
        let Some(latest) = inner.file.clone() else {
            return Ok(status_of(&inner));
        };
        if latest.method != LockMethod::Hello {
            return Err(AppError::Forbidden(
                "The lock method changed. Try again.".into(),
            ));
        }
        self.remove_file(&mut inner)?;
        Ok(status_of(&inner))
    }

    /// Turn the lock on with Windows Hello (no password to remember). Requires a
    /// successful OS verification first so the user cannot create a lock they
    /// are unable to open.
    pub fn enable_hello(&self) -> AppResult<AppLockStatus> {
        ensure_hello_available()?;
        verify_hello("Turn on the Nexus app lock")?;

        let mut inner = self.lock()?;
        if inner.file.is_some() {
            return Err(AppError::Forbidden(
                "App lock is already on — switch its method instead.".into(),
            ));
        }
        let file = make_hello_file(0);
        write_file(&self.path, &file)?;
        inner.file = Some(file);
        inner.corrupted = false;
        inner.entry_locked = false;
        inner.unlock = None;
        inner.failures = 0;
        inner.blocked_until = None;
        Ok(status_of(&inner))
    }

    /// Password → Hello. Prove the current password, then verify with Hello so
    /// the new method is known to work before it replaces the old one.
    pub fn switch_to_hello(&self, current: &str) -> AppResult<AppLockStatus> {
        let snapshot = {
            let mut inner = self.lock()?;
            let Some(file) = inner.file.clone() else {
                return Err(AppError::Forbidden("App lock is not on.".into()));
            };
            if file.method != LockMethod::Password {
                return Err(AppError::Forbidden(
                    "This lock already uses Windows Hello.".into(),
                ));
            }
            verify_current(&mut inner, current, &file)?;
            file
        };

        ensure_hello_available()?;
        verify_hello("Set up Windows Hello for Nexus")?;

        let mut inner = self.lock()?;
        let Some(latest) = inner.file.clone() else {
            return Err(AppError::Forbidden(
                "The lock was turned off while verifying. Try again.".into(),
            ));
        };
        if latest.method != LockMethod::Password
            || latest.salt != snapshot.salt
            || latest.hash != snapshot.hash
        {
            return Err(AppError::Forbidden(
                "The lock changed while verifying. Try again.".into(),
            ));
        }
        let next = make_hello_file(latest.grace_secs);
        write_file(&self.path, &next)?;
        inner.file = Some(next);
        inner.unlock = None;
        inner.failures = 0;
        inner.blocked_until = None;
        Ok(status_of(&inner))
    }

    /// Hello → password. Verify with Hello, then set a password so the lock is
    /// not left in a state the user cannot open.
    pub fn switch_to_password(&self, new_password: &str) -> AppResult<AppLockStatus> {
        validate_password(new_password)?;
        let grace = {
            let inner = self.lock()?;
            let Some(file) = inner.file.as_ref() else {
                return Err(AppError::Forbidden("App lock is not on.".into()));
            };
            if file.method != LockMethod::Hello {
                return Err(AppError::Forbidden(
                    "This lock already uses a password.".into(),
                ));
            }
            file.grace_secs
        };

        ensure_hello_available()?;
        verify_hello("Switch the Nexus app lock to a password")?;

        let mut inner = self.lock()?;
        let Some(latest) = inner.file.as_ref() else {
            return Err(AppError::Forbidden(
                "The lock was turned off while verifying. Try again.".into(),
            ));
        };
        if latest.method != LockMethod::Hello {
            return Err(AppError::Forbidden(
                "The lock method changed. Try again.".into(),
            ));
        }
        let next = make_file(new_password, grace)?;
        write_file(&self.path, &next)?;
        inner.file = Some(next);
        inner.unlock = None;
        inner.failures = 0;
        inner.blocked_until = None;
        Ok(status_of(&inner))
    }

    fn remove_file(&self, inner: &mut Inner) -> AppResult<()> {
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(AppError::Io(format!(
                    "Could not remove the app lock file: {e}"
                )))
            }
        }
        inner.file = None;
        inner.corrupted = false;
        inner.entry_locked = false;
        inner.unlock = None;
        inner.failures = 0;
        inner.blocked_until = None;
        Ok(())
    }

    pub fn set_grace(&self, grace_secs: u64) -> AppResult<AppLockStatus> {
        if grace_secs > 86_400 {
            return Err(AppError::InvalidName(
                "The unlock window must be under 24 hours.".into(),
            ));
        }
        let mut inner = self.lock()?;
        let Some(file) = inner.file.as_mut() else {
            return Err(AppError::Forbidden("App lock is not on.".into()));
        };
        file.grace_secs = grace_secs;
        let snapshot = file.clone();
        write_file(&self.path, &snapshot)?;
        Ok(status_of(&inner))
    }

    pub fn unlock(&self, password: &str) -> AppResult<UnlockResult> {
        let mut inner = self.lock()?;
        let Some(file) = inner.file.clone() else {
            return Ok(UnlockResult {
                unlocked: true,
                message: None,
                retry_after_ms: None,
                status: status_of(&inner),
            });
        };
        if file.method != LockMethod::Password {
            return Err(AppError::Forbidden(
                "This lock uses Windows Hello. Verify with Windows Hello instead.".into(),
            ));
        }

        let now = Instant::now();
        if let Some(until) = inner.blocked_until {
            if until > now {
                let ms = (until - now).as_millis().min(u64::MAX as u128) as u64;
                return Ok(UnlockResult {
                    unlocked: false,
                    message: Some(format!(
                        "Too many wrong passwords. Try again in {}s.",
                        (ms / 1000).max(1)
                    )),
                    retry_after_ms: Some(ms),
                    status: status_of(&inner),
                });
            }
            inner.blocked_until = None;
            inner.failures = 0;
        }

        if !verify_password(password, &file) {
            inner.failures += 1;
            if inner.failures >= MAX_FAILURES {
                inner.failures = 0;
                inner.blocked_until = Some(now + FAILURE_COOLDOWN);
                return Ok(UnlockResult {
                    unlocked: false,
                    message: Some(format!(
                        "Too many wrong passwords. Try again in {}s.",
                        FAILURE_COOLDOWN.as_secs()
                    )),
                    retry_after_ms: Some(FAILURE_COOLDOWN.as_millis() as u64),
                    status: status_of(&inner),
                });
            }
            let left = MAX_FAILURES - inner.failures;
            return Ok(UnlockResult {
                unlocked: false,
                message: Some(format!(
                    "Wrong password. {left} attempt{} left.",
                    if left == 1 { "" } else { "s" }
                )),
                retry_after_ms: None,
                status: status_of(&inner),
            });
        }

        let grace = file.grace_secs;
        inner.failures = 0;
        inner.blocked_until = None;
        inner.entry_locked = false;
        inner.unlock = Some(if grace == 0 {
            Unlock {
                until: now + SINGLE_USE_WINDOW,
                single_use: true,
            }
        } else {
            Unlock {
                until: now + Duration::from_secs(grace),
                single_use: false,
            }
        });
        Ok(UnlockResult {
            unlocked: true,
            message: None,
            retry_after_ms: None,
            status: status_of(&inner),
        })
    }

    /// Unlock a Hello-method lock. The OS owns retries; on success we apply the
    /// same grace-window rules as the password path. Never holds the mutex while
    /// the system dialog is open, and re-checks the file afterwards.
    pub fn unlock_hello(&self) -> AppResult<UnlockResult> {
        let snapshot = {
            let inner = self.lock()?;
            match inner.file.clone() {
                None => {
                    return Ok(UnlockResult {
                        unlocked: true,
                        message: None,
                        retry_after_ms: None,
                        status: status_of(&inner),
                    })
                }
                Some(file) => {
                    if file.method != LockMethod::Hello {
                        return Err(AppError::Forbidden(
                            "This lock uses a password. Enter the password instead.".into(),
                        ));
                    }
                    file
                }
            }
        };

        ensure_hello_available()?;
        match hello_verify("Unlock Nexus") {
            HelloOutcome::Verified => {}
            HelloOutcome::Canceled => {
                return Ok(self.hello_refusal("Windows Hello was cancelled."));
            }
            HelloOutcome::RetriesExhausted => {
                return Ok(
                    self.hello_refusal("Too many Windows Hello attempts. Try again in a moment.")
                );
            }
            HelloOutcome::DeviceUnavailable => {
                return Ok(self.hello_refusal(
                    "Windows Hello is not available right now. Try another sign-in method or try again.",
                ));
            }
            HelloOutcome::Unsupported => {
                return Err(AppError::Forbidden(
                    "Windows Hello is not available on this platform.".into(),
                ));
            }
            HelloOutcome::Failed => {
                return Ok(self.hello_refusal("Windows Hello could not verify you. Try again."));
            }
        }

        let now = Instant::now();
        let mut inner = self.lock()?;
        let Some(latest) = inner.file.clone() else {
            return Ok(UnlockResult {
                unlocked: true,
                message: None,
                retry_after_ms: None,
                status: status_of(&inner),
            });
        };
        if latest.method != LockMethod::Hello
            || latest.salt != snapshot.salt
            || latest.hash != snapshot.hash
        {
            return Err(AppError::Forbidden(
                "The lock changed while verifying. Try again.".into(),
            ));
        }
        inner.failures = 0;
        inner.blocked_until = None;
        inner.entry_locked = false;
        inner.unlock = Some(if latest.grace_secs == 0 {
            Unlock {
                until: now + SINGLE_USE_WINDOW,
                single_use: true,
            }
        } else {
            Unlock {
                until: now + Duration::from_secs(latest.grace_secs),
                single_use: false,
            }
        });
        Ok(UnlockResult {
            unlocked: true,
            message: None,
            retry_after_ms: None,
            status: status_of(&inner),
        })
    }

    fn hello_refusal(&self, message: impl Into<String>) -> UnlockResult {
        UnlockResult {
            unlocked: false,
            message: Some(message.into()),
            retry_after_ms: None,
            status: self.status(),
        }
    }

    pub fn lock_now(&self) -> AppLockStatus {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.unlock = None;
        if inner.file.is_some() {
            inner.entry_locked = true;
        }
        status_of(&inner)
    }

    /// The Rust-side gate. Returns `Locked` when the lock is on and the user has
    /// not unlocked the requested action. The frontend catches that kind, asks
    /// for the password and retries once.
    pub fn guard(&self, action_id: &str) -> AppResult<()> {
        let mut inner = self.lock()?;
        if inner.file.is_none() {
            return Ok(());
        }
        if inner.entry_locked {
            return Err(AppError::Locked(
                "The app is locked. Unlock to continue.".into(),
            ));
        }

        let now = Instant::now();
        if let Some(until) = inner.blocked_until {
            if until > now {
                let secs = (until - now).as_secs().max(1);
                return Err(AppError::Locked(format!(
                    "Too many wrong passwords. Try again in {secs}s."
                )));
            }
            inner.blocked_until = None;
            inner.failures = 0;
        }

        if let Some(unlock) = inner.unlock.as_ref() {
            if unlock.until > now {
                if unlock.single_use {
                    inner.unlock = None;
                }
                return Ok(());
            }
            inner.unlock = None;
        }

        let label = action_label(action_id).unwrap_or("continue");
        Err(AppError::Locked(format!(
            "App lock is on. Unlock to {label}."
        )))
    }

    fn lock(&self) -> AppResult<std::sync::MutexGuard<'_, Inner>> {
        self.inner
            .lock()
            .map_err(|_| AppError::Io("the app lock state is unavailable".into()))
    }
}

/// Guard from any Tauri command. Cheap when the lock is off.
pub fn guard(app: &tauri::AppHandle, action_id: &str) -> AppResult<()> {
    app.state::<AppLock>().guard(action_id)
}

fn status_of(inner: &Inner) -> AppLockStatus {
    let enabled = inner.file.is_some();
    let now = Instant::now();
    let locked = enabled && !matches!(&inner.unlock, Some(u) if u.until > now);
    AppLockStatus {
        enabled,
        locked,
        entry_locked: enabled && inner.entry_locked,
        grace_secs: inner.file.as_ref().map(|f| f.grace_secs).unwrap_or(0),
        method: inner.file.as_ref().map(|f| f.method),
        corrupted: inner.corrupted,
        protected: PROTECTED,
    }
}

fn read_file(path: &Path) -> (Option<LockFile>, bool) {
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<LockFile>(&raw) {
            Ok(file) if file.version == VERSION && file_is_valid(&file) => (Some(file), false),
            _ => (None, true),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, false),
        Err(_) => (None, true),
    }
}

/// A password lock must carry a real Argon2 verifier; a Hello lock intentionally
/// has no secret, so its salt/hash fields are ignored.
fn file_is_valid(file: &LockFile) -> bool {
    match file.method {
        LockMethod::Password => valid_hex(&file.salt, SALT_LEN) && valid_hex(&file.hash, HASH_LEN),
        LockMethod::Hello => true,
    }
}

fn write_file(path: &Path, file: &LockFile) -> AppResult<()> {
    let json = serde_json::to_string_pretty(file)
        .map_err(|e| AppError::Io(format!("cannot encode the app lock: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)
        .map_err(|e| AppError::Io(format!("cannot write {}: {e}", tmp.display())))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        AppError::Io(format!("cannot replace {}: {e}", path.display()))
    })
}

fn make_file(password: &str, grace_secs: u64) -> AppResult<LockFile> {
    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    let hash = derive(password, &salt)?;
    Ok(LockFile {
        version: VERSION,
        method: LockMethod::Password,
        salt: to_hex(&salt),
        hash: to_hex(&hash),
        grace_secs,
    })
}

fn make_hello_file(grace_secs: u64) -> LockFile {
    LockFile {
        version: VERSION,
        method: LockMethod::Hello,
        salt: String::new(),
        hash: String::new(),
        grace_secs,
    }
}

fn ensure_hello_available() -> AppResult<()> {
    let availability = hello_availability();
    match availability.problem() {
        Some(message) => Err(AppError::Unsupported(message.into())),
        None => Ok(()),
    }
}

/// Runs the OS prompt and turns a non-success result into the right error kind:
/// a user cancel is `Cancelled` (no toast), everything else is a real refusal.
fn verify_hello(prompt: &str) -> AppResult<()> {
    match hello_verify(prompt) {
        HelloOutcome::Verified => Ok(()),
        HelloOutcome::Canceled => Err(AppError::Cancelled("Windows Hello was cancelled.".into())),
        HelloOutcome::RetriesExhausted => Err(AppError::Forbidden(
            "Too many Windows Hello attempts. Try again in a moment.".into(),
        )),
        HelloOutcome::DeviceUnavailable => Err(AppError::Unsupported(
            "Windows Hello is not available right now. Try another sign-in method.".into(),
        )),
        HelloOutcome::Unsupported => Err(AppError::Unsupported(
            "Windows Hello is not available on this platform.".into(),
        )),
        HelloOutcome::Failed => Err(AppError::Forbidden(
            "Windows Hello could not verify you. Try again.".into(),
        )),
    }
}

fn derive(password: &str, salt: &[u8]) -> AppResult<[u8; HASH_LEN]> {
    let mut out = [0u8; HASH_LEN];
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(|e| AppError::Shell(format!("app lock hashing failed: {e}")))?;
    Ok(out)
}

fn verify_password(password: &str, file: &LockFile) -> bool {
    let (Some(salt), Some(expected)) = (from_hex(&file.salt), from_hex(&file.hash)) else {
        return false;
    };
    let Ok(actual) = derive(password, &salt) else {
        return false;
    };
    constant_time_eq(&actual, &expected)
}

/// Verify the current password for a settings-only mutation, sharing the same
/// failure counter and cooldown as `unlock`. This stops `app_lock_change` /
/// `app_lock_disable` from being a rate-limit-free way to brute-force the
/// password. Always returns `Forbidden` (never `Locked`) so the IPC layer does
/// not open the global unlock prompt for a Settings dialog.
fn verify_current(inner: &mut Inner, password: &str, file: &LockFile) -> AppResult<()> {
    let now = Instant::now();
    if let Some(until) = inner.blocked_until {
        if until > now {
            let secs = (until - now).as_secs().max(1);
            return Err(AppError::Forbidden(format!(
                "Too many wrong passwords. Try again in {secs}s."
            )));
        }
        inner.blocked_until = None;
        inner.failures = 0;
    }
    if verify_password(password, file) {
        inner.failures = 0;
        return Ok(());
    }
    inner.failures += 1;
    if inner.failures >= MAX_FAILURES {
        inner.failures = 0;
        inner.blocked_until = Some(now + FAILURE_COOLDOWN);
        return Err(AppError::Forbidden(format!(
            "Too many wrong passwords. Try again in {}s.",
            FAILURE_COOLDOWN.as_secs()
        )));
    }
    let left = MAX_FAILURES - inner.failures;
    Err(AppError::Forbidden(format!(
        "Current password is wrong. {left} attempt{} left.",
        if left == 1 { "" } else { "s" }
    )))
}

fn validate_password(password: &str) -> AppResult<()> {
    let len = password.chars().count();
    if len < MIN_PASSWORD {
        return Err(AppError::InvalidName(format!(
            "Use at least {MIN_PASSWORD} characters."
        )));
    }
    if len > MAX_PASSWORD {
        return Err(AppError::InvalidName(format!(
            "Use at most {MAX_PASSWORD} characters."
        )));
    }
    if password.trim().is_empty() {
        return Err(AppError::InvalidName(
            "The password cannot be blank.".into(),
        ));
    }
    if password.chars().any(char::is_control) {
        return Err(AppError::InvalidName(
            "The password cannot contain control characters.".into(),
        ));
    }
    Ok(())
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let bytes = text.as_bytes();
    let (pairs, _) = bytes.as_chunks::<2>();
    let mut out = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let hi = hex_value(pair[0])?;
        let lo = hex_value(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn valid_hex(text: &str, expected_bytes: usize) -> bool {
    text.len() == expected_bytes * 2 && from_hex(text).is_some()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-app-lock-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn off_by_default_and_guard_is_a_noop() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        assert!(!lock.status().enabled);
        assert!(lock.guard(END_PROCESS).is_ok());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn enable_requires_a_real_password() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        assert!(lock.enable("short").is_err());
        assert!(!AppLock::new(dir.clone()).status().enabled);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_correct_password_unlocks_one_action_then_relocks() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        lock.enable("correct horse").unwrap();
        assert!(matches!(lock.guard(END_PROCESS), Err(AppError::Locked(_))));
        let result = lock.unlock("correct horse").unwrap();
        assert!(result.unlocked);
        assert!(lock.guard(END_PROCESS).is_ok());
        // Grace is 0 by default → the unlock was consumed by that one action.
        assert!(matches!(lock.guard(END_PROCESS), Err(AppError::Locked(_))));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn wrong_password_counts_down_and_then_cools_down() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        lock.enable("correct horse").unwrap();
        for _ in 0..MAX_FAILURES - 1 {
            let r = lock.unlock("nope").unwrap();
            assert!(!r.unlocked);
            assert!(r.retry_after_ms.is_none());
        }
        let r = lock.unlock("nope").unwrap();
        assert!(!r.unlocked);
        assert!(r.retry_after_ms.is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_grace_window_keeps_the_lock_open() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        lock.enable("correct horse").unwrap();
        lock.set_grace(300).unwrap();
        let result = lock.unlock("correct horse").unwrap();
        assert!(result.unlocked);
        assert!(lock.guard(END_PROCESS).is_ok());
        assert!(lock.guard(END_PROCESS).is_ok());
        lock.lock_now();
        assert!(matches!(lock.guard(END_PROCESS), Err(AppError::Locked(_))));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_app_starts_locked_and_unlock_opens_the_entry_gate() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        lock.enable("correct horse").unwrap();
        // Enabling keeps the current session open (still needs an unlock per action).
        assert!(!lock.status().entry_locked);
        assert!(matches!(lock.guard(END_PROCESS), Err(AppError::Locked(_))));

        // A fresh launch with the lock file present starts locked.
        let relaunched = AppLock::new(dir.clone());
        assert!(relaunched.status().entry_locked);
        assert!(matches!(
            relaunched.guard(END_PROCESS),
            Err(AppError::Locked(_))
        ));

        // Even a grace window cannot open the entry gate — only unlocking can.
        relaunched.set_grace(300).unwrap();
        relaunched.unlock("correct horse").unwrap();
        assert!(!relaunched.status().entry_locked);

        // Locking again closes the app entry gate immediately.
        relaunched.lock_now();
        assert!(relaunched.status().entry_locked);
        assert!(matches!(
            relaunched.guard(END_PROCESS),
            Err(AppError::Locked(_))
        ));

        relaunched.disable(Some("correct horse")).unwrap();
        assert!(!relaunched.status().entry_locked);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn changing_and_disabling_need_the_current_password() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        lock.enable("correct horse").unwrap();
        assert!(lock.change("wrong", "new password").is_err());
        lock.change("correct horse", "new password").unwrap();
        assert!(!lock.unlock("correct horse").unwrap().unlocked);
        assert!(lock.unlock("new password").unwrap().unlocked);
        assert!(lock.disable(Some("wrong")).is_err());
        lock.disable(Some("new password")).unwrap();
        assert!(!lock.status().enabled);
        assert!(lock.guard(END_PROCESS).is_ok());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_mutations_share_the_failure_cooldown() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        lock.enable("correct horse").unwrap();
        for _ in 0..MAX_FAILURES {
            assert!(lock.change("nope", "new password").is_err());
        }
        // Cooling down now: even the correct password is refused, and the
        // disable path cannot be used to keep guessing.
        assert!(lock.change("correct horse", "new password").is_err());
        assert!(lock.disable(Some("correct horse")).is_err());
        // The lock must still be on.
        assert!(lock.status().enabled);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_corrupt_file_fails_open_and_is_reported() {
        let dir = temp_path();
        fs::write(dir.join(FILE), "{not json").unwrap();
        let lock = AppLock::new(dir.clone());
        let status = lock.status();
        assert!(!status.enabled);
        assert!(status.corrupted);
        assert!(lock.guard(END_PROCESS).is_ok());
        lock.enable("correct horse").unwrap();
        assert!(!lock.status().corrupted);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_legacy_file_without_method_is_a_password_lock() {
        let dir = temp_path();
        let file = make_file("correct horse", 0).unwrap();
        // A file written before the `method` field existed.
        let legacy = format!(
            r#"{{"version":1,"salt":"{}","hash":"{}","graceSecs":0}}"#,
            file.salt, file.hash
        );
        fs::write(dir.join(FILE), legacy).unwrap();
        let lock = AppLock::new(dir.clone());
        let status = lock.status();
        assert!(status.enabled);
        assert_eq!(status.method, Some(LockMethod::Password));
        assert!(lock.unlock("correct horse").unwrap().unlocked);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_hello_lock_has_no_secret_and_refuses_password_paths() {
        let dir = temp_path();
        write_file(&dir.join(FILE), &make_hello_file(0)).unwrap();
        let lock = AppLock::new(dir.clone());
        assert_eq!(lock.status().method, Some(LockMethod::Hello));
        // Password verification must not even be attempted for a Hello lock.
        assert!(matches!(
            lock.unlock("correct horse"),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            lock.change("correct horse", "new password"),
            Err(AppError::Forbidden(_))
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn password_locks_refuse_the_hello_path() {
        let dir = temp_path();
        let lock = AppLock::new(dir.clone());
        lock.enable("correct horse").unwrap();
        assert!(matches!(lock.unlock_hello(), Err(AppError::Forbidden(_))));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_password_files_need_a_verifier() {
        assert!(file_is_valid(&make_file("correct horse", 0).unwrap()));
        assert!(file_is_valid(&make_hello_file(0)));
        let mut broken = make_file("correct horse", 0).unwrap();
        broken.hash.clear();
        assert!(!file_is_valid(&broken));
    }

    #[test]
    fn every_guarded_id_has_a_label() {
        for action in PROTECTED {
            assert!(!action.label.is_empty());
            assert!(action_label(action.id).is_some());
        }
    }

    #[test]
    fn hex_round_trips() {
        let bytes = [0u8, 1, 15, 16, 255];
        assert_eq!(from_hex(&to_hex(&bytes)).unwrap(), bytes);
        assert!(from_hex("xyz").is_none());
    }
}
