# Nexus Console

Your Windows dev setup, in one window.

![Free](https://img.shields.io/badge/100%25-Free-brightgreen?style=for-the-badge)
![No ads](https://img.shields.io/badge/Ads-None-blue?style=for-the-badge)
![No tracking](https://img.shields.io/badge/Tracking-None-blueviolet?style=for-the-badge)
![Offline](https://img.shields.io/badge/Your%20data-Stays%20on%20your%20PC-orange?style=for-the-badge)
![MIT license](https://img.shields.io/badge/License-MIT-lightgrey?style=for-the-badge)

|                                                                 |                                                                                   |
| :-------------------------------------------------------------- | :-------------------------------------------------------------------------------- |
| ✅&nbsp;&nbsp;**Free&nbsp;to&nbsp;use**&nbsp;&nbsp;&nbsp;&nbsp; | Every feature. No paid tier, no trial, no locked buttons.                         |
| ✅&nbsp;&nbsp;**No&nbsp;ads**&nbsp;&nbsp;&nbsp;&nbsp;           | Nothing is sold to you inside the app. Ever.                                      |
| ✅&nbsp;&nbsp;**No&nbsp;tracking**&nbsp;&nbsp;&nbsp;&nbsp;      | No analytics, no telemetry, no account, no server. Your data is never sent to us. |

> No accounts, no telemetry, no cloud. The app only talks to the tools on your machine —
> and to a database server you explicitly connect to.

Nexus Console is a local-first developer environment manager for Windows. It fronts the
tools you already have — Windows services and XAMPP, winget packages, Docker, WSL, local
databases, projects and AI coding agents — and puts them behind one window. No more
remembering ten commands. Click a button instead.

Built with Tauri 2 (Rust) + React 19. Targets **Windows 10 1809+ and Windows 11 (x64)**.
The upstream macOS/Homebrew code paths are preserved, but Windows is the primary target
of this fork. See [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) for what
has actually been verified on Windows.

## Why you'll like it

- **Free, ad-free, and private.** See above. That is the whole deal, no asterisk.
- **Light on resources.** Native Rust core, one small window, lives in the system tray.
- **Pick what you need.** Turn modules on or off in Settings. The app hides what you don't use.

## What's inside

The app is split into areas. Most are optional modules you can turn on or off.

### Dashboard

Live CPU, memory, disk, process, listener and service counts as a compact meter row, each
with a sparkline of its recent history, beside a divided services list and a quick-action
rail. Runtime versions (Node, Python, PHP, Git, Rust, …) follow below. Cards can be dragged
into your preferred order and stay there. This is the landing page.

### Projects and Profiles

- **Projects** detects the kind of project (Vite, Next, Laravel, plain Node, …), its
  package manager and dev command, then launches it under a Windows **Job Object** so
  Stop kills the whole process tree and nothing unrelated. Live output, an editable dev
  command, a live port, git status and open-in-browser/IDE are built in.
- **Profiles** start a group of projects and services in dependency order, and stop them
  in reverse. A shared service stays up when another running profile still needs it.

### Services and Packages

- **Services** lists development-relevant Windows services from the Service Control
  Manager plus XAMPP's Apache/MySQL, with real state, dependencies and start/stop/
  restart. A refused action can be retried once through UAC.
- **Packages** lists what winget has installed, marks what is outdated, and upgrades or
  uninstalls by winget id. Uninstall is confirmation-gated in Rust.

### Ports and Processes

See which process is listening on which port, group the sockets by process, and kill the
stuck one by PID. The Processes page shows CPU, memory, uptime, parent process, path and
command line, with an End task action. Nothing runs in the background.

### Docker

Engine state, CLI and Compose versions, and every container. Start/stop a container
(Stop is confirmation-gated). When the engine is stopped, the CLI's own message is shown
instead of a fake empty list.

### Databases

- Every local SQLite file discovered under your user folders, plus databases inside local
  MySQL/MariaDB and MongoDB servers. PostgreSQL is reachable through a saved connection.
- Read-only browsing: tables → rows, with NULLs distinguished and truncation noted.
- A SQL console for SQLite and MySQL, and export/import for SQLite, MySQL and MongoDB
  (PostgreSQL export needs `psql`, so it refuses rather than writing a half dump).
  Destructive statements are confirmed natively in Rust before they run.
- Saved remote connections (MySQL, PostgreSQL, MongoDB) keep the password in Windows
  Credential Manager — never in a JSON file and never returned over IPC. PostgreSQL
  connections browse tables and rows through the protocol client, with no `psql` needed.

### Vault

- Logins, API keys and URLs in one searchable list: title, username, password, URL, notes
  and tags.
- Each password is held by **Windows Credential Manager** (macOS Keychain on the upstream
  build), keyed by entry id; the list never receives a password, only whether one exists.
- Reveal for 15 seconds or copy with a 30-second clipboard auto-clear. Passwords copied this
  way are marked sensitive so Windows keeps them out of clipboard history and cloud sync.
- A local generator with adjustable length and uppercase/lowercase/numbers/symbols.
- Encrypted export/import (Argon2id + AES-256-GCM under a passphrase you choose) for backup
  and moving to another machine.

### App lock (optional)

Turn it on in Settings to require a password (or Windows Hello) before the app-wide destructive actions: ending
a process, stopping or restarting a service, upgrading or uninstalling software, deleting a
profile, restoring configuration, editing hosts, setting/deleting environment variables,
changing PATH, toggling a startup program, running a Doctor fix, clearing VS Code caches,
deleting chats or changing retention, deleting or revealing vault entries, importing/exporting
the vault, running destructive SQL, importing a database, deleting a saved connection,
stopping a container, and terminating/shutting down WSL. The exact list is shown in Settings
and comes from the Rust guard, so the UI cannot list something that is not actually enforced.

Choose how long one unlock lasts — every action (default), 1/5/15 minutes, or until Nexus
quits. Pick either a **password** or **Windows Hello** (PIN, fingerprint or face) as the
method; you can switch later in Settings after proving the current method. A password lock
writes only an Argon2id salt and hash — the password itself is never stored. A Windows Hello
lock stores no secret at all: Nexus asks Windows to verify you and only receives a yes/no
result, so your PIN and biometrics never leave the OS. This is a **convenience gate, not disk
encryption**: it keeps someone at an already-open window out of destructive actions, but it
does not scramble files and cannot defend against access to your Windows account.

### Agents Chat

One list of conversations from Claude Code, OpenCode, Qoder, Freebuff and Cursor, with a
read-only transcript per chat. The app reads each tool's local store; it does not pretend
to be a chat client.

### Doctor

Read-only health checks for Windows: memory pressure, power plan, startup items, pending
reboot, Defender, Developer Mode, long-path support, Fast Startup, physical-disk health,
disk free space, VS Code cache/orphan checks and more. Probes only read. Fixes only happen
when you press the button, and destructive ones are confirmed in Rust.

### System

- **Hosts file** editor that preserves the file's encoding byte-for-byte and backs it up
  before writing.
- **Environment / PATH** manager that reads `HKCU\Environment` with value kinds, so
  `REG_EXPAND_SZ` stays expandable, and snapshots the key before every change.
- **Startup programs** from the current user's `Run` key, toggled reversibly. Machine-wide
  entries are listed read-only.

### Files

A Windows drive and file browser. Pick a drive from the rail or a quick-access place
(Home, Desktop, Downloads, Documents, Pictures), sort by name, date, type or size, and
open, reveal, copy the path of, rename or delete items. Delete needs one confirmation for
the whole selection, moves the items to the Recycle Bin, and is refused in system folders
such as `C:\Windows`. The filter box searches the current folder; the
**This folder / Subfolders** button switches it to a recursive search that reports what it
scanned and stops at a safe limit. A preview pane shows images and text files. The folder
list re-reads itself when you return to the window, so changes made in Explorer appear
without a manual refresh. Read-only properties and **Open PowerShell here** sit in the
toolbar. The same page holds a temp-folder clean-up panel that lists reclaimable folders
by size and deletes only what you tick.

### WSL

Lists Linux distros with state and version, starts/terminates them, and opens the in-app
terminal inside a distro. Windows-only; hidden elsewhere.

### Notepad

A plain-text editor that detects UTF-8 (with or without BOM) and UTF-16 LE/BE, preserves
line endings, refuses files over 8 MB and opens non-UTF-8 files read-only instead of
mangling them. Find/replace, zoom, word wrap and keyboard shortcuts included.

### Terminal, tray and notifications

A real ConPTY terminal (PowerShell 7 when installed, else Windows PowerShell) in a
drawer. Closing the window hides the app to the system tray and keeps services running;
use **Quit Nexus** at the bottom of the sidebar (or Ctrl+Shift+Q) to exit fully.
Desktop notifications are available.

## Requirements

- Windows 10 1809+ or Windows 11, x64.
- [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (present on
  current Windows; the NSIS installer bootstraps it if missing).
- **Node.js 22.12 or newer** and npm (or pnpm).
- **Rust via [rustup](https://rustup.rs)** with the MSVC toolchain — not a standalone
  installer. Tauri needs `rustfmt` and `clippy` for the git hooks.
- **Visual Studio 2022 Build Tools** with "Desktop development with C++" (MSVC + Windows
  SDK). The Windows SDK still installs on `C:` even if the Build Tools go elsewhere.
- Git.

Optional, detected at runtime: winget, Docker Desktop, WSL, XAMPP, MySQL/MariaDB, MongoDB,
PostgreSQL, and the AI coding agents (Claude Code, OpenCode, Qoder, Freebuff, Cursor).

> There is **no Windows setup script yet**. `scripts/setup.sh` is the upstream macOS
> bootstrap (Xcode CLT, Homebrew, rustup) and is not used on Windows. Install the
> prerequisites above, then run `npm install`.

## Install and run

```powershell
git clone <this-repo> windows-mgmt-sys
cd windows-mgmt-sys
npm install
npm start
```

`npm start` runs `tauri dev` (Vite on :1420 plus the Rust app). `npm run dev` starts Vite
in a browser only — most features will fail there because they need Rust.

### Using pnpm

pnpm works too, and it is faster. Install it first if you don't have it:

```powershell
npm install -g pnpm     # or: corepack enable pnpm
```

Then:

```powershell
pnpm install
pnpm start              # runs the app
pnpm release            # build the NSIS installer
```

Pick one package manager and stick with it. Both `package-lock.json` and `pnpm-lock.yaml`
are in the repo, and switching back and forth just creates noise in your diffs. CI uses
npm.

### Build an installer

```powershell
npm run release
```

The NSIS installer is written to
`src-tauri/target/release/bundle/nsis/` — or, on this machine, to
`D:\nexus-console-data\cargo-target\release\bundle\nsis\Nexus Console_0.2.0_x64-setup.exe`
because `.cargo/config.toml` redirects the target directory (see
[docs/STORAGE.md](docs/STORAGE.md)). The build embeds the frontend; it does not need a
dev server. The installer is current-user, with a WebView2 bootstrapper when needed.

> The app is single-instance and stays alive in the tray. Quit it from the sidebar's
> **Quit Nexus** button (or the tray menu) before launching a newly built exe, or you will
> keep seeing the old build.

## Everyday commands

```powershell
npm start               # develop (Tauri + Vite)
npm run release         # production build + NSIS installer
npm test                # vitest
npm run typecheck       # tsc --noEmit
npm run lint            # oxlint
npm run format          # prettier
cargo test   --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

Git hooks (lefthook) run lint, format and `cargo fmt --check` on commit, then typecheck,
tests, clippy and `cargo test` on push. CI runs the same set on macOS **and** Windows.

## Where your data lives

- Settings, projects, sessions, service intent and the Notepad buffer are JSON files
  written by `tauri-plugin-store`; profiles are written by Rust. All live in the app's
  data directory (`%APPDATA%\com.vss.nexusconsole`).
- Activity is appended to `activity.jsonl` there; project run logs go to `logs/`;
  configuration and environment snapshots go to `backups/`.
- Saved database passwords live in **Windows Credential Manager**, not on disk. Vault entry
  metadata lives in `credentials.json`; the passwords themselves are in the same OS vault.
- The optional app lock writes a method to `app-lock.json`: a password lock stores only an
  Argon2id salt and hash, and a Windows Hello lock stores no secret at all (the OS owns the
  PIN/biometrics). The password itself is never stored.
- Source code and git stay wherever you cloned the repo.

## Privacy

Short version: there is no telemetry and no cloud service. The app does not phone home.

- No accounts, no sign-in, no cloud.
- No analytics, no crash reporting, no usage stats.
- Your settings, sessions, logs and archives are plain files on your own PC.
- The only network access is the tool you asked for: winget downloading a package, Docker
  pulling an image, or a database client connecting to a server you configured.

## Troubleshooting

**The window is blank or `ERR_CONNECTION_REFUSED` in a release build.** The build was made
without the embedded frontend (`custom-protocol`). Use `npm run release`, not a bare
`cargo build --release`, or make sure `dist/` is fresh. See [AGENTS.md](AGENTS.md).

**`cargo: command not found` when committing (especially from VS Code's Source Control).**
GUI git clients don't load your shell profile. [.lefthookrc](.lefthookrc) adds
`~/.cargo/bin`, so make sure you have run `npm install`. In a terminal:
`$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.

**Rust link errors (`link.exe not found`, missing `kernel32.lib`).** The MSVC C++ workload
or Windows SDK is missing. Re-run the Visual Studio Installer and add **Desktop
development with C++**, then open a new terminal.

**WebView2 is missing.** Install the Evergreen WebView2 Runtime, or use the NSIS installer,
which downloads the bootstrapper.

**A second launch does nothing.** That is by design: single-instance focuses the running
window. To replace a build, quit from the sidebar's **Quit Nexus** button or the tray first.

**Closing the window does not quit.** The X hides Nexus in the tray so terminals and
services keep running. Use the sidebar's **Quit Nexus** button, Ctrl+Shift+Q, or the tray's
**Quit Nexus Console** item to exit the process. Windows 11 may keep the tray icon in the
overflow (the `^` chevron) until you pin it.

**UAC prompt appears for a service action.** Elevation is requested per action, after the
unelevated attempt was refused. Decline and nothing changes. Bulk actions do not elevate.

**XAMPP is not detected.** The app looks at `XAMPP_HOME`, then `C:\xampp`, `D:\xampp` and
the other drive roots. Start Apache/MySQL from the Services page; the app reads the ports
from `httpd.conf` and `my.ini`.

**`winget` is not found.** Install **App Installer** from the Microsoft Store, then reopen
the app. The Packages page reports the missing CLI instead of inventing a package list.

**PowerShell is disabled by policy.** System reads use fixed, non-interactive PowerShell
scripts. If execution policy blocks them, the affected page reports the error; the app
does not bypass policy.

**I need a clean slate.** Quit from the sidebar's **Quit Nexus** button or the tray, then
remove `%APPDATA%\com.vss.nexusconsole`. This deletes settings, logs and backups, not your
projects.

**Hook failure blocking an urgent commit.** `LEFTHOOK=0 git commit …` skips the hooks. CI
still runs the same checks.

## macOS

The upstream app was a macOS menu-bar utility built around Homebrew. This fork keeps the
macOS code paths compiled and gated, so the upstream behaviour is not deleted, but the
Windows build is what the project is developed and verified against. macOS-only screens
(Services/Packages via Homebrew, the menu-bar title) remain available there.

For the upstream macOS setup (Xcode Command Line Tools, Homebrew, `sh scripts/setup.sh`),
see the upstream repository. The Windows instructions above do not apply to that build.

## License

[MIT](LICENSE). Use it, change it, ship it. Just keep the copyright notice.
