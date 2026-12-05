//! Installed developer runtimes.
//!
//! Detection only: resolve each tool on PATH, ask it for its version, and report
//! what it said. A tool that isn't installed is reported as missing — never as
//! an empty success or a fabricated version. No process is started that the app
//! doesn't immediately wait for, and every spawn is hidden on Windows.

use crate::commands::blocking;
use crate::error::AppResult;
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

/// One tool we look for, with the flag that prints its version.
struct Spec {
    id: &'static str,
    label: &'static str,
    binaries: &'static [&'static str],
    args: &'static [&'static str],
}

/// Ordered as a developer would scan them. `binaries` covers both the real
/// `.exe` and the npm `.cmd` shim.
const SPECS: &[Spec] = &[
    Spec {
        id: "node",
        label: "Node.js",
        binaries: &["node.exe", "node.cmd"],
        args: &["--version"],
    },
    Spec {
        id: "npm",
        label: "npm",
        binaries: &["npm.exe", "npm.cmd"],
        args: &["--version"],
    },
    Spec {
        id: "pnpm",
        label: "pnpm",
        binaries: &["pnpm.exe", "pnpm.cmd"],
        args: &["--version"],
    },
    Spec {
        id: "yarn",
        label: "Yarn",
        binaries: &["yarn.exe", "yarn.cmd"],
        args: &["--version"],
    },
    Spec {
        id: "bun",
        label: "Bun",
        binaries: &["bun.exe", "bun.cmd"],
        args: &["--version"],
    },
    Spec {
        id: "python",
        label: "Python",
        binaries: &["python.exe", "python3.exe"],
        args: &["--version"],
    },
    Spec {
        id: "pip",
        label: "pip",
        binaries: &["pip.exe", "pip3.exe"],
        args: &["--version"],
    },
    Spec {
        id: "php",
        label: "PHP",
        binaries: &["php.exe"],
        args: &["--version"],
    },
    Spec {
        id: "composer",
        label: "Composer",
        binaries: &["composer.exe", "composer.bat"],
        args: &["--version"],
    },
    Spec {
        id: "git",
        label: "Git",
        binaries: &["git.exe"],
        args: &["--version"],
    },
    Spec {
        id: "java",
        label: "Java",
        binaries: &["java.exe"],
        // `java -version` writes to stderr.
        args: &["-version"],
    },
    Spec {
        id: "dotnet",
        label: ".NET",
        binaries: &["dotnet.exe"],
        args: &["--version"],
    },
    Spec {
        id: "go",
        label: "Go",
        binaries: &["go.exe"],
        args: &["version"],
    },
    Spec {
        id: "rustc",
        label: "Rust",
        binaries: &["rustc.exe"],
        args: &["--version"],
    },
];

/// One detected (or missing) runtime. Mirrored by the zod schema in the frontend.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDto {
    pub id: String,
    pub label: String,
    /// The version the tool reported; `None` when it isn't installed or the
    /// output could not be understood.
    pub version: Option<String>,
    /// Full path of the binary, when found.
    pub path: Option<String>,
}

fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

fn is_script(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// First version-looking token in the tool's output.
///
/// Every tool spells its version differently (`v22.23.1`, `PHP 8.2.12 (cli)`,
/// `openjdk version "21.0.5" 2024-10-15`, `rustc 1.100.0 (0ef1bc386 …)`), so we
/// take the first dotted number and fall back to a bare number (Java 21).
fn extract_version(text: &str) -> Option<String> {
    let tokens = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == '"' || c == '(')
        .map(|t| t.trim())
        .filter(|t| !t.is_empty());

    let mut fallback = None;
    let mut previous = "";
    for token in tokens {
        // Leading numeric run only: `2.47.1.windows.1` is version 2.47.1, and a
        // path or a date must never be mistaken for one.
        let numeric: String = token
            .trim_start_matches(['v', 'V'])
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let numeric = numeric.trim_matches('.');
        if numeric.contains('.') && numeric.starts_with(|c: char| c.is_ascii_digit()) {
            return Some(numeric.to_string());
        }
        // A bare number is only a version when the tool labels it as one
        // (`openjdk version 21`); anything else would turn prose into a version.
        if fallback.is_none()
            && !numeric.is_empty()
            && numeric.len() <= 3
            && previous.eq_ignore_ascii_case("version")
        {
            fallback = Some(numeric.to_string());
        }
        previous = token;
    }
    fallback
}

/// Drop ANSI colour codes — many CLIs colour their output even when it is
/// redirected (Composer does), which would hide the version from the parser.
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        if chars.next() != Some('[') {
            continue;
        }
        // Skip the parameter bytes, then the one-byte command that ends the CSI.
        for next in chars.by_ref() {
            if !(next.is_ascii_digit() || next == ';' || next == '?') {
                break;
            }
        }
    }
    out
}

impl Spec {
    /// Tried only when the primary flag prints no version at all — `dotnet
    /// --version` fails on a machine with runtimes but no SDK.
    fn fallback_args(&self) -> Option<&'static [&'static str]> {
        match self.id {
            "dotnet" => Some(&["--list-runtimes"]),
            _ => None,
        }
    }
}

fn command_for(binary: &PathBuf, args: &[&str]) -> Command {
    if is_script(binary) {
        // `.cmd`/`.bat` shims cannot be spawned directly, and Rust's own argument
        // quoting is not understood by cmd.exe — pass the line through verbatim.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut command = Command::new("cmd");
            command.raw_arg("/C");
            command.raw_arg(format!("\"\"{}\" {}\"", binary.display(), args.join(" ")));
            command
        }
        #[cfg(not(windows))]
        {
            let mut command = Command::new("cmd");
            command.args(["/C", &binary.display().to_string()]);
            command.args(args);
            command
        }
    } else {
        let mut command = Command::new(binary);
        command.args(args);
        command
    }
}

fn ask(binary: &PathBuf, args: &[&str]) -> Option<String> {
    let mut command = command_for(binary, args);
    let out = hidden(&mut command).output().ok()?;
    let stdout = strip_ansi(&String::from_utf8_lossy(&out.stdout));
    let stderr = strip_ansi(&String::from_utf8_lossy(&out.stderr));
    extract_version(&stdout).or_else(|| extract_version(&stderr))
}

fn version_of(spec: &Spec, binary: &PathBuf) -> Option<String> {
    ask(binary, spec.args).or_else(|| spec.fallback_args().and_then(|args| ask(binary, args)))
}

fn detect_one(spec: &Spec) -> RuntimeDto {
    let found = crate::commands::on_path(spec.binaries);
    let version = found.as_ref().and_then(|binary| version_of(spec, binary));
    RuntimeDto {
        id: spec.id.to_string(),
        label: spec.label.to_string(),
        version,
        path: found.map(|binary| binary.display().to_string()),
    }
}

/// Every runtime, installed or not, in a stable order.
pub fn list() -> Vec<RuntimeDto> {
    // Each tool is a separate process; run them concurrently so the whole list
    // costs one slow tool rather than their sum.
    let handles: Vec<_> = SPECS
        .iter()
        .map(|spec| std::thread::spawn(move || detect_one(spec)))
        .collect();
    handles
        .into_iter()
        .filter_map(|handle| handle.join().ok())
        .collect()
}

#[tauri::command]
pub async fn runtime_list() -> AppResult<Vec<RuntimeDto>> {
    // Spawning a dozen processes must not happen on the UI thread.
    blocking(|| Ok(list())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_common_version_spellings() {
        assert_eq!(extract_version("v22.23.1\n"), Some("22.23.1".into()));
        assert_eq!(extract_version("Python 3.14.6"), Some("3.14.6".into()));
        assert_eq!(
            extract_version("PHP 8.2.12 (cli) (built: Nov 19 2024)"),
            Some("8.2.12".into())
        );
        assert_eq!(
            extract_version("openjdk version \"21.0.5\" 2024-10-15 LTS"),
            Some("21.0.5".into())
        );
        assert_eq!(
            extract_version("rustc 1.100.0 (0ef1bc386 2024-11-09)"),
            Some("1.100.0".into())
        );
        assert_eq!(
            extract_version("Docker version 29.6.2, build dfc4efb"),
            Some("29.6.2".into())
        );
        // Git appends the platform after the version.
        assert_eq!(
            extract_version("git version 2.47.1.windows.1"),
            Some("2.47.1".into())
        );
        // A path must never be read as a version.
        assert_eq!(extract_version("pip 26 from C:\\Python314\\Lib"), None);
    }

    #[test]
    fn ignores_colour_codes() {
        // Composer colours its output even when redirected.
        let raw = "\u{1b}[32mComposer\u{1b}[39m version \u{1b}[33m2.7.9\u{1b}[39m 2024-09-04";
        assert_eq!(strip_ansi(raw), "Composer version 2.7.9 2024-09-04");
        assert_eq!(extract_version(&strip_ansi(raw)), Some("2.7.9".into()));
    }

    #[test]
    fn falls_back_to_a_bare_major_version() {
        assert_eq!(
            extract_version("openjdk version 21 2024-09-17"),
            Some("21".into())
        );
        assert_eq!(extract_version("no version here"), None);
    }

    #[test]
    fn every_spec_has_a_unique_id_and_a_command() {
        let mut ids: Vec<_> = SPECS.iter().map(|spec| spec.id).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "duplicate runtime id");
        assert!(SPECS.iter().all(|spec| !spec.args.is_empty()));
    }

    /// Real-machine proof: at least Node.js must be detected here. Ignored in CI.
    #[test]
    #[ignore]
    fn detects_runtimes_on_this_machine() {
        let runtimes = list();
        for runtime in &runtimes {
            println!(
                "{:>10}  {:?}  {:?}",
                runtime.id, runtime.version, runtime.path
            );
        }
        let node = runtimes.iter().find(|r| r.id == "node").expect("node");
        assert!(node.version.is_some(), "Node.js should report a version");
    }
}
