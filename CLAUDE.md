# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

**Nexus Console** — a Windows-first desktop developer-environment manager: Tauri 2 (Rust) +
React 19 + Vite + Tailwind v4. It fronts Windows services and XAMPP, winget packages, ports
and processes, projects (supervised with Job Objects), Docker, WSL, local databases, the
hosts file / environment / startup entries, an embedded ConPTY terminal, and **Nexus
Doctor** (read-only machine-health probes plus the Claude chat Archiver).

The upstream app was a macOS/Homebrew menu-bar utility. This fork keeps the macOS code
paths compiled and gated, but Windows is the primary target: Windows 10 1809+/11 x64,
single window (`main`) plus a system-tray icon, no backend, no network API.

> **Ignore stack-specific `.claude/rules/*`.** Those files are auto-loaded but describe a
> _different_ project (Nexus ERP — NestJS, Prisma, MUI, `server/` + `nexus-fe/`, none of which
> exist here). Only their generic parts (YAGNI/reuse, code size, quality gates) transfer. Same for
> the `.claude/agents` and skills aimed at that ERP. `PRODUCT.md` is this repo's real design brief.

## Commands

Package manager is **npm** (`package-lock.json` is the CI lockfile; CI runs `npm ci`). A
tracked `pnpm-lock.yaml` also exists — don't commit lockfile churn from mixing the two.
Tauri's `beforeDevCommand`/`beforeBuildCommand` invoke npm, so npm is the default path.

```bash
npm install          # install JS dependencies
npm start            # the app (= tauri dev, vite on :1420); npm run dev is browser-only, IPC calls fail
npm run release      # = tauri build → NSIS installer (Windows) / .app + .dmg (macOS)

npm run typecheck    # tsc --noEmit
npm run lint         # oxlint src   (not eslint)
npm run format       # prettier --write .
npm test             # vitest run
npx vitest run src/shared/brew/reconcile.test.ts     # single file
npx vitest run -t "reconcile merges intent"          # single test by name

cargo fmt    --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test   --manifest-path src-tauri/Cargo.toml
cargo test   --manifest-path src-tauri/Cargo.toml validate::   # single module
```

`npm run setup` runs `sh scripts/setup.sh`, the **upstream macOS bootstrap** (Xcode CLT,
Homebrew, rustup). It is not a Windows installer; on Windows install Node 22.12+, rustup
with the MSVC toolchain, and VS 2022 Build Tools with "Desktop development with C++"
manually. `npm run setup:check` is the report-only variant (macOS).

Git hooks (lefthook): **pre-commit** = oxlint + prettier + `cargo fmt --check` on staged files;
**pre-push** = typecheck, vitest, clippy `-D warnings`, cargo test. CI runs the same set on
macOS **and** Windows (`.github/workflows/ci.yml` has `frontend`, `rust`, and `windows`
jobs). `.lefthookrc` puts `~/.cargo/bin` on PATH so GUI git clients work. Emergency bypass:
`LEFTHOOK=0`.

## Architecture

### The IPC boundary is the spine

`src/shared/tauri/invoke.ts` is the **only** module that imports `@tauri-apps/api/core`. Everything
crosses through `ipc(cmd, args, zodSchema)` (validates the Rust response) or `ipcVoid` (mutations).

Adding or changing a command touches **four** places, all of which must agree:

1. `src-tauri/src/commands/<domain>.rs` — `#[tauri::command]`, returns `AppResult<T>`; DTOs are
   `#[serde(rename_all = "camelCase")]`.
2. `src-tauri/src/lib.rs` — register in `generate_handler![...]`.
3. `src/shared/tauri/commands.ts` — add the name to `CMD` (no raw invoke strings anywhere).
4. A zod schema mirroring the Rust DTO field-for-field (`shared/tauri/schemas.ts`,
   `shared/brew/schemas.ts`, or `features/<domain>/api/*.schema.ts`).

Errors: Rust `AppError` serializes to `{kind, message, detail}` → `IpcError` on the JS side.
`app/queryClient.ts` toasts every query/mutation failure centrally — except `kind: 'cancelled'`
(a dismissed native confirm) and mutations flagged `meta.silent` (bulk ops toast once, aggregated).
Streaming commands emit events instead of returning (`doctor://finding`, `doctor://progress`,
PTY output); subscribe via `useIpcEvent`.

New Tauri API surface also needs its permission in `src-tauri/capabilities/default.json` —
`core:default` is read-only, so e.g. `window.show()` required `core:window:allow-show`.

### Rust layout

```
src-tauri/src/
├── lib.rs               plugin registration, managed state, generate_handler!, window/tray contract
├── commands/            thin #[tauri::command] wrappers + serde DTOs (one file per domain)
├── doctor/              probe engine, Claude/VSCode probes, Windows probes, scheduler
├── platform/
│   ├── mod.rs           platform selection
│   ├── unix.rs          Unix-only primitive shims
│   └── windows/         the Windows OS boundary: processes, ports, services, packages,
│                        supervisor (Job Objects), metrics, hosts, env, startup, wsl, elevate
├── util/                macOS helpers (lsof, ps, launchctl, plist) + validate
├── brew.rs, context.rs  Homebrew discovery (macOS paths; compiles on Windows, gated)
├── pty.rs               portable-pty sessions + xterm Channel streaming
├── tray.rs              system-tray icon + service/profile menu
└── settings.rs, session.rs, quit.rs, project.rs
```

There are no `modules/` or `integrations/` directories. Domain logic lives in
`commands/`, `doctor/`, and `platform/`.

### State: two systems, no overlap

- **React Query** — everything from Rust (services, packages, ports, doctor findings). Defaults in
  `app/queryClient.ts` (2s stale, refetch-on-focus, retry 1).
- **Redux Toolkit** — UI + user intent only: `ui`, `settings`, `serviceIntent`, `terminals`,
  `sessions`, `projects`, `notepad`. `rootReducer`/`RootState` live in `shared/state` (nothing
  imports upward from `app/`). Persistence is listener middleware → `tauri-plugin-store` JSON
  files (`*Persist.ts`), hydrated once in `app/Bootstrap.tsx` (kicked at module scope so disk IO
  overlaps JS parse).

Persistence is **not** an application SQLite database. Frontend-owned state is written by
`tauri-plugin-store` (`settings.json`, `projects.json`, `services.json`, `sessions.json`,
`notepad.json`); profiles are written by Rust (`profiles.json`, temp-then-rename). All live
in the app's Tauri data directory (`%APPDATA%\com.vss.nexusconsole` on Windows). Rust also
writes `activity.jsonl`, `logs/` and `backups/` there. `rusqlite` is used only against the
user's own SQLite files (read-only for browsing, read-write for the SQL console). Saved
database passwords live in Windows Credential Manager / macOS Keychain via `keyring`.

The Services tab's view model is `reconcile(managed, brewList, intent)` in `shared/brew/reconcile.ts`
— on macOS brew is the truth for started/stopped, but a started-yet-unhealthy service renders as
`starting`, not green. On Windows the live service list (SCM + XAMPP) is the truth, and missing
pinned entries are pruned (`keepMissing = false`).

### Startup / window contract (fragile — read before touching)

The window is `visible: false` in `tauri.conf.json`; `index.html` sets `data-theme` in a pre-module
script; `Bootstrap.tsx` paints the splash then calls `showMainWindow()`. `tauri-plugin-window-state`
is registered with `StateFlags::all() & !VISIBLE` — restoring VISIBLE would re-show the window early
and reintroduce the white flash. Closing the window hides to the tray (services keep running); real
quit (`ExitRequested`) kills PTYs, shuts down the project supervisor, and stops explicitly-unlinked
services. A second launch focuses the existing instance (`tauri-plugin-single-instance`).

### Rust conventions

- Never build a shell string: `run_brew(bin, &["services", "start", name])`, with formula names
  through `util::validate::validate_formula`. `HOMEBREW_NO_AUTO_UPDATE=1` on every call.
- On Windows, system reads use **fixed PowerShell scripts** with pure text/JSON parsers — never
  interpolate frontend input into a script. Every spawned process uses `CREATE_NO_WINDOW`
  (`commands::hidden_command`).
- `BrewLock` serializes brew mutations; `ServicesCache` caches `brew services list --json` (~1.6s)
  keyed on TTL + the launchctl pid map — **every write command must `invalidate()` it**.
- Commands that shell out are `async` + `spawn_blocking` (`commands::blocking`) — a sync command
  freezes the UI on the 4s poll.
- Destructive mutations gate on `commands::confirm_action` (native dialog, parented to the main
  window) _in Rust_, so the frontend cannot bypass the confirm. `confirm_bulk` is the FE-callable
  variant returning a bool.
- Project dev servers run inside a Windows Job Object (`platform/windows/supervisor.rs`): created
  suspended, assigned, resumed, stopped with `TerminateJobObject`, `KILL_ON_JOB_CLOSE` so quitting
  Nexus leaves nothing behind. PID alone is never proof of ownership.
- Doctor probes are **strictly read-only and must never wake a daemon** (querying watchman starts
  it). Mutations only via explicit `doctor_fix`/`vscode_*` commands. Every `Finding` carries an
  honest `Tag` (`speed`/`storage`/`info`) — never claim disk cleanup makes a machine faster.
- The Doctor **scheduler** (daily auto-archive + VSCode cleanup while in the tray) is registered
  only on non-Windows builds (`#[cfg(not(windows))]` in `lib.rs`); Windows Doctor runs through
  `doctor_scan`/`doctor_deep_scan`.

### Frontend structure & styling

`src/features/<domain>/{api,components,pages}` + `src/shared/{brew,lib,state,tauri,ui,layout,modules}`.
Folder-per-component (`Name.tsx` + `index.ts`, plus `.types.ts`/`.styles.ts`/`.config.ts`/`.test.ts`
only when needed), **named exports only**, `@/` → `src/`.

Pages are lazy per tab (`app/MainView.config.ts`) and the terminal drawer is lazy behind a gate that
sits _outside_ the lazy component. Barrel imports that would chain a whole feature graph into the
initial chunk are deliberately deep-imported instead — the comments in `App.tsx` mark them; check
the build for `INEFFECTIVE_DYNAMIC_IMPORT` before "fixing" one back to a barrel.

The module registry (`shared/modules/modules.config.ts`) is the single source of sidebar tabs,
the first-run picker and Settings → Features. `settings` belongs to no module and stays reachable.
Modules with `requires` are hidden until their tool is installed; `windowsOnly` modules (WSL,
System) are hidden on macOS.

Styling is Tailwind v4 CSS-first: semantic tokens in `src/styles/theme.css` (`bg-canvas`, `text-fg`,
`border-border`, `text-accent`, status ramp), dark mode via `[data-theme='dark']` var overrides —
**never hardcode a hex, and don't scatter `dark:` utilities**. Component variants use `cva`
(`Button.styles.ts`). Dark mode is flat: 1px borders and tonal surfaces, no shadows. React Compiler
is on (Babel plugin) — don't hand-add `useMemo`/`useCallback` for memoization alone.

### Tests

Vitest runs in a **node** environment (no jsdom) — tests cover pure logic: schemas, reconcile,
formatters, power-state, report helpers. Rust logic lives in `#[cfg(test)] mod tests` next to the
code, with real command output captured in `fixtures/` for the parsers (`brew`, `lsof`, `ps`,
`launchctl`, `winget`). Tests that hit real brew/Docker/VS Code are `#[ignore]`d.

## Reference docs

`PRODUCT.md` (design principles / anti-references — the bar for any UI change),
`docs/ARCHITECTURE.md` (layers, process model, persistence), `docs/DECISIONS.md` (why the
backend looks like this), `docs/WINDOWS_COMPATIBILITY.md` (platform matrix and primitives),
`docs/IMPLEMENTATION_STATUS.md` (honest per-feature status and known limitations),
`docs/STORAGE.md` (this machine's D:-drive build layout).
