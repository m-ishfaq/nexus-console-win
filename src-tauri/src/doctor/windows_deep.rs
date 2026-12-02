//! Windows deep-scan probes — the slow, user-triggered half of the Doctor.
//!
//! The macOS deep scan shells out to `find`/`du`; Windows has neither, so sizes
//! here come from a bounded `std::fs` walk with an entry budget and the shared
//! cancel flag. Every probe is read-only: nothing is deleted, and the findings
//! carry a guide rather than a fix when removing files would be a judgement call
//! (a Downloads installer may still matter; %TEMP% cleanup needs no offer of an
//! automated delete).

use super::deepscan::is_cancelled;
use super::{paths, Finding, Platform, Probe, Scope, Severity, Tag};
use std::path::{Path, PathBuf};

const WINDOWS: &[Platform] = &[Platform::Windows];

fn always() -> bool {
    true
}

/// Entries visited per directory measurement. Deep trees (a node_modules with
/// 60k files) still get a useful number without letting one probe run for
/// minutes.
const ENTRY_BUDGET: usize = 120_000;

pub const TEMP_SIZE: Probe = Probe {
    id: "win_temp_size",
    scope: Scope::Disk,
    platforms: WINDOWS,
    available: always,
    run: run_temp,
};

pub const DOWNLOADS_INSTALLERS: Probe = Probe {
    id: "win_downloads_installers",
    scope: Scope::Disk,
    platforms: WINDOWS,
    available: always,
    run: run_downloads,
};

pub const NODE_MODULES: Probe = Probe {
    id: "win_node_modules",
    scope: Scope::Disk,
    platforms: WINDOWS,
    available: always,
    run: run_node_modules,
};

pub const WSL_DISKS: Probe = Probe {
    id: "win_wsl_disks",
    scope: Scope::Disk,
    platforms: WINDOWS,
    available: always,
    run: run_wsl_disks,
};

pub const REGISTRY: &[Probe] = &[TEMP_SIZE, DOWNLOADS_INSTALLERS, NODE_MODULES, WSL_DISKS];

pub fn probes() -> Vec<&'static Probe> {
    REGISTRY
        .iter()
        .filter(|p| p.platforms.contains(&Platform::current()))
        .filter(|p| (p.available)())
        .collect()
}

/// Total size of `dir`, bounded by the entry budget and the cancel flag. Symlinks
/// are not followed, so a junction cannot turn this into an infinite walk.
fn dir_size(dir: &Path, budget: &mut usize) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if *budget == 0 || is_cancelled() {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            *budget = budget.saturating_sub(1);
            if *budget == 0 || is_cancelled() {
                break;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    total
}

fn mb(bytes: u64) -> String {
    let mib = bytes as f64 / (1024.0 * 1024.0);
    if mib >= 1024.0 {
        format!("{:.1} GB", mib / 1024.0)
    } else {
        format!("{mib:.0} MB")
    }
}

/// `%TEMP%` — the folder every installer, build and crashed process leaves
/// behind. Reported, never auto-deleted: a running process may still own files.
fn run_temp() -> Vec<Finding> {
    let Some(temp) = std::env::var_os("TEMP").map(PathBuf::from) else {
        return vec![];
    };
    let mut budget = ENTRY_BUDGET;
    let bytes = dir_size(&temp, &mut budget);
    if bytes == 0 {
        return vec![];
    }
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let (severity, summary) = if gb >= 5.0 {
        (Severity::Yellow, format!("%TEMP% holds {}", mb(bytes)))
    } else if gb >= 1.0 {
        (Severity::Green, format!("%TEMP% holds {}", mb(bytes)))
    } else {
        (Severity::Green, format!("%TEMP% is small ({})", mb(bytes)))
    };
    vec![Finding {
        probe_id: TEMP_SIZE.id,
        scope: Scope::Disk,
        severity,
        tag: Tag::Storage,
        summary,
        explain: format!(
            "{} — temporary files from installers, builds and crashed apps. \
             Some are in use right now, so this is a manual cleanup: Windows \
             Settings → System → Storage → Temporary files, or Disk Cleanup. \
             Nothing here is deleted automatically.",
            temp.display()
        ),
        guide: Some(vec![
            "Open Settings → System → Storage → Temporary files".into(),
            "Review the sizes, then remove temporary files".into(),
        ]),
        fix: None,
    }]
}

/// Installers sitting in Downloads. A 2 GB ISO is the single easiest win, and
/// deciding whether it is still needed is the user's call, not ours.
const INSTALLER_EXTENSIONS: &[&str] = &["exe", "msi", "iso", "zip", "7z", "rar"];
const INSTALLER_MIN_BYTES: u64 = 200 * 1024 * 1024;

fn installer_shape(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            INSTALLER_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

fn run_downloads() -> Vec<Finding> {
    let Some(home) = paths::home() else {
        return vec![];
    };
    let downloads = home.join("Downloads");
    let Ok(entries) = std::fs::read_dir(&downloads) else {
        return vec![];
    };
    let mut big: Vec<(String, u64)> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            (meta.is_file() && meta.len() >= INSTALLER_MIN_BYTES && installer_shape(&name))
                .then_some((name, meta.len()))
        })
        .collect();
    if big.is_empty() {
        return vec![Finding {
            probe_id: DOWNLOADS_INSTALLERS.id,
            scope: Scope::Disk,
            severity: Severity::Green,
            tag: Tag::Storage,
            summary: "No large installers left in Downloads".into(),
            explain: "Nothing over 200 MB with an installer extension is sitting in Downloads."
                .into(),
            guide: None,
            fix: None,
        }];
    }
    big.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let total: u64 = big.iter().map(|(_, bytes)| *bytes).sum();
    let named = big
        .iter()
        .take(5)
        .map(|(name, bytes)| format!("{name} ({})", mb(*bytes)))
        .collect::<Vec<_>>()
        .join(", ");
    vec![Finding {
        probe_id: DOWNLOADS_INSTALLERS.id,
        scope: Scope::Disk,
        severity: if total >= 2 * 1024 * 1024 * 1024 {
            Severity::Yellow
        } else {
            Severity::Green
        },
        tag: Tag::Storage,
        summary: format!(
            "{} installer(s) · {} still in Downloads",
            big.len(),
            mb(total)
        ),
        explain: format!(
            "{named}. Already served their purpose once the app is installed — \
             deleting one only means downloading it again if you ever need it."
        ),
        guide: Some(vec![
            "Open Downloads and sort by size".into(),
            "Delete installers for software you already have".into(),
        ]),
        fix: None,
    }]
}

/// Dev roots that hold checkouts. A full `%USERPROFILE%` walk would crawl AppData,
/// so only plausible project folders are visited, at a shallow depth.
fn dev_roots(home: &Path) -> Vec<PathBuf> {
    let candidates = [
        home.join("source").join("repos"),
        home.join("Projects"),
        home.join("projects"),
        home.join("dev"),
        home.join("Desktop"),
        home.join("Documents"),
        PathBuf::from("C:/xampp/htdocs"),
        PathBuf::from("C:/laragon/www"),
        PathBuf::from("C:/inetpub/wwwroot"),
    ];
    candidates.into_iter().filter(|dir| dir.is_dir()).collect()
}

/// `node_modules` directories under the dev roots, at most `MAX_DEPTH` levels
/// below each root.
const MAX_DEPTH: usize = 5;

fn find_node_modules_under(root: &Path, out: &mut Vec<PathBuf>, budget: &mut usize) {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_DEPTH || *budget == 0 || is_cancelled() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            *budget = budget.saturating_sub(1);
            if *budget == 0 || is_cancelled() {
                return;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() {
                continue;
            }
            // Skip the noise: VCS metadata, caches, virtualenvs, build output.
            if name.starts_with('.') || matches!(name.as_ref(), "AppData" | "vendor" | "target") {
                continue;
            }
            if name == "node_modules" {
                out.push(entry.path());
                continue;
            }
            stack.push((entry.path(), depth + 1));
        }
    }
}

fn run_node_modules() -> Vec<Finding> {
    let Some(home) = paths::home() else {
        return vec![];
    };
    let mut found = Vec::new();
    let mut budget = ENTRY_BUDGET;
    for root in dev_roots(&home) {
        find_node_modules_under(&root, &mut found, &mut budget);
        if budget == 0 || is_cancelled() {
            break;
        }
    }
    if found.is_empty() {
        return vec![Finding {
            probe_id: NODE_MODULES.id,
            scope: Scope::Disk,
            severity: Severity::Green,
            tag: Tag::Storage,
            summary: "No node_modules folders in your dev roots".into(),
            explain: "Nothing to clean: no JS dependency trees were found under the usual \
                      project folders."
                .into(),
            guide: None,
            fix: None,
        }];
    }

    let mut sized: Vec<(PathBuf, u64)> = Vec::new();
    let mut size_budget = ENTRY_BUDGET;
    for path in found {
        if is_cancelled() {
            break;
        }
        let bytes = dir_size(&path, &mut size_budget);
        sized.push((path, bytes));
    }
    sized.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let total: u64 = sized.iter().map(|(_, bytes)| *bytes).sum();
    let named = sized
        .iter()
        .take(4)
        .map(|(path, bytes)| {
            let project = path
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            format!("{project} ({})", mb(*bytes))
        })
        .collect::<Vec<_>>()
        .join(", ");

    vec![Finding {
        probe_id: NODE_MODULES.id,
        scope: Scope::Disk,
        severity: if total >= 5 * 1024 * 1024 * 1024 {
            Severity::Yellow
        } else {
            Severity::Green
        },
        tag: Tag::Storage,
        summary: format!(
            "{} node_modules · {} across your dev roots",
            sized.len(),
            mb(total)
        ),
        explain: format!(
            "{named}. These regenerate with `pnpm install` / `npm install`; deleting them is \
             safe, but any dev server using one must be stopped first."
        ),
        guide: Some(vec![
            "Open the project folder".into(),
            "Stop its dev server, then delete node_modules".into(),
            "Run pnpm install (or npm install) when you next work on it".into(),
        ]),
        fix: None,
    }]
}

/// WSL stores each distro in one grow-only `ext4.vhdx`. It never shrinks on its
/// own, which is why a "20 GB" distro can end up at 60 GB. Read here, compacted
/// by the user (or WSL's own tooling) — compacting is destructive enough that it
/// stays a manual step.
fn run_wsl_disks() -> Vec<Finding> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return vec![];
    };
    let packages = local.join("Packages");
    let Ok(entries) = std::fs::read_dir(&packages) else {
        return vec![];
    };
    let mut disks: Vec<(String, u64)> = Vec::new();
    for entry in entries.flatten() {
        let image = entry.path().join("LocalState").join("ext4.vhdx");
        if let Ok(meta) = image.metadata() {
            if meta.is_file() {
                let name = entry.file_name().to_string_lossy().into_owned();
                disks.push((name, meta.len()));
            }
        }
    }
    if disks.is_empty() {
        return vec![];
    }
    disks.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let total: u64 = disks.iter().map(|(_, bytes)| *bytes).sum();
    let largest = disks.first().map(|(_, bytes)| *bytes).unwrap_or(0);
    let named = disks
        .iter()
        .take(3)
        .map(|(_, bytes)| mb(*bytes))
        .collect::<Vec<_>>()
        .join(", ");
    vec![Finding {
        probe_id: WSL_DISKS.id,
        scope: Scope::Disk,
        severity: if largest >= 50 * 1024 * 1024 * 1024 {
            Severity::Yellow
        } else {
            Severity::Green
        },
        tag: Tag::Storage,
        summary: format!(
            "{} WSL disk image(s) · {} ({named})",
            disks.len(),
            mb(total)
        ),
        explain: "WSL virtual disks only grow, so space deleted inside a distro is not \
                  returned to Windows until the image is compacted. Compact only after \
                  `wsl --shutdown`, and never while the distro is in use."
            .into(),
        guide: Some(vec![
            "Close everything running in WSL".into(),
            "Run `wsl --shutdown` in a terminal".into(),
            "Run `Optimize-VHD -Mode Full` on the ext4.vhdx (Hyper-V tools) or WSL's own \
             compact command"
                .into(),
        ]),
        fix: None,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_shapes_are_recognised_case_insensitively() {
        assert!(installer_shape("setup.exe"));
        assert!(installer_shape("UBUNTU.ISO"));
        assert!(!installer_shape("notes.txt"));
        assert!(!installer_shape("archive"));
    }

    #[test]
    fn dir_size_counts_nested_files_within_budget() {
        let root = std::env::temp_dir().join(format!("nexus-deep-{}", std::process::id()));
        let inner = root.join("a").join("b");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(root.join("one.txt"), vec![0u8; 100]).unwrap();
        std::fs::write(inner.join("two.txt"), vec![0u8; 250]).unwrap();
        let mut budget = ENTRY_BUDGET;
        let size = dir_size(&root, &mut budget);
        assert!(size >= 350, "got {size}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_zero_budget_stops_the_walk() {
        let root = std::env::temp_dir();
        let mut budget = 0;
        assert_eq!(dir_size(&root, &mut budget), 0);
    }

    #[test]
    fn node_modules_discovery_skips_hidden_and_noise_folders() {
        let root = std::env::temp_dir().join(format!("nexus-nm-{}", std::process::id()));
        let project = root.join("app");
        std::fs::create_dir_all(project.join("node_modules").join("pkg")).unwrap();
        std::fs::create_dir_all(project.join(".git")).unwrap();
        std::fs::create_dir_all(project.join(".git").join("node_modules")).unwrap();
        let mut found = Vec::new();
        let mut budget = ENTRY_BUDGET;
        find_node_modules_under(&root, &mut found, &mut budget);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("app/node_modules"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
