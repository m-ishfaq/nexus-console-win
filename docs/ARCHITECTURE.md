# Architecture

## 1. Principle

Nexus Console is a **modular monolith**: one Tauri process, one React app, one Rust core.
No microservices, no sidecar server, no network API. All OS access is Rust.

The frontend is platform-agnostic by construction: it speaks typed Tauri commands and
renders DTOs. **Platform differences belong in Rust**, behind the `platform/` boundary.

## 2. Layers

```
┌──────────────────────────────────────────────────────────────┐
│ React 19 (src/)                                              │
│  features/*  →  shared/tauri/invoke.ts (ONLY IPC import)     │
│                 ↕ typed commands + zod-validated DTOs        │
├──────────────────────────────────────────────────────────────┤
│ commands/  (thin, async, serde DTOs, no business logic)      │
├──────────────────────────────────────────────────────────────┤
│ domain logic: doctor/, brew.rs, context.rs, project.rs,      │
│               pty.rs, settings.rs, session.rs, tray.rs       │
├──────────────────────────────────────────────────────────────┤
│ platform/  (the OS boundary)                                 │
│   platform::windows::{processes, ports, services, packages,  │
│                        supervisor, metrics, hosts, env,      │
│                        startup, wsl, elevate}                │
│   platform::unix  (Unix primitive shims)                     │
├──────────────────────────────────────────────────────────────┤
│ util/  (macOS helpers: lsof, ps, launchctl, plist, validate) │
└──────────────────────────────────────────────────────────────┘
```

### Platform boundary rules

1. `platform/` is the only place for Windows OS primitives. Domain modules call the
   provider functions; they do not build their own PowerShell or `sc.exe` commands.
2. macOS code is preserved. Homebrew-specific commands stay behind `cfg(target_os =
"macos")` / `cfg(not(windows))`; `util/` still holds the macOS `lsof`/`ps`/`launchctl`
   wrappers, and `brew.rs` compiles on Windows for command-surface stability.
3. Shared contracts (DTOs, errors, events) are platform-independent.
4. A capability that does not exist on a platform returns a typed `AppError`, never a
   fabricated success or mock data.

### Reality check

There is no `modules/` or `integrations/` directory. New Windows providers go in
`platform/windows/`; new commands go in `commands/`; domain rules that are not OS calls
(e.g. the Doctor probe engine) stay in their own module. The frontend never learns which
platform produced a DTO.

## 3. Process and service model

Four distinct things, never conflated:

| Concept                       | Windows source of truth                                                                   | Adapter                         |
| ----------------------------- | ----------------------------------------------------------------------------------------- | ------------------------------- |
| Windows service               | Service Control Manager (`Get-CimInstance Win32_Service`, `sc.exe`)                       | `platform::windows::services`   |
| XAMPP component               | `C:\xampp\apache\bin\httpd.exe`, `mysql\bin\mysqld.exe`, ports from `httpd.conf`/`my.ini` | `platform::windows::services`   |
| Ordinary process / dev server | PID + executable + command line                                                           | `platform::windows::processes`  |
| Project dev server            | Windows **Job Object** created by the supervisor                                          | `platform::windows::supervisor` |

Ownership: every process Nexus starts is recorded (PID, parent, exe, args, cwd, start time)
and supervised with a Job Object (`KILL_ON_JOB_CLOSE`) so a project's whole tree can be
stopped without touching unrelated processes. PID alone is never proof of ownership.

Packages are a separate adapter: `platform::windows::packages` drives **winget** only.
Chocolatey/Scoop are not detected. macOS still uses Homebrew.

## 4. Terminal

`xterm.js` → `pty_write`/`pty_resize` → `PtyManager` (Rust-owned map of sessions) →
`portable-pty` → **ConPTY** on Windows (`powershell.exe`, `cmd.exe`, Git Bash, `wsl.exe`).

The PTY manager owns session lifetimes, so navigation in React does not kill terminals.
Streaming uses a Tauri `Channel` (batched, UTF-8-safe) for output; there is no polling.

## 5. Persistence

There is **no application SQLite database**. Persistence is:

- **Frontend-owned UI state**: `tauri-plugin-store` JSON files in the Tauri app data
  directory (`%APPDATA%\com.vss.nexusconsole` on Windows) — `settings.json`,
  `projects.json`, `services.json`, `sessions.json`, `notepad.json`.
- **Rust-owned records**: `profiles.json` (temp-then-rename), `activity.jsonl` (trimmed),
  project run logs under `logs/` (rotated at 4 MB), configuration/environment snapshots
  under `backups/` (newest ten).
- **Secrets**: Windows Credential Manager / macOS Keychain via the `keyring` crate. Saved
  database passwords are never written to JSON and never returned over IPC (the DTO only
  carries `hasPassword`).
- **User SQLite files**: `rusqlite` opens them read-only for browsing; the SQL console opens
  them read-write. Those are the user's databases, not the app's own store.

## 6. Events

Background updates use Tauri events where a command streams, and React Query polling where
a page needs a snapshot. The implemented event surface is deliberately small:

- `doctor://finding` — a batch of findings as a scan progresses.
- `doctor://progress` — scan progress.
- PTY output/exited — a Tauri `Channel` per terminal, not a global event.

There are no `service:status_changed`, `project:started` or `port:conflict` events; those
states are polled by React Query and derived on the frontend. Do not document event names
that are not emitted.

## 7. Security posture

- Runs as a standard user by default. Elevation is requested per-operation via UAC only
  when a service or protected path requires it, after the unelevated attempt was refused.
  One prompt, one operation — never a persistent elevated process.
- No unrestricted shell from the frontend: commands take structured arguments, and Windows
  system reads use fixed scripts (never interpolated frontend input).
- Every GUI-spawned process uses `CREATE_NO_WINDOW`.
- Destructive operations require confirmation, and the confirmation lives in Rust so the
  frontend cannot bypass it.
- Never modify PATH, services, or third-party config silently; back up before writes
  (configuration snapshots, environment snapshots, hosts-file backup).

## 8. Why keep the frontend

The IPC boundary + design system are the expensive, reusable parts. Rewriting the shell
would add risk with no functional gain. The Windows product grows by adding backend
providers and module pages, not by forking the UI framework.
