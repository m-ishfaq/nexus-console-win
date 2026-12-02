# Storage Layout (Windows, this machine)

Source code stays on C:. All heavy, regenerable artifacts live on D: so builds do not
fill the system drive.

## 1. Single root on D:

```
D:\nexus-console-data\
├── rustup\           # Rust toolchains (RUSTUP_HOME)          ~1.3 GB
├── cargo-target\     # Rust build output (CARGO target-dir)   grows to 3–6 GB
├── cargo-registry\   # reserved (see §4)
├── pnpm-store\       # pnpm content store
├── npm-cache\        # npm cache
├── node_modules\     # real location of the project's node_modules
└── temp\             # reserved for build temp if needed

D:\BuildTools\        # Visual Studio 2022 Build Tools (MSVC)  ~3.3 GB
```

## 2. What is redirected, and how

| Artifact           | Mechanism                                                                                       | Scope            |
| ------------------ | ----------------------------------------------------------------------------------------------- | ---------------- |
| Rust toolchains    | `RUSTUP_HOME=D:\nexus-console-data\rustup` (User env var)                                       | user             |
| Cargo build output | `.cargo/config.toml` → `[build] target-dir = "D:/nexus-console-data/cargo-target"`              | **this project** |
| `node_modules`     | NTFS **junction** `C:\...\windows-mgmt-sys\node_modules` → `D:\nexus-console-data\node_modules` | this project     |
| npm cache          | `npm config set cache` (user `.npmrc`)                                                          | user             |
| pnpm store         | `pnpm config set store-dir` (user config)                                                       | user             |

Notes:

- The project-local `.cargo/config.toml` is listed in `.git/info/exclude`, so the
  machine-specific absolute path is **not committed** and cannot break CI or other
  developers.
- `RUSTUP_HOME` is a user-level variable. `cargo`/`rustup` shims still live in
  `C:\Users\Administrator\.cargo\bin`, so PATH is unchanged and nothing breaks.
- New terminals pick up `RUSTUP_HOME` automatically; the current Git Bash session needs
  `export RUSTUP_HOME="D:/nexus-console-data/rustup"` (or reopen the shell).

## 3. What intentionally stays on C:

| Item                               | Path                                                             | Why                                                       |
| ---------------------------------- | ---------------------------------------------------------------- | --------------------------------------------------------- |
| Source + git                       | `C:\xampp\htdocs\windows-mgmt-sys`                               | requested                                                 |
| Cargo home (shims, small registry) | `C:\Users\Administrator\.cargo`                                  | `cargo.exe`/PATH live here                                |
| Windows SDK 10.0.26100             | `C:\Program Files (x86)\Windows Kits\10`                         | SDK path is fixed by the installer (1.68 GB)              |
| Orphaned July BuildTools stub      | `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools` | pre-existing, 0.13 GB, unused; removable via VS Installer |

**MSVC was moved to D:** by uninstalling the `C:\BuildTools` instance and reinstalling with
`--installPath D:\BuildTools`. VS 2022 has no in-place move, so this is the only supported
route. `vswhere` now reports `D:\BuildTools` and a real compile+link was verified.
The Windows SDK still installs to C: regardless of the instance path.

## 4. If the Cargo registry outgrows C:

The downloaded crate cache will grow (~0.5–1.5 GB for Tauri). If C: gets tight, move the
whole Cargo home to D: and update PATH in one step:

```
move C:\Users\Administrator\.cargo D:\nexus-console-data\cargo-home
setx CARGO_HOME "D:\nexus-console-data\cargo-home"
# then replace the old .cargo\bin entry in PATH with the new one
```

Do this only when no build is running, and verify `cargo --version` in a fresh shell.

## 5. Maintenance

- Builds now write nothing large to C: beyond the Cargo home.
- The VS installer package cache (`C:\ProgramData\Microsoft\VisualStudio\Packages`) is
  disposable and was cleared after installation.
- Do not commit `.cargo/config.toml`; it is intentionally excluded.
