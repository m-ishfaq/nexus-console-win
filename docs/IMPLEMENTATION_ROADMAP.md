# Implementation Roadmap

Phases are sequential. A phase is only complete when its acceptance criteria are verified
on a real Windows machine. No phase may claim success on a compiled-but-unrun build.
Per-item evidence lives in [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md).

## Phase 0 — Repository audit and Windows foundation _(complete)_

- Inspected the upstream macOS/Homebrew repository and produced the audit.
- Identified reusable frontend/backend code and macOS coupling.
- Established the Windows toolchain (Rust MSVC + C++ build tools + Windows SDK).
- Added a platform boundary and gated Unix-only code.
- Implemented foundational Windows providers: ports, processes, services (SCM + XAMPP),
  terminal (ConPTY), system info.
- Added Windows GitHub Actions CI.
- Built and launched the existing frontend on Windows.

**Acceptance:** builds on Windows; launches; frontend loads; no frontend rewrite; Windows
code isolated behind `platform/`. **Met.**

## Phase 1 — Core system management _(complete)_

Windows process discovery, port discovery, process inspection, safe termination, SCM
discovery/lifecycle, XAMPP discovery + Apache/MySQL control, dashboard data, Windows
Doctor probes, elevation-on-demand, configuration backup/restore.

**Acceptance:** detects XAMPP; shows Apache/MySQL state; manages supported components;
lists listeners with owning processes; handles permission failures; never kills unrelated
processes. **Met, except the real UAC prompt has not been fired end-to-end** (needs a
standard-user account and a protected service).

## Phase 2 — Projects and terminals _(complete)_

Project registration/type detection/config, command execution, Job Object supervision,
dependency relationships, full ConPTY terminal manager, persistent project logs, live port
detection, port-conflict detection, open-in-browser/IDE, git status.

**Acceptance:** register and launch Laravel/React/Node projects; live terminal output;
stop only project-owned processes; preserve shared dependencies; detect port conflicts.
**Met** (verified with a real two-level Node tree; a real Laravel/React project has not
been launched).

## Phase 3 — AI tools adapter capability detection _(mostly complete)_

Adapter interface with declared capabilities; Claude Code detection/session browsing and
archiver; OpenCode, Qoder, Freebuff and Cursor detection, report pages and read-only
session/transcript browsing; capability-based UI gating.

**Acceptance:** detects installed tools; accurate versions; launches per project; session
history only where verified; backups + confirmation for config changes.

**Done:** detection for all five tools, real local state/versions, read-only project and
session browsing, transcript viewing, Claude archiving/restore/delete.

**Not done:** launching a tool _per project_, and any mutation of a tool's configuration.
The app deliberately reads the tools' stores and does not act as a chat client.

## Phase 4 — Development ecosystem _(mostly complete)_

- **Done:** winget packages (list/upgrade/uninstall/search/install), Docker
  detection/containers/start/stop, local database discovery + browsing + SQL console +
  export/import, saved database connections with vault-backed passwords, runtime detection
  (14 tools), startup profiles with dependency-aware start/stop, activity and log centre,
  WSL status/actions, hosts/environment/startup management, Notepad.
- **Not started:** Chocolatey and Scoop providers. winget is the only package manager;
  the other two are neither detected nor driven.

**Acceptance:** detects databases and containers; lists packages; executes supported
provider operations; profiles start/stop with correct partial-failure reporting. **Met for
winget, Docker, databases and profiles; provider coverage is winget-only.**

## Phase 5 — Doctor and polish _(in progress)_

- **Done:** real Windows diagnostics (9 probes + VSCode probes), read-only fixes gated in
  Rust, tray, notifications, configuration backup/restore, Settings rebuild, NSIS installer
  built, release exe launched.
- **Outstanding:** installer install/upgrade/uninstall validation on clean Windows 10 and
  11 machines; a Windows setup script; visual inspection of several redesigned screens;
  remaining Homebrew-oriented UI copy; frameless custom titlebar; dev certificates and
  firewall rules for dev ports; service start-type/recovery controls; Chocolatey/Scoop.

**Acceptance:** diagnostics reflect real system state; recovery works; monitoring is
resource-conscious; settings persist; backups restore; installer works; no critical
security/lifecycle issues. **Installer validation and visual verification are the gaps.**

## Cross-phase rules

1. One module at a time: inspect → interface → Rust → frontend → persistence → errors →
   tests → verify on Windows → document.
2. Update `docs/IMPLEMENTATION_STATUS.md` after every task, with honest status
   (`Not Started / In Progress / Blocked / Implemented / Tested / Verified on Windows`).
3. Never replace real behaviour with mock data to make the UI look finished.
4. Record architectural changes in `docs/DECISIONS.md`.
