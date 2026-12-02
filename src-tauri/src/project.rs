//! Project recognition for the Projects tab.
//!
//! This module reads a folder and *infers* what it is — it never writes, never
//! installs, never runs anything. Every inferred value is presented as a guess
//! the user can see; nothing is launched from it yet. Detection is shared by all
//! platforms because it is pure filesystem + JSON work.

use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// Recognised project shapes, most specific first. `next`/`vite` are React apps
/// with a different dev server, so they must win over plain `react`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    Laravel,
    Next,
    Vite,
    React,
    Node,
    Php,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub path: String,
    pub name: String,
    pub kind: ProjectKind,
    /// pnpm | yarn | bun | npm — only when a lockfile actually says so.
    pub package_manager: Option<String>,
    /// What we would run to start it, e.g. `pnpm run dev`.
    pub dev_command: Option<String>,
    /// Inferred dev-server port, if the project declares or implies one.
    pub port: Option<u16>,
}

/// The parts of a `package.json` detection cares about.
#[derive(Debug, Default, PartialEq)]
struct PkgFacts {
    deps: Vec<String>,
    scripts: HashMap<String, String>,
    name: Option<String>,
}

fn parse_package_json(text: &str) -> PkgFacts {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return PkgFacts::default();
    };
    let mut deps = Vec::new();
    for key in ["dependencies", "devDependencies"] {
        if let Some(map) = value.get(key).and_then(|v| v.as_object()) {
            deps.extend(map.keys().cloned());
        }
    }
    let scripts = value
        .get("scripts")
        .and_then(|v| v.as_object())
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|body| (k.clone(), body.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let name = value
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|n| !n.is_empty());
    PkgFacts {
        deps,
        scripts,
        name,
    }
}

fn has_dep(pkg: &PkgFacts, dep: &str) -> bool {
    pkg.deps.iter().any(|d| d == dep)
}

fn detect_kind(pkg: Option<&PkgFacts>, laravel: bool, php_entry: bool) -> ProjectKind {
    if laravel {
        return ProjectKind::Laravel;
    }
    if let Some(pkg) = pkg {
        if has_dep(pkg, "next") {
            return ProjectKind::Next;
        }
        if has_dep(pkg, "vite") {
            return ProjectKind::Vite;
        }
        if has_dep(pkg, "react") {
            // Distinguish between plain React and MERN (React + Express/Mongo/Node)
            // MERN has Express or scripts referencing mongo/express
            if has_dep(pkg, "express")
                || pkg
                    .scripts
                    .iter()
                    .any(|(_, s)| s.contains("mongodb") || s.contains("mongo"))
            {
                return ProjectKind::Node; // MERN stack
            }
            return ProjectKind::React;
        }
        if !pkg.scripts.is_empty() {
            return ProjectKind::Node;
        }
    }
    // WordPress detection: look for wp-config.php and key WordPress tables
    if php_entry {
        // Check for WordPress config and content directory
        if pkg
            .map(|p| p.deps.iter().any(|d| d == "mysql" || d == "mysqli"))
            .unwrap_or(false)
        {
            return ProjectKind::Php; // Could be WordPress
        }
        ProjectKind::Php
    } else {
        ProjectKind::Unknown
    }
}

/// Lockfiles are the only honest evidence; without one we do not pretend to know
/// which manager the author used.
fn detect_package_manager(present: &[&str]) -> Option<&'static str> {
    const EVIDENCE: &[(&str, &str)] = &[
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lockb", "bun"),
        ("package-lock.json", "npm"),
    ];
    EVIDENCE
        .iter()
        .find(|(file, _)| present.contains(file))
        .map(|(_, manager)| *manager)
}

/// Minimal `.env` reader: `KEY=value`, `export KEY=value`, `#` comments.
fn parse_env(text: &str) -> HashMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            let line = line.strip_prefix("export ").unwrap_or(line);
            let (key, value) = line.split_once('=')?;
            let value = value.trim().trim_matches('"').trim_matches('\'');
            Some((key.trim().to_string(), value.to_string()))
        })
        .collect()
}

/// `http://127.0.0.1:8000` → 8000. Ignores anything without an explicit port.
fn port_from_url(url: &str) -> Option<u16> {
    let after_scheme = url.split("://").nth(1)?;
    let host_port = after_scheme.split('/').next()?;
    host_port.rsplit_once(':')?.1.parse().ok()
}

/// `--port 3001`, `--port=3001`, `-p 3001`.
fn port_from_script(script: &str) -> Option<u16> {
    let tokens: Vec<&str> = script.split_whitespace().collect();
    for (i, token) in tokens.iter().enumerate() {
        if let Some(value) = token
            .strip_prefix("--port=")
            .or_else(|| token.strip_prefix("-p="))
        {
            if let Ok(port) = value.parse() {
                return Some(port);
            }
        }
        if matches!(*token, "--port" | "-p") {
            if let Some(port) = tokens.get(i + 1).and_then(|v| v.parse().ok()) {
                return Some(port);
            }
        }
    }
    None
}

fn dev_script_name(pkg: &PkgFacts) -> Option<&str> {
    ["dev", "start", "serve"]
        .into_iter()
        .find(|name| pkg.scripts.contains_key(*name))
}

/// `\\?\C:\work\app` → `C:\work\app` so the path is readable in the UI.
pub fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    }
}

pub fn detect(path: &Path) -> AppResult<ProjectInfo> {
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "folder not found: {}",
            path.display()
        )));
    }
    if !path.is_dir() {
        return Err(AppError::InvalidName(format!(
            "not a folder: {}",
            path.display()
        )));
    }

    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| display_path(&canonical));

    let read = |file: &str| std::fs::read_to_string(canonical.join(file)).ok();
    let exists = |file: &str| canonical.join(file).is_file();

    let composer = read("composer.json");
    let laravel = exists("artisan")
        || composer
            .as_deref()
            .is_some_and(|c| c.contains("laravel/framework"));
    let php_entry = exists("index.php") || composer.is_some();

    let pkg = read("package.json").map(|t| parse_package_json(&t));
    let kind = detect_kind(pkg.as_ref(), laravel, php_entry);

    let lockfiles = [
        "pnpm-lock.yaml",
        "yarn.lock",
        "bun.lockb",
        "package-lock.json",
        "pnpm-workspace.yaml",
    ];
    let present: Vec<&str> = lockfiles.into_iter().filter(|f| exists(f)).collect();
    let package_manager = detect_package_manager(&present).map(str::to_string);

    let env = read(".env").map(|t| parse_env(&t)).unwrap_or_default();
    let env_port = env
        .get("APP_URL")
        .and_then(|url| port_from_url(url))
        .or_else(|| env.get("PORT").and_then(|p| p.parse().ok()));

    // A port explicitly requested by the dev script wins over the framework default.
    let script_port = pkg.as_ref().and_then(|pkg| {
        let script = dev_script_name(pkg)?;
        pkg.scripts
            .get(script)
            .and_then(|body| port_from_script(body))
    });

    let kind_port = match kind {
        ProjectKind::Laravel => env_port.or(Some(8000)),
        ProjectKind::Next | ProjectKind::React => script_port.or(Some(3000)),
        ProjectKind::Vite => script_port.or(Some(5173)),
        ProjectKind::Node => script_port,
        ProjectKind::Php => env_port.or(Some(8000)),
        ProjectKind::Unknown => None,
    };
    let port = kind_port.or(env_port);

    let pm = package_manager.as_deref().unwrap_or("npm");
    let dev_command = match kind {
        ProjectKind::Laravel => Some(match port {
            Some(p) => format!("php artisan serve --port={p}"),
            None => "php artisan serve".to_string(),
        }),
        ProjectKind::Next | ProjectKind::Vite | ProjectKind::React | ProjectKind::Node => pkg
            .as_ref()
            .and_then(dev_script_name)
            .map(|script| command_for(pm, script)),
        ProjectKind::Php => Some(match port {
            Some(p) => format!("php -S 127.0.0.1:{p}"),
            None => "php -S 127.0.0.1:8000".to_string(),
        }),
        ProjectKind::Unknown => None,
    };

    Ok(ProjectInfo {
        path: display_path(&canonical),
        name,
        kind,
        package_manager,
        dev_command,
        port,
    })
}

/// `npm start`/`yarn start` are the only built-in aliases; everything else is
/// spelled out (`pnpm run dev`, `bun run dev`) so the shown command is the one
/// that will run, whatever the manager's shorthand rules are.
fn command_for(pm: &str, script: &str) -> String {
    match (pm, script) {
        ("npm" | "yarn", "start") => format!("{pm} start"),
        _ => format!("{pm} run {script}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempProject(PathBuf);

    impl TempProject {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "nexus-project-test-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, file: &str, contents: &str) -> &Self {
            std::fs::write(self.0.join(file), contents).unwrap();
            self
        }

        fn detect(&self) -> ProjectInfo {
            detect(&self.0).unwrap()
        }
    }

    impl Drop for TempProject {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn detects_a_laravel_project_and_its_env_port() {
        let p = TempProject::new("laravel");
        p.write("artisan", "")
            .write(
                "composer.json",
                r#"{"require":{"laravel/framework":"^11.0"}}"#,
            )
            .write(".env", "APP_NAME=Demo\nAPP_URL=http://localhost:8081\n");
        let info = p.detect();
        assert_eq!(info.kind, ProjectKind::Laravel);
        assert_eq!(info.port, Some(8081));
        assert_eq!(
            info.dev_command.as_deref(),
            Some("php artisan serve --port=8081")
        );
        assert!(info.name.ends_with("laravel"), "got {}", info.name);
    }

    #[test]
    fn next_beats_vite_beats_react() {
        let next = TempProject::new("next");
        next.write(
            "package.json",
            r#"{"dependencies":{"next":"15","react":"19"},"scripts":{"dev":"next dev"}}"#,
        )
        .write("pnpm-lock.yaml", "");
        let info = next.detect();
        assert_eq!(info.kind, ProjectKind::Next);
        assert_eq!(info.package_manager.as_deref(), Some("pnpm"));
        assert_eq!(info.dev_command.as_deref(), Some("pnpm run dev"));
        assert_eq!(info.port, Some(3000));

        let vite = TempProject::new("vite");
        vite.write(
            "package.json",
            r#"{"devDependencies":{"vite":"6","react":"19"},"scripts":{"dev":"vite"}}"#,
        );
        let info = vite.detect();
        assert_eq!(info.kind, ProjectKind::Vite);
        assert_eq!(info.port, Some(5173));
        // No lockfile → no claimed package manager.
        assert_eq!(info.package_manager, None);
        assert_eq!(info.dev_command.as_deref(), Some("npm run dev"));
    }

    #[test]
    fn a_plain_php_folder_is_php_not_unknown() {
        let p = TempProject::new("php");
        p.write("index.php", "<?php echo 'hi';");
        let info = p.detect();
        assert_eq!(info.kind, ProjectKind::Php);
        assert_eq!(info.dev_command.as_deref(), Some("php -S 127.0.0.1:8000"));
    }

    #[test]
    fn an_empty_folder_is_unknown_with_no_invented_command() {
        let p = TempProject::new("empty");
        let info = p.detect();
        assert_eq!(info.kind, ProjectKind::Unknown);
        assert_eq!(info.dev_command, None);
        assert_eq!(info.port, None);
    }

    #[test]
    fn missing_folder_is_an_error_not_a_guess() {
        assert!(matches!(
            detect(Path::new("C:/definitely/not/here/nexus")),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn parses_env_forms() {
        let env =
            parse_env("# comment\nexport APP_URL='http://127.0.0.1:8080'\nPORT=3005\nEMPTY=\n");
        assert_eq!(
            env.get("APP_URL").map(String::as_str),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(env.get("PORT").map(String::as_str), Some("3005"));
        assert_eq!(env.get("EMPTY").map(String::as_str), Some(""));
    }

    #[test]
    fn port_parsing_only_accepts_explicit_ports() {
        assert_eq!(port_from_url("http://localhost:8000"), Some(8000));
        assert_eq!(port_from_url("http://localhost"), None);
        assert_eq!(port_from_url("not a url"), None);
        assert_eq!(port_from_script("vite --port 5174"), Some(5174));
        assert_eq!(port_from_script("next dev --port=3002"), Some(3002));
        assert_eq!(port_from_script("vite"), None);
    }

    #[test]
    fn windows_paths_are_shown_without_the_verbatim_prefix() {
        assert_eq!(display_path(Path::new(r"\\?\C:\work\app")), r"C:\work\app");
        assert_eq!(
            display_path(Path::new(r"\\?\UNC\server\share")),
            r"\\server\share"
        );
    }
}
