# Architecture Decisions

Each entry: decision, context, alternatives considered, consequences.

---

## D-001 — Keep the existing frontend; port the backend

**Date:** Phase 0
**Context:** The React app is portable; the Rust backend is a Homebrew adapter.
**Decision:** Preserve `src/` and the IPC contract. Add platform providers in Rust that
produce the same DTOs.
**Alternatives:** Rewrite the frontend for Windows; fork the app.
**Consequences:** No UI rewrite risk; Windows features appear as backend depth.
Homebrew-labelled UI strings remain until a later UI pass.

**Update (Windows):** the plan held — the frontend was not rewritten. The backend now
covers Windows services/XAMPP, winget packages, ports/processes, projects with Job Object
supervision, Docker, WSL, databases, hosts/environment/startup, Notepad and the AI-tool
readers. Some Homebrew-oriented copy still remains outside Packages.

---

## D-002 — Platform boundary in Rust, not scattered `cfg`

**Date:** Phase 0
**Context:** Unix APIs appear in `pty.rs`, `ports.rs`, `probes.rs`; shell-outs appear
everywhere.
**Decision:** OS primitives live under `platform/`. Domain modules consume a stable
interface. `cfg(target_os = …)` is confined to `platform/` and to registering the
platform command set.
**Alternatives:** Sprinkle `#[cfg(windows)]` through every module.
**Consequences:** macOS code keeps working untouched; Windows code is testable in
isolation; one clear place to audit.

---

## D-003 — Phase 0 gates macOS-only modules instead of stubbing fake data

**Date:** Phase 0
**Context:** `brew`, `packages`, and most Doctor probes have no Windows source yet.
**Decision:** Compile them only on macOS. Commands the Windows frontend still calls return
a typed `AppError` explaining the feature is unavailable, rather than fabricated results.
**Alternatives:** Return empty arrays (silently looks "working"); mock fixtures.
**Consequences:** Honest UI error states; some Windows tabs are visibly incomplete until
their phase lands. This is preferred over misleading data.

**Update (current):** most Phase 0 gates have been replaced by real adapters — packages
use winget, services use SCM + XAMPP, ports/processes/terminal/system pages are Windows
implementations, and the Doctor has Windows probes. The remaining gates are macOS-only
probes (browser, Ollama, deep scan), the Homebrew commands themselves, and the tray
scheduler. Commands still registered on Windows return a typed `Unsupported` rather than
empty data.

---

## D-004 — PowerShell text queries for Windows system data (Phase 0)

**Date:** Phase 0
**Context:** Need ports, processes, services without adding a large FFI dependency surface.
**Decision:** Use built-in PowerShell (`Get-NetTCPConnection`, `Get-Process`,
`Get-CimInstance Win32_Service`, `Get-PSDrive`) and parse text/JSON into typed structs.
`netstat -ano` is the fallback for ports.
**Alternatives:** `windows-sys` Win32 FFI (`GetExtendedTcpTable`, `EnumServicesStatusEx`).
**Consequences:** Slower per poll than FFI and depends on PowerShell (present on all
supported Windows versions). Parsers are pure functions with fixture tests. FFI migration
is a later, behaviour-preserving optimisation.

---

## D-005 — ConPTY through `portable-pty`

**Date:** Phase 0
**Context:** `pty.rs` already uses `portable-pty`, which supports ConPTY on Windows; only
the Unix read-coalescing and process-group kill are non-portable.
**Decision:** Keep `portable-pty`. Replace Unix `poll()` coalescing with a plain blocking
read on Windows and terminate via the child handle. Keep the session map in Rust so
terminals survive React navigation.
**Alternatives:** A separate Windows PTY implementation.
**Consequences:** One code path, minimal divergence; slightly more IPC events on Windows
until batching is re-added.

---

## D-006 — XAMPP control via its own executables, not a hardcoded service name

**Date:** Phase 0
**Context:** XAMPP installations differ (service registered or not, ports vary, drive
letters vary).
**Decision:** Discover root from `XAMPP_HOME`, `C:\xampp`, `D:\xampp`; read `httpd.conf`
`Listen` and MySQL `my.ini` `port`; control via the shipped `.bat`/`.exe` files; report
process status from the actual PID, not from the mere existence of a service.
**Alternatives:** Assume `Apache2.4`/`mysql` SCM names.
**Consequences:** Works with real, non-uniform installs; slightly more discovery code.

---

## D-007 — Standard-user execution; elevate per action

**Date:** Phase 0 (principle), implemented later
**Context:** Managing protected services requires admin.
**Decision:** Never request admin at launch. Request elevation only for the specific
operation that needs it, after confirmation.
**Consequences:** Some operations fail with a clear permission error until a later phase
adds the per-action UAC flow.
**Implemented (Phase 1):** the refused action is retried by `service_action_elevated`,
which runs only that `sc.exe` command in one elevated child (UTF-16LE `-EncodedCommand`)
and then confirms the service state. Declining the prompt returns `forbidden` and changes
nothing.

---

## D-008 — NSIS/MSI packaging via a Windows config overlay

**Date:** Phase 0
**Context:** `tauri.conf.json` targets `dmg`/`app` and declares `bundle.macOS`.
**Decision:** Keep the base config macOS-oriented; add `tauri.windows.conf.json` with
`bundle.targets = ["nsis"]` (MSI optional) and Windows window chrome.
**Consequences:** macOS packaging is untouched; Windows builds get a valid target.

**Update (current):** the base `tauri.conf.json` now uses `bundle.targets = "all"`; the
Windows overlay narrows that to NSIS. `npm run release` has produced
`Nexus Console_0.1.0_x64-setup.exe`, and the release exe was launched. The installer has
not yet been installed/upgraded/uninstalled on a clean machine.

---

## D-009 — Dashboard and Projects are core destinations, not modules

**Date:** Phase 1–2
**Context:** Modules are user-toggleable and persisted in `settings.json`. A newly added
module id is absent from an existing install's saved list, so it would silently never
appear (sanitizeModules only knows what was saved).
**Decision:** Dashboard and Projects live outside the module registry, next to Settings,
and are always in the sidebar. Modules stay for Homebrew/Ports/Doctor/Claude.
**Consequences:** New core features are immediately visible on existing installs; only
toggleable feature areas go through `MODULE_IDS`.

**Update (current):** the registry now holds 17 modules (Homebrew, Ports, Processes,
Docker, Databases, Agents, Profiles, Activity, Notepad, WSL, System, Doctor, and the five
AI-tool modules). Dashboard and Projects remain outside it. WSL and System are marked
`windowsOnly`; the per-tool AI pages are routable but `hiddenFromNav` under the Agents page.

---

## D-010 — Project dev servers run inside a Job Object

**Date:** Phase 2
**Context:** A dev command is a tree (`cmd` → `npm` → `node` → tooling). Killing the PID we
started leaves grandchildren holding the port; killing by name/port risks unrelated work.
**Decision:** Create the process suspended with `CreateProcessW`, assign it to a Job Object
with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, then resume it. Stop calls
`TerminateJobObject`. Commands run through `cmd /C` so shell syntax in a dev script works.
**Alternatives:** Kill by PID tree walk (racy, misses re-parented children); kill by port
owner (wrong process when the port is shared).
**Consequences:** Stop affects exactly the processes we created. Quitting Nexus also stops
them (kill-on-close) — deliberate, so nothing is orphaned. Verified by starting a two-level
node tree: 2 processes before stop, 0 after.

## D-011 — Project output is captured in memory, bounded, and kept after stop

**Date:** Phase 2
**Context:** A launched dev server that fails is undebuggable if its stdout/stderr go to
NUL — the user sees "exited" with no reason.
**Decision:** Give the child one anonymous inheritable pipe for `stdout`+`stderr` (stderr
duplicated onto it), read it on a dedicated thread, and append decoded text to a per-project
ring buffer (400 lines, 2 000 chars per line, partial-line handling). Kept after the process
stops so a failure can be read; at most 32 projects retain output, oldest evicted unless
still running. Exposed by `project_output` and polled by the Projects output panel.
Parent closes its write end immediately after spawn (otherwise the reader never sees EOF),
and the read handle is transferred to the reader with exactly one owner.
**Alternatives:** Log files on disk (retention/rotation/dir-permission problems for a first
pass); no capture (current dead end); PTY-based capture (interleaves terminal control codes —
right for the terminal, wrong for a log tail).
**Consequences:** Enough output to explain a crash or a port error without unbounded memory.

**Update (persistent logs):** the in-memory tail is no longer the only record. Every launch
also appends its output to `logs/<basename>-<path-hash>.log` in the app data directory, with
a `--- started <ms> ---` marker between runs, and rotates at 4 MB (one previous file kept).
The Output panel still reads the in-memory tail; the file is the record that survives a
restart. Output is not searchable yet, and the panel does not replay the file on startup.
