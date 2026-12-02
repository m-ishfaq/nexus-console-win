# Repository Audit — Nexus Console (upstream: xDAnkit/Nexus-Console)

Audited at commit cloned on 2026-11-24. This document records what the code actually
does, not what the README claims. It is the source material for every other Phase 0
document.

> **Historical snapshot.** This audit describes the upstream macOS/Homebrew codebase as it
> was at clone time. The Windows fork has since implemented the platform boundary and most
> of Phases 1–4; for current behaviour use [ARCHITECTURE.md](ARCHITECTURE.md) and
> [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md). Statements below about missing
> features (project manager, containers, databases, package providers, …) are no longer
> true of the current tree.

## 1. What the application is today

Nexus Console is a **single-window macOS menu-bar utility** that fronts Homebrew:

| Concern       | Implementation                                                                                                                |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| Desktop shell | Tauri 2                                                                                                                       |
| Frontend      | React 19 + TypeScript + Vite 8 + Tailwind v4 (CSS-first tokens)                                                               |
| State         | React Query (server/Rust data) + Redux Toolkit (UI/intent)                                                                    |
| Backend       | Rust 2021, Tokio (Tauri async runtime), Serde                                                                                 |
| Persistence   | `tauri-plugin-store` JSON files owned by the frontend; `rusqlite` (bundled) used **read-only** against VSCode's `state.vscdb` |
| Terminal      | xterm.js 6 frontend + `portable-pty` 0.9 in Rust                                                                              |
| Automation    | A 5-minute-tick daemon thread (`doctor/scheduler.rs`)                                                                         |
| Network       | None of its own. All network access is Homebrew's.                                                                            |

It is **not** a general developer-environment manager today. There is no project manager,
no AI-tool manager, no container manager, no database manager, no package-provider
abstraction (Winget/Chocolatey/Scoop), no process supervision, and no SQLite application
database.

## 2. Surface area

- Frontend: 250 files under `src/`.
- Rust: 95 files/artifacts under `src-tauri/` (35 `.rs` files, ~6.7k lines excluding tests).
- 4 feature modules, defined in one registry (`src/shared/modules/modules.config.ts`):
  `homebrew` (Services / Packages / Sessions), `ports`, `doctor`, `claude` (Claude Chats).
- Settings is deliberately outside every module and always reachable.

### Frontend structure (as found)

```
src/
├── app/                 App, Bootstrap, MainView (lazy tabs), providers, store, queryClient
├── features/            archiver, doctor, packages, ports, services, sessions, settings, terminal
├── shared/
│   ├── brew/            reconcile(), schemas, hooks (the Services view-model)
│   ├── layout/          AppShell, Sidebar, ActivityBar, ThemeToggle
│   ├── modules/         module registry + selectors
│   ├── state/           Redux slices + persist listeners
│   ├── tauri/           THE IPC boundary: invoke.ts / events.ts / schemas.ts / commands.ts
│   └── ui/              Button, DataTable, Dialog, StatusChip, EmptyState, …
└── styles/              index.css + theme.css (semantic design tokens)
```

It is already feature-based and largely platform-agnostic. **This is the reusable asset.**

### Rust structure (as found)

```
src-tauri/src/
├── lib.rs               plugin registration, managed state, handler list, window/tray contract
├── main.rs              windows_subsystem attribute already present
├── context.rs           machine discovery (brew prefix/bin/version)
├── brew.rs              run_brew(), brew stderr classification
├── settings.rs          read the frontend's settings.json for tray/scheduler
├── session.rs           ephemeral services started this session
├── quit.rs              stop session services on exit
├── pty.rs               portable-pty sessions + xterm Channel streaming
├── tray.rs              menu-bar icon + service checklist menu
├── error.rs             AppError → {kind,message,detail}
├── commands/            context, services, packages, ports, doctor, archiver, vscode
├── doctor/              probe engine + claude/vscode/browser/ollama/system/deepscan probes
└── util/                launchctl, lsof, ps, plist, validate
```

## 3. The IPC contract (the spine — must not be broken)

Every OS operation crosses exactly one boundary:

1. `src-tauri/src/commands/<domain>.rs` — `#[tauri::command]`, returns `AppResult<T>`,
   DTOs `#[serde(rename_all = "camelCase")]`.
2. `src-tauri/src/lib.rs` — `generate_handler![…]`.
3. `src/shared/tauri/commands.ts` — `CMD` constants (no raw invoke strings).
4. A zod schema mirroring the DTO field-for-field.

`src/shared/tauri/invoke.ts` is the only module that imports `@tauri-apps/api/core`.
Errors serialise to `{kind, message, detail}`; React Query toasts them centrally.

**Implication for Windows:** the frontend does not care how data is produced. A Windows
backend that returns the same DTOs can drive the existing UI without a frontend rewrite.
That is the cheapest path to a working Windows build.

### Full command surface (49 commands)

`confirm_bulk`, `trust_tap`, `get_app_context`, `doctor_scan`, `doctor_deep_scan`,
`doctor_cancel_deep_scan`, `doctor_fix`, `doctor_journal`, `doctor_export`,
`claude_installed`, `claude_projects`, `claude_sessions`, `claude_archive`,
`claude_archive_files`, `claude_archived`, `claude_restore`, `claude_delete`,
`claude_delete_live`, `claude_settings`, `claude_set_retention`,
`vscode_cleanup_orphans`, `vscode_vacuum`, `list_services`, `start_service`,
`stop_service`, `restart_service`, `set_link_intent`, `install_formula`,
`search_formulae`, `formula_versions`, `uninstall_formula`, `list_ports`,
`kill_process`, `list_packages`, `packages_outdated`, `package_dependents`,
`upgrade_package`, `upgrade_all`, `package_info`, `update_homebrew`, `pty_open`,
`pty_write`, `pty_resize`, `pty_kill`, `set_tray_title`, `set_tray_services`.

## 4. Platform coupling — the actual Windows blockers

### 4.1 Unix-only Rust (hard compile blockers)

| File                              | Coupling                                                                    |
| --------------------------------- | --------------------------------------------------------------------------- |
| `src-tauri/src/pty.rs`            | `std::os::unix::io::RawFd`, `libc::poll`, `libc::kill(-pgid, SIGHUP)`       |
| `src-tauri/src/commands/ports.rs` | `libc::SIGTERM` / `SIGKILL` / `kill` / `EPERM`, `osascript` sudo escalation |
| `src-tauri/src/doctor/probes.rs`  | `libc::statvfs`, `libc::getloadavg`                                         |
| `src-tauri/Cargo.toml`            | `libc = "0.2.186"` as an unconditional dependency                           |

### 4.2 macOS-only shell-outs (compile fine, fail at runtime)

`brew`, `launchctl`, `lsof`, `ps`, `osascript`, `open`, `tail`, `find`, `du`, `pmset`,
`sysctl`, `tmutil`, `defaults`, `kill`. Used across `brew.rs`, `commands/*`,
`doctor/*`, `util/*`.

### 4.3 macOS-only filesystem assumptions

- `doctor/paths.rs`: `~/Library/Application Support/Code/User`, `~/.vscode/extensions`,
  `~/.claude/projects`, `~/claude-history-archive`.
- `context.rs`: `/opt/homebrew`, `/usr/local`, `HOMEBREW_PREFIX`.
- `pty.rs` `resolve_command`: `$SHELL`, `-l` login shell, `/opt/homebrew/bin/*` clients.
- `tray.rs`: `icon_as_template(true)` (a macOS menu-bar concept).

### 4.4 Packaging / build config

- `tauri.conf.json` `bundle.targets = ["dmg", "app"]` and `bundle.macOS.*` — invalid on
  Windows. Needs a `tauri.windows.conf.json` overlay (NSIS/MSI).
- `titleBarStyle: "Overlay"` + `hiddenTitle: true` are macOS window chrome; tolerated but
  should be overridden per-platform.
- `scripts/setup.sh` is macOS-only (Xcode CLT, brew, rustup via bash).
- `.github/workflows/*` — audit below.

### 4.5 Already Windows-ready

- `main.rs` already has `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- `portable-pty` 0.9 supports ConPTY on Windows.
- Tauri plugins in use (`single-instance`, `store`, `window-state`, `notification`,
  `dialog`) are all cross-platform.
- `rusqlite` is bundled (no system SQLite dependency).
- The frontend has no macOS-only JS APIs; it talks only to Tauri commands.

## 5. Functionality that works and is worth reusing

| Component                                              | Reuse verdict                                             |
| ------------------------------------------------------ | --------------------------------------------------------- |
| `shared/ui/*` design system                            | Reuse as-is (Tailwind tokens, cva variants)               |
| `shared/tauri/*` IPC boundary + schemas                | Reuse; extend with new DTOs                               |
| `AppShell`, `Sidebar`, module registry                 | Reuse; adapt labels for Windows modules                   |
| `pty.rs` PTY manager shape                             | Reuse; replace the Unix read loop + kill                  |
| `doctor` probe engine (`Probe`, `Platform`, `Finding`) | Reuse the engine; add Windows probes                      |
| `AppError` model                                       | Reuse                                                     |
| `settings.rs` / tray                                   | Reuse; gate macOS-only bits                               |
| `doctor/claude.rs` archiver                            | Reuse with a Windows `paths.rs` (`%USERPROFILE%\.claude`) |
| `doctor/vscode.rs`                                     | Reuse logic; platform-specific paths and process control  |
| `brew.rs`, `commands/services.rs`, `packages.rs`       | macOS-only; Windows needs new providers                   |

## 6. Existing bugs / debt observed (do not "fix" silently in Phase 0)

- `commands/packages.rs` hardcodes `/opt/homebrew/bin/brew` in an ignored test.
- `doctor/paths.rs` comment says Windows twins "land behind the same fns" — not done.
- `doctor/windows.rs` is an empty probe stub; `mod.rs` registers it, which proves the
  platform filter works only in one direction until real Windows probes exist.
- README/`CLAUDE.md` described a macOS-only product at audit time. They have since been
  rewritten for the Windows-first fork; this audit remains the historical record.
- CI was macOS-only at audit time (see §7); a Windows job has since been added.

## 7. Build and CI

- `npm run typecheck` → `tsc --noEmit`
- `npm run lint` → `oxlint src`
- `npm test` → `vitest run` (node environment, pure logic)
- `cargo clippy --all-targets -- -D warnings`, `cargo test`
- Lefthook pre-commit/pre-push mirrors these.
- GitHub Actions ran the same set **on macOS runners only** at audit time. The current
  workflow also has a `windows` job (`.github/workflows/ci.yml`).

## 8. Conclusion

The frontend is portable. The backend is a macOS/Homebrew adapter, not a platform
abstraction. Phase 0 therefore has two jobs:

1. **Split the backend behind a platform boundary** so the same DTOs can be produced on
   Windows, and the Unix code is compiled only on Unix.
2. **Prove the existing app builds and launches on Windows** before any product feature
   work begins.
