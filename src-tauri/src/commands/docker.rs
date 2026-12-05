//! Docker: detection, engine health and container listing.
//!
//! Everything here is read-only. The app shells out to the Docker CLI (the only
//! interface that works the same on macOS and Windows) and reports exactly what
//! it says — a stopped engine is a state to display, not an error to hide.

use crate::commands::{blocking, hidden_command, on_path};
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};

/// Where the Docker CLI would be found, or `None` when it isn't installed.
fn cli() -> Option<std::path::PathBuf> {
    on_path(&["docker.exe", "docker"])
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerStatusDto {
    /// Is the `docker` CLI on PATH at all?
    pub cli_installed: bool,
    /// Version printed by the CLI itself (works with the engine stopped).
    pub cli_version: Option<String>,
    /// Is the daemon reachable?
    pub engine_running: bool,
    /// Version reported by the daemon.
    pub server_version: Option<String>,
    /// `docker compose` plugin version, when present.
    pub compose_version: Option<String>,
    /// First line of the CLI's error when the engine is unreachable.
    pub engine_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerContainerDto {
    pub id: String,
    pub name: String,
    pub image: String,
    /// `running`, `exited`, `paused`, `created`, …
    pub state: String,
    /// Human status line, e.g. `Up 2 hours (healthy)`.
    pub status: String,
    /// Published ports, already split for display.
    pub ports: Vec<String>,
    pub created: String,
}

/// First version-looking token in a tool's output (`v2.29.1` → `2.29.1`).
fn extract_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|token| {
            token
                .trim_start_matches(['v', 'V'])
                .trim_matches(|c: char| !c.is_ascii_digit() && c != '.')
        })
        .find(|token| {
            token.contains('.')
                && token.starts_with(|c: char| c.is_ascii_digit())
                && token.ends_with(|c: char| c.is_ascii_digit())
        })
        .map(str::to_string)
}

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

fn run(docker: &std::path::Path, args: &[&str]) -> (bool, String, String) {
    let output = hidden_command(docker).args(args).output();
    match output {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
        Err(error) => (false, String::new(), error.to_string()),
    }
}

/// Parse one line of `docker ps --format '{{json .}}'`.
fn parse_container(line: &str) -> Option<DockerContainerDto> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Raw {
        #[serde(rename = "ID")]
        id: String,
        #[serde(default)]
        names: String,
        #[serde(default)]
        image: String,
        #[serde(default)]
        state: String,
        #[serde(default)]
        status: String,
        #[serde(default)]
        ports: String,
        #[serde(default)]
        created_at: String,
    }

    let raw: Raw = serde_json::from_str(line.trim()).ok()?;
    if raw.id.is_empty() {
        return None;
    }
    let ports = raw
        .ports
        .split(", ")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    Some(DockerContainerDto {
        id: raw.id,
        name: raw.names,
        image: raw.image,
        state: raw.state,
        status: raw.status,
        ports,
        created: raw.created_at,
    })
}

fn status_of(docker: &std::path::Path) -> DockerStatusDto {
    // `version --format` still prints the client half when the daemon is down,
    // which is exactly what we want to report.
    let (_, stdout, stderr) = run(
        docker,
        &[
            "version",
            "--format",
            "{{.Client.Version}}|{{.Server.Version}}",
        ],
    );
    let mut halves = stdout.trim().splitn(2, '|');
    let cli_version = halves
        .next()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let server_version = halves
        .next()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);

    let engine_running = server_version.is_some();
    let engine_error = if engine_running {
        None
    } else {
        first_line(&stderr).or(Some("the Docker engine is not running".into()))
    };

    let (compose_ok, compose_out, _) = run(docker, &["compose", "version", "--short"]);
    let compose_version = if compose_ok {
        extract_version(&compose_out)
    } else {
        None
    };

    DockerStatusDto {
        cli_installed: true,
        cli_version,
        engine_running,
        server_version,
        compose_version,
        engine_error,
    }
}

#[tauri::command]
pub async fn docker_status() -> AppResult<DockerStatusDto> {
    blocking(|| {
        let Some(docker) = cli() else {
            return Ok(DockerStatusDto {
                cli_installed: false,
                cli_version: None,
                engine_running: false,
                server_version: None,
                compose_version: None,
                engine_error: None,
            });
        };
        Ok(status_of(&docker))
    })
    .await
}

/// Docker Desktop's own launcher. The CLI cannot start an engine by itself —
/// without the app there is nothing to start, and we say so instead of retrying
/// a doomed `docker` call.
fn desktop_app() -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Some(program_files) = std::env::var_os("ProgramFiles") {
        candidates.push(
            std::path::PathBuf::from(program_files).join(r"Docker\Docker\Docker Desktop.exe"),
        );
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(std::path::PathBuf::from(local).join(r"Docker\Docker Desktop.exe"));
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// Launch Docker Desktop so the engine can come up. Returns immediately — the
/// engine takes tens of seconds, and docker_status is what reports readiness.
#[tauri::command]
pub async fn docker_start_engine() -> AppResult<()> {
    blocking(|| {
        let app = desktop_app().ok_or_else(|| {
            AppError::NotFound(
                "Docker Desktop is not installed. The Docker CLI alone cannot start an engine."
                    .into(),
            )
        })?;
        hidden_command(&app)
            .spawn()
            .map_err(|e| AppError::Shell(format!("start Docker Desktop: {e}")))?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn docker_containers() -> AppResult<Vec<DockerContainerDto>> {
    blocking(|| {
        let docker = cli().ok_or_else(|| {
            AppError::NotFound("Docker CLI is not installed on this machine.".into())
        })?;
        let (ok, stdout, stderr) = run(&docker, &["ps", "-a", "--format", "{{json .}}"]);
        if !ok {
            return Err(AppError::Shell(
                first_line(&stderr).unwrap_or_else(|| "docker ps failed".into()),
            ));
        }
        Ok(stdout.lines().filter_map(parse_container).collect())
    })
    .await
}

#[tauri::command]
pub async fn docker_start_container(name: String) -> AppResult<()> {
    blocking(move || {
        let docker = cli().ok_or_else(|| {
            AppError::NotFound("Docker CLI is not installed on this machine.".into())
        })?;
        let (ok, _, stderr) = run(&docker, &["start", &name]);
        if !ok {
            return Err(AppError::Shell(format!(
                "docker start failed: {}",
                first_line(&stderr).unwrap_or_default()
            )));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn docker_stop_container(
    app: tauri::AppHandle,
    name: String,
    timeout: u64,
) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::STOP_CONTAINER)?;
    blocking(move || {
        let docker = cli().ok_or_else(|| {
            AppError::NotFound("Docker CLI is not installed on this machine.".into())
        })?;
        let (ok, _, stderr) = run(&docker, &["stop", "--time", &timeout.to_string(), &name]);
        if !ok {
            return Err(AppError::Shell(format!(
                "docker stop failed: {}",
                first_line(&stderr).unwrap_or_default()
            )));
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"{"Command":"\"/docker-entrypoint.sh nginx\"","CreatedAt":"2024-11-20 10:00:00 +0000 UTC","ID":"a1b2c3d4e5f6","Image":"nginx:latest","Labels":"","LocalVolumes":"0","Mounts":"","Names":"web","Networks":"bridge","Ports":"0.0.0.0:8080->80/tcp, :::8080->80/tcp","RunningFor":"2 days ago","Size":"0B","State":"running","Status":"Up 2 days"}"#;

    #[test]
    fn parses_a_container_row() {
        let container = parse_container(LINE).expect("container");
        assert_eq!(container.id, "a1b2c3d4e5f6");
        assert_eq!(container.name, "web");
        assert_eq!(container.image, "nginx:latest");
        assert_eq!(container.state, "running");
        assert_eq!(container.status, "Up 2 days");
        assert_eq!(
            container.ports,
            vec!["0.0.0.0:8080->80/tcp", ":::8080->80/tcp"]
        );
    }

    #[test]
    fn rejects_non_json_noise() {
        assert!(parse_container("").is_none());
        assert!(parse_container("WARNING: something").is_none());
        assert!(parse_container(r#"{"ID":""}"#).is_none());
    }

    #[test]
    fn reads_compose_versions() {
        assert_eq!(extract_version("v2.29.7\n"), Some("2.29.7".into()));
        assert_eq!(
            extract_version("Docker Compose version v2.29.7"),
            Some("2.29.7".into())
        );
        assert_eq!(extract_version(""), None);
    }

    #[test]
    fn splits_client_and_server_versions() {
        let cases = [
            ("29.6.2|27.3.1\n", Some("29.6.2"), Some("27.3.1")),
            ("29.6.2|\n", Some("29.6.2"), None),
            ("\n", None, None),
        ];
        for (raw, client, server) in cases {
            let mut halves = raw.trim().splitn(2, '|');
            let got_client = halves.next().map(str::trim).filter(|v| !v.is_empty());
            let got_server = halves.next().map(str::trim).filter(|v| !v.is_empty());
            assert_eq!(got_client, client, "client for {raw:?}");
            assert_eq!(got_server, server, "server for {raw:?}");
        }
    }

    /// Real-machine proof. Ignored in CI because Docker may not be installed.
    #[test]
    #[ignore]
    fn reads_docker_state_on_this_machine() {
        let Some(docker) = cli() else {
            println!("docker CLI not installed on this machine");
            return;
        };
        let status = status_of(&docker);
        println!("{status:#?}");
        assert!(status.cli_installed);
        assert!(
            status.cli_version.is_some(),
            "the CLI itself must report a version"
        );
        if status.engine_running {
            let (ok, stdout, stderr) = run(&docker, &["ps", "-a", "--format", "{{json .}}"]);
            assert!(ok, "docker ps failed: {stderr}");
            let containers: Vec<_> = stdout.lines().filter_map(parse_container).collect();
            println!("{} container(s)", containers.len());
        }
    }
}
