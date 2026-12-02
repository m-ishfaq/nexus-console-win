# AGENTS.md — Nexus Console

Persistent working agreement for coding agents. Read this before changing code.
The full implementation brief lives in `docs/` (`IMPLEMENTATION_ROADMAP.md`,
`ARCHITECTURE.md`, `WINDOWS_COMPATIBILITY.md`, `DECISIONS.md`).

## What this project is

A local-first developer environment manager. The upstream app is a macOS Homebrew
utility; this fork adds Windows support. Frontend: React 19 + TypeScript + Vite.
Backend: Rust + Tauri 2. One process, one window, no network API of its own.

## Architecture rules

1. **The IPC boundary is the spine.** All OS access goes through typed Tauri commands.
   Changing a command touches four places: `src-tauri/src/commands/<domain>.rs`,
   `src-tauri/src/lib.rs` (`generate_handler!`), `src/shared/tauri/commands.ts`, and a
   zod schema mirroring the DTO.
2. **Platform differences live in Rust.** `src-tauri/src/platform/` is the OS boundary.
   Do not scatter `#[cfg(target_os = …)]` through domain modules; put OS primitives in
   `platform/` and keep DTOs platform-independent.
3. **Preserve macOS behaviour.** macOS-only internals are compiled on Windows for
   command-surface stability, gated by `cfg_attr(windows, allow(dead_code))`. Do not
   delete macOS paths to "simplify".
4. **No fabricated data.** If a capability doesn't exist on a platform, return a typed
   `AppError` — never mock data or empty success to make the UI look finished.
5. **Frontend conventions:** folder-per-component, named exports only, `@/` → `src/`,
   semantic Tailwind tokens (no hardcoded hex), React Compiler is on (no manual
   `useMemo` for memoisation alone).

## Safety rules

- Never signal PID < 2 or the Nexus process itself.
- Track ownership of processes Nexus starts; PID alone is not proof of ownership.
- Require confirmation for destructive actions; confirmation gates live in Rust.
- Never modify PATH, services, or third-party configuration silently.
- Back up before destructive file operations. Never read or print credentials.
- Standard user by default; elevate per action only, after the refused action (one UAC
  prompt, never a persistent elevated process — see `platform/windows/elevate.rs`).

## Windows specifics

- Toolchain: Rust (MSVC) on `D:\BuildTools`; `RUSTUP_HOME=D:\nexus-console-data\rustup`.
- Build artifacts go to `D:\nexus-console-data\cargo-target` via project `.cargo/config.toml`
  (git-excluded). `node_modules` is a junction to `D:\nexus-console-data\node_modules`.
  See `docs/STORAGE.md`.
- System reads use PowerShell (`Get-NetTCPConnection`, `Get-CimInstance Win32_Service`,
  …) with pure text/JSON parsers. Fixed scripts only — never interpolate frontend input.
- Every process spawned by the GUI must use `CREATE_NO_WINDOW`.

## Development workflow

After each change:

```bash
pnpm typecheck && pnpm lint && pnpm test
cd src-tauri && cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Then update `docs/IMPLEMENTATION_STATUS.md` with the honest status
(`Not Started / In Progress / Blocked / Implemented / Tested / Verified on Windows`).

**Packaging.** `pnpm tauri build` is the one command that builds the frontend,
embeds it, and writes the installer. It depends on `src-tauri/Cargo.toml`
defining `custom-protocol` (default-on): the `tauri` build script derives
`dev = !custom-protocol`, so without that feature the window loads `devUrl`
and shows `ERR_CONNECTION_REFUSED` for localhost — even in a release build.
A bare `cargo build --release` then works too, but only with a fresh `dist/`.
Use `cargo check/clippy/test` for verification.

**Single instance.** The app stays alive in the tray when the window is
closed, and a second launch just focuses it — quit from the tray before
running a newly built exe, or you will keep seeing the old build.

Never claim a feature works without verifying it. If a tool or API is unavailable for
testing, say so explicitly and record the missing verification.
