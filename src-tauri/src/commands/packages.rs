#[cfg(not(windows))]
use crate::brew::{run_brew, BrewLock};
use crate::context::AppContext;
use crate::error::{AppError, AppResult};
#[cfg(not(windows))]
use crate::util::validate;
#[cfg(not(windows))]
use std::collections::HashMap;
#[cfg(not(windows))]
use tauri::Manager;
use tauri::{AppHandle, State};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageDto {
    pub name: String,
    pub version: String,
    pub kind: String, // "formula" | "cask"
    pub outdated: bool,
    pub latest_version: Option<String>,
    pub pinned: bool,
    /// winget's package id, e.g. `Microsoft.VisualStudioCode`. Only Windows
    /// has one; Homebrew rows carry `null` rather than a made-up value.
    pub id: Option<String>,
    /// winget's source (`winget`, `msstore`, …). `None` on Homebrew.
    pub source: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageInfo {
    pub name: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub version: Option<String>,
    pub dependencies: Vec<String>,
    pub is_service: bool,
    pub is_cask: bool,
}

#[cfg(not(windows))]
fn brew_bin<'a>(ctx: &'a State<'_, AppContext>) -> AppResult<&'a str> {
    ctx.brew_bin
        .as_deref()
        .ok_or_else(|| AppError::NotFound("Homebrew not found".into()))
}

#[cfg(not(windows))]
/// `brew list` exits non-zero on an untrusted tap — even when the untrusted
/// item is an unrelated cask — and its stdout is dropped with it, so the whole
/// Packages tab silently came back empty. Let that one error through (the UI
/// offers to trust the tap); every other failure stays an empty list, since a
/// Mac with no casks installed is normal, not an error.
fn tolerate(res: AppResult<String>) -> AppResult<String> {
    match res {
        Err(e @ AppError::UntrustedTap(_)) => Err(e),
        Err(_) => Ok(String::new()),
        ok => ok,
    }
}

/// `name version[ version2 …]` → (name, joined versions).
#[cfg(not(windows))]
fn parse_installed_line(line: &str) -> Option<(String, String)> {
    let mut it = line.split_whitespace();
    let name = it.next()?.to_string();
    let version = it.collect::<Vec<_>>().join(", ");
    Some((name, version))
}

/// name → (latest_version, pinned) from `brew outdated --json=v2`.
#[cfg(not(windows))]
fn parse_outdated(json: &str) -> HashMap<String, (Option<String>, bool)> {
    #[derive(serde::Deserialize)]
    struct Entry {
        name: String,
        current_version: Option<String>,
        #[serde(default)]
        pinned: bool,
    }
    #[derive(serde::Deserialize, Default)]
    struct Outdated {
        #[serde(default)]
        formulae: Vec<Entry>,
        #[serde(default)]
        casks: Vec<Entry>,
    }
    let parsed: Outdated = serde_json::from_str(json).unwrap_or_default();
    parsed
        .formulae
        .into_iter()
        .chain(parsed.casks)
        .map(|e| (e.name, (e.current_version, e.pinned)))
        .collect()
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedDto {
    pub name: String,
    pub latest_version: Option<String>,
    pub pinned: bool,
}

/// The installed list only (`brew list` — fast). Outdated status is fetched
/// separately by `packages_outdated` so the table can render immediately
/// instead of waiting on the slow `brew outdated`. Runs off the main thread.
/// Windows: winget is the package manager. The `platform` layer already parses
/// its fixed-width table and reports available versions, so the list carries
/// the outdated flag and the (cheaper) outdated query has nothing to add.
#[cfg(windows)]
fn winget_packages() -> AppResult<Vec<PackageDto>> {
    let rows = crate::platform::windows::packages::list()?;
    Ok(rows
        .into_iter()
        .map(|row| PackageDto {
            // A missing display name falls back to the id, but the id is still
            // reported separately so the UI can show exactly what to install.
            id: Some(row.id.clone()).filter(|id| !id.is_empty()),
            name: if row.name.is_empty() {
                row.id
            } else {
                row.name
            },
            version: row.version,
            kind: "winget".into(),
            outdated: row.available.is_some(),
            latest_version: row.available,
            pinned: false,
            source: row.source,
        })
        .collect())
}

#[tauri::command]
#[allow(clippy::needless_return)] // cfg-split body: one arm is the tail
pub async fn list_packages(ctx: State<'_, AppContext>) -> AppResult<Vec<PackageDto>> {
    #[cfg(windows)]
    {
        let _ = &ctx;
        return tauri::async_runtime::spawn_blocking(winget_packages)
            .await
            .map_err(|e| AppError::Shell(format!("winget task failed: {e}")))?;
    }
    #[cfg(not(windows))]
    {
        let brew = brew_bin(&ctx)?.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            // The two `brew list` calls are independent — run them on separate
            // threads instead of serially (roughly halves this command's wall time).
            let brew2 = brew.clone();
            let casks_handle =
                std::thread::spawn(move || run_brew(&brew2, &["list", "--cask", "--versions"]));
            let formulae = tolerate(run_brew(&brew, &["list", "--formula", "--versions"]))?;
            let casks = tolerate(casks_handle.join().unwrap_or(Ok(String::new())))?;

            let mut out = Vec::new();
            for (text, kind) in [(&formulae, "formula"), (&casks, "cask")] {
                for line in text.lines() {
                    let Some((name, version)) = parse_installed_line(line) else {
                        continue;
                    };
                    out.push(PackageDto {
                        name,
                        version,
                        kind: kind.to_string(),
                        outdated: false,
                        latest_version: None,
                        pinned: false,
                        id: None,
                        source: None,
                    });
                }
            }
            out.sort_by(|a, b| a.name.cmp(&b.name));
            Ok::<Vec<PackageDto>, AppError>(out)
        })
        .await
        .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
    }
}

/// Outdated status for installed packages (`brew outdated --json=v2` — slow,
/// may hit the network). Fetched lazily/in the background; the UI merges it
/// onto the list. Runs off the main thread so it never freezes the app.
#[tauri::command]
#[allow(clippy::needless_return)] // cfg-split body: one arm is the tail
pub async fn packages_outdated(ctx: State<'_, AppContext>) -> AppResult<Vec<OutdatedDto>> {
    #[cfg(windows)]
    {
        // `list_packages` already returns winget's "Available" column.
        let _ = &ctx;
        return Ok(Vec::new());
    }
    #[cfg(not(windows))]
    {
        let brew = brew_bin(&ctx)?.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            let json = run_brew(&brew, &["outdated", "--json=v2"]).unwrap_or_default();
            let map = parse_outdated(&json);
            Ok::<Vec<OutdatedDto>, AppError>(
                map.into_iter()
                    .map(|(name, (latest_version, pinned))| OutdatedDto {
                        name,
                        latest_version,
                        pinned,
                    })
                    .collect(),
            )
        })
        .await
        .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
    }
}

/// Installed formulae that depend on `name` (`brew uses --installed`).
#[tauri::command]
#[allow(clippy::needless_return)] // cfg-split body: one arm is the tail
pub async fn package_dependents(
    name: String,
    ctx: State<'_, AppContext>,
) -> AppResult<Vec<String>> {
    #[cfg(windows)]
    {
        // winget has no dependency graph to ask about.
        let _ = (&ctx, &name);
        return Ok(Vec::new());
    }
    #[cfg(not(windows))]
    validate::validate_formula(&name)?;
    #[cfg(not(windows))]
    {
        let brew = brew_bin(&ctx)?.to_string();
        // Off the main thread — `brew uses` shells out and would freeze the UI.
        tauri::async_runtime::spawn_blocking(move || {
            let out = run_brew(&brew, &["uses", "--installed", &name])?;
            Ok::<Vec<String>, AppError>(
                out.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(String::from)
                    .collect(),
            )
        })
        .await
        .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
    }
}

// async + spawn_blocking so the long `brew upgrade`/`update` subprocess (and the
// BrewLock hold) never runs on a tokio runtime thread — an async fn that blocks
// in its own body still freezes the UI. State is reached via AppHandle since it
// must be moved into the 'static spawn_blocking closure. Same pattern as the
// service write commands in commands/services.rs.
#[tauri::command]
#[allow(clippy::needless_return)] // cfg-split body: one arm is the tail
pub async fn upgrade_package(
    name: String,
    ctx: State<'_, AppContext>,
    app: AppHandle,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::UPGRADE_PACKAGE)?;
    #[cfg(windows)]
    {
        // winget names are display names (spaces, capitals, parentheses) — the
        // brew formula validator does not apply.
        let _ = (&ctx, &app);
        if name.len() > 128 || name.contains(['\r', '\n']) {
            return Err(AppError::InvalidName(format!(
                "invalid package name: {name}"
            )));
        }
        return tauri::async_runtime::spawn_blocking(move || {
            crate::platform::windows::packages::upgrade(&name)
        })
        .await
        .map_err(|e| AppError::Shell(format!("winget task failed: {e}")))?;
    }
    #[cfg(not(windows))]
    {
        let bin = brew_bin(&ctx)?.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            let lock = app.state::<BrewLock>();
            let _g = lock
                .0
                .lock()
                .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
            run_brew(&bin, &["upgrade", &name])?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
    }
}

#[tauri::command]
#[allow(clippy::needless_return)] // cfg-split body: one arm is the tail
pub async fn upgrade_all(ctx: State<'_, AppContext>, app: AppHandle) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::UPGRADE_ALL_PACKAGES)?;
    #[cfg(windows)]
    {
        let _ = (&ctx, &app);
        return tauri::async_runtime::spawn_blocking(
            crate::platform::windows::packages::upgrade_all,
        )
        .await
        .map_err(|e| AppError::Shell(format!("winget task failed: {e}")))?;
    }
    #[cfg(not(windows))]
    {
        let bin = brew_bin(&ctx)?.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            let lock = app.state::<BrewLock>();
            let _g = lock
                .0
                .lock()
                .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
            run_brew(&bin, &["upgrade"])?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
    }
}

/// `brew update` — refresh formula definitions (does not upgrade packages).
#[tauri::command]
#[allow(clippy::needless_return)] // cfg-split body: one arm is the tail
pub async fn update_homebrew(ctx: State<'_, AppContext>, app: AppHandle) -> AppResult<()> {
    #[cfg(windows)]
    {
        let _ = (&ctx, &app);
        return Err(AppError::Unsupported(
            "winget refreshes its sources automatically — there is no separate update step".into(),
        ));
    }
    #[cfg(not(windows))]
    {
        let bin = brew_bin(&ctx)?.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            let lock = app.state::<BrewLock>();
            let _g = lock
                .0
                .lock()
                .map_err(|_| AppError::Io("brew lock poisoned".into()))?;
            run_brew(&bin, &["update"])?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
    }
}

#[tauri::command]
#[allow(clippy::needless_return)] // cfg-split body: one arm is the tail
pub async fn package_info(name: String, ctx: State<'_, AppContext>) -> AppResult<PackageInfo> {
    #[cfg(windows)]
    {
        // winget exposes no description/homepage/dependency metadata locally.
        let _ = (&ctx, &name);
        return Err(AppError::Unsupported(
            "winget does not provide package details".into(),
        ));
    }
    #[cfg(not(windows))]
    validate::validate_formula(&name)?;
    #[cfg(not(windows))]
    {
        let brew = brew_bin(&ctx)?.to_string();
        // Off the main thread — `brew info` shells out (may hit the network) and would freeze the UI.
        tauri::async_runtime::spawn_blocking(move || {
            let out = run_brew(&brew, &["info", "--json=v2", &name])?;
            let v: serde_json::Value = serde_json::from_str(&out)
                .map_err(|e| AppError::Parse(format!("brew info json: {e}")))?;

            let (item, is_cask) = match v["formulae"].get(0) {
                Some(f) => (f, false),
                None => (
                    v["casks"]
                        .get(0)
                        .ok_or_else(|| AppError::NotFound(format!("no info for {name}")))?,
                    true,
                ),
            };

            let str_field = |k: &str| item[k].as_str().map(String::from);
            let dependencies = item["dependencies"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|d| d.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();

            Ok::<PackageInfo, AppError>(PackageInfo {
                name,
                description: str_field("desc"),
                homepage: str_field("homepage"),
                version: item["versions"]["stable"].as_str().map(String::from),
                dependencies,
                is_service: !item["service"].is_null(),
                is_cask,
            })
        })
        .await
        .map_err(|e| AppError::Shell(format!("brew task failed: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    #[allow(unused_imports)]
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn parses_installed_line() {
        assert_eq!(
            parse_installed_line("redis 8.8.0"),
            Some(("redis".into(), "8.8.0".into()))
        );
        assert_eq!(
            parse_installed_line("openssl@3 3.5.0 3.4.1"),
            Some(("openssl@3".into(), "3.5.0, 3.4.1".into()))
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn parses_outdated_fixture() {
        let m = parse_outdated(include_str!("../../../fixtures/brew-outdated.json"));
        // assimp was outdated 5.4.3 → 6.0.5 in the captured fixture
        let (v, _) = m.get("assimp").expect("assimp outdated");
        assert_eq!(v.as_deref(), Some("6.0.5"));
    }

    // Real-machine: parse the actual installed list. Ignored in CI.
    #[cfg(not(windows))]
    #[test]
    #[ignore]
    fn lists_real_packages() {
        let out = std::process::Command::new("/opt/homebrew/bin/brew")
            .args(["list", "--formula", "--versions"])
            .output()
            .unwrap();
        let count = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(parse_installed_line)
            .count();
        println!("{count} formulae");
        assert!(count > 50, "expected many installed formulae");
    }
}
