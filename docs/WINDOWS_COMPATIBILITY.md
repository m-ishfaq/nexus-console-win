# Windows Compatibility Report

Target: Windows 10 1809+ and Windows 11, x64.

This document started as the Phase 0 porting plan. It now records both the original
findings and the current Windows state; where they differ, the "current state" note wins.
Per-feature verification lives in [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md).

## 1. Environment verified on this machine

| Requirement        | Status                                                                                                         |
| ------------------ | -------------------------------------------------------------------------------------------------------------- |
| Windows 10/11 x64  | Windows 11 (host)                                                                                              |
| WebView2 Runtime   | Installed — `C:\Program Files (x86)\Microsoft\EdgeWebView\Application\158.0.4370.33`                           |
| Node.js ≥ 22.12    | `v22.23.1`                                                                                                     |
| npm / pnpm         | `10.8.3` / `10.34.5`                                                                                           |
| Rust (rustup)      | Installed via winget (`Rustlang.Rustup`)                                                                       |
| MSVC C++ toolchain | **Was incomplete** (headers only, no `bin`/`lib`) → repaired by a fresh Build Tools install at `D:\BuildTools` |
| Windows 10 SDK     | **Was missing** → installed with the VCTools workload; stays on `C:`                                           |
| XAMPP              | Installed at `C:\xampp` (used for real integration testing)                                                    |

> A clean Windows machine needs: WebView2, Node 22.12+, rustup with the MSVC toolchain,
> and "Desktop development with C++" (MSVC + Windows SDK). **There is still no Windows
> setup script.** `scripts/setup.sh` is the upstream macOS bootstrap and is not usable as
> a Windows installer. This remains an open follow-up.

## 2. Build configuration changes required

| Item               | Problem                                          | Resolution                                                                |
| ------------------ | ------------------------------------------------ | ------------------------------------------------------------------------- |
| `Cargo.toml`       | `libc` unconditional                             | moved to `[target.'cfg(unix)'.dependencies]`                              |
| `tauri.conf.json`  | `bundle.targets = ["dmg","app"]`, `bundle.macOS` | base config now uses `targets: "all"`; Windows overlay narrows it to NSIS |
| Window chrome      | `titleBarStyle: Overlay`, `hiddenTitle`          | overridden by `tauri.windows.conf.json`                                   |
| `scripts/setup.sh` | macOS-only                                       | **no Windows equivalent yet** — manual prerequisites                      |

## 3. Per-file compatibility matrix (Phase 0 record)

Legend: **Port** = unchanged, **Gate** = compile only on its platform, **Rewrite the OS
primitive** = same DTO, new Windows implementation, **New** = new file.

The matrix below is the original plan. Several rows have since moved on; the notes call
out the current state.

| File                                 | Verdict                     | Notes / current state                                                      |
| ------------------------------------ | --------------------------- | -------------------------------------------------------------------------- |
| `src-tauri/src/main.rs`              | Port                        | already has `windows_subsystem`                                            |
| `src-tauri/src/lib.rs`               | Gate                        | platform command set + supervisor/PTY shutdown on Windows                  |
| `src-tauri/src/error.rs`             | Port                        | platform-neutral                                                           |
| `src-tauri/src/context.rs`           | Rewrite primitive           | on Windows: platform=windows, brew fields `None`                           |
| `src-tauri/src/settings.rs`          | Port                        | `app_data_dir` is cross-platform                                           |
| `src-tauri/src/session.rs`           | Port                        | generic                                                                    |
| `src-tauri/src/quit.rs`              | Gate                        | brew-specific on macOS; Windows stops owned processes                      |
| `src-tauri/src/pty.rs`               | Rewrite primitive           | ConPTY; Unix `RawFd`/`libc::poll` gated; Windows kill via child            |
| `src-tauri/src/tray.rs`              | Gate `icon_as_template`     | template icon is macOS-only; Windows tray menu still works                 |
| `src-tauri/src/brew.rs`              | Gate macOS                  | Homebrew does not exist on Windows; compiles for command-surface stability |
| `src-tauri/src/util/lsof.rs`         | Gate macOS                  | replaced by `platform::windows::ports`                                     |
| `src-tauri/src/util/ps.rs`           | Gate macOS                  | replaced by `platform::windows::processes`                                 |
| `src-tauri/src/util/launchctl.rs`    | Gate macOS                  | replaced by the SCM adapter                                                |
| `src-tauri/src/util/plist.rs`        | Gate macOS                  | —                                                                          |
| `src-tauri/src/util/validate.rs`     | Port                        | formula validators reused for identifiers                                  |
| `src-tauri/src/commands/services.rs` | Rewrite primitive           | Windows: SCM + XAMPP providers → same `ServiceDto`                         |
| `src-tauri/src/commands/ports.rs`    | Rewrite primitive           | `Get-NetTCPConnection` + `taskkill`                                        |
| `src-tauri/src/commands/packages.rs` | Rewrite primitive           | **now winget** (was gated macOS in the plan)                               |
| `src-tauri/src/commands/doctor.rs`   | Port with gating            | engine is generic; Windows probes implemented                              |
| `src-tauri/src/commands/archiver.rs` | Port with path fix          | `%USERPROFILE%\.claude\projects`                                           |
| `src-tauri/src/commands/vscode.rs`   | Port with path/process fix  | VS Code under `%LOCALAPPDATA%`                                             |
| `src-tauri/src/doctor/mod.rs`        | Port                        | `Platform::current()` handles Windows                                      |
| `src-tauri/src/doctor/probes.rs`     | Rewrite primitive           | Windows metrics/disk probes implemented                                    |
| `src-tauri/src/doctor/system.rs`     | Gate macOS                  | `pmset`/`sysctl`/`tmutil`/`launchctl`                                      |
| `src-tauri/src/doctor/browser.rs`    | Gate macOS                  | `ps`/`pmset`/`~/Library`                                                   |
| `src-tauri/src/doctor/ollama.rs`     | Gate macOS                  | `lsof`/`ollama`                                                            |
| `src-tauri/src/doctor/deepscan.rs`   | Gate macOS                  | `find`/`du`/`pnpm`                                                         |
| `src-tauri/src/doctor/claude.rs`     | Port with path fix          | `%USERPROFILE%\.claude\projects`                                           |
| `src-tauri/src/doctor/vscode.rs`     | Port with path/process fix  | Windows paths + `taskkill`; verified read-only on this machine             |
| `src-tauri/src/doctor/paths.rs`      | Rewrite primitive           | platform-aware roots                                                       |
| `src-tauri/src/doctor/windows.rs`    | New                         | real Windows probes (9)                                                    |
| `src-tauri/src/doctor/scheduler.rs`  | Registered only off Windows | scheduler is generic but its VSCode half shells out to `ps`/`kill`/`lsof`  |
| `src-tauri/tauri.conf.json`          | Overlay                     | `tauri.windows.conf.json` (NSIS, no macOS chrome)                          |
| `.github/workflows/*`                | New job                     | Windows CI job exists                                                      |

## 4. Windows primitives selected

| Need                           | Source                                                                                                                | Rationale                                               |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| Listening TCP/UDP + owning PID | `Get-NetTCPConnection`/`Get-NetUDPEndpoint` (PowerShell) with a `netstat -ano` fallback                               | Structured, no FFI; parsed into the same `PortDto`      |
| Process CPU/mem/start time     | `Get-Process` / `Get-CimInstance Win32_Process`                                                                       | Two 300 ms samples for real CPU %, WorkingSet64         |
| Terminate process              | `taskkill /PID <pid>` (graceful) / `/T /F` (force) + confirmation                                                     | Never signals pid < 2; refuses Nexus itself             |
| Windows services               | `Get-CimInstance Win32_Service`; `sc.exe` start/stop                                                                  | Built-in, no dependency                                 |
| XAMPP                          | Scan `C:\xampp`, `D:\xampp`, `XAMPP_HOME`; parse `httpd.conf` `Listen`, `my.ini` `port`; control via shipped binaries | Matches real installations, no assumptions              |
| Packages                       | `winget list` / `winget upgrade` / `winget uninstall`                                                                 | No extra dependency; 226 packages live                  |
| Disk free                      | `Get-PSDrive` / `Get-Volume`                                                                                          | Cross-Windows                                           |
| Terminal                       | `portable-pty` ConPTY                                                                                                 | Same crate already in use                               |
| Ownership                      | Windows Job Objects                                                                                                   | Process-tree supervision                                |
| Project output                 | Anonymous inheritable pipe → reader thread → bounded ring buffer + rotating log file                                  | No temp files; bounded memory, the log survives restart |
| Secrets                        | Windows Credential Manager via `keyring`                                                                              | Never plaintext                                         |
| Elevation                      | `Start-Process -Verb RunAs`, one operation per prompt                                                                 | Standard user by default                                |

> **Tradeoff recorded in DECISIONS.md:** PowerShell-based discovery is slower than direct
> Win32/WMI calls. It is chosen because it is dependency-free, robust across Windows 10/11,
> and easy to unit-test as text parsers. Migration to `windows-sys` FFI is a later
> optimisation, not a correctness requirement.

## 5. Current runtime behaviour

- **Services** is backed by the real SCM (filtered to development-relevant services) plus
  XAMPP discovery. A helper service like `com.docker.service` is excluded so Docker is not
  reported as "running" when the engine is down.
- **Ports and Processes** use real Windows data; CPU on the Ports page is `null` because it
  would need a delta sampler, while the Processes page has real CPU.
- **Packages** uses winget. Bulk upgrade and `formula_versions` are not implemented — winget
  has neither — and return a typed error. `package_info` and dependents are hidden.
- **Doctor** runs the probes whose platform list includes Windows. The daily tray scheduler
  is macOS-only; Windows scans are explicit.
- **Sessions** is a macOS/brew history concept; on Windows the Activity page is the
  record of what the app started, stopped and changed.
- **The tray** is a real Windows system-tray icon with service and profile entries. The
  menu-bar "title" (running count) is a macOS affordance; on Windows it is a no-op hint.

## 6. What still cannot be claimed

- The NSIS installer has been **built and the release exe launched**, but it has not been
  installed/upgraded/uninstalled on a clean second machine.
- UAC elevation exists per action (`service_action_elevated`) and the unelevated encoding
  path is tested, but the real prompt needs a standard-user account and a protected
  service; it has not been exercised end-to-end.
- The Doctor tray scheduler (daily auto-archive / VSCode cleanup) does not run on Windows.
- Chocolatey and Scoop are not supported; winget is the only package provider.
- Some UI copy is still Homebrew-oriented outside Packages, and several redesigned screens
  have not been visually inspected (see IMPLEMENTATION_STATUS.md).
- No Windows setup script exists; prerequisites are manual.
