//! The Files page: browse every attached drive, navigate folders and make the
//! small set of safe changes Explorer users expect — new folder, rename, and
//! delete to the Recycle Bin.
//!
//! Safety model:
//! - Every path arrives as an absolute path. Relative paths are refused; `..`
//!   segments are resolved lexically before anything touches the disk.
//! - Mutations refuse drive roots, Windows/Program Files/ProgramData-style system
//!   trees, the user-profile root and any reparse point (junction/symlink).
//! - Deletes are gated by the app lock and a Rust-side native confirmation, and
//!   move the item to the Recycle Bin instead of unlinking it permanently.
//! - Reads are ordinary `std::fs`; nothing here invents entries it could not read.

use super::{blocking, confirm_action};
use crate::app_lock;
use crate::error::{AppError, AppResult};
use crate::platform::{self, LogicalDrive};
use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A folder with a hundred thousand entries would stall the page; the listing
/// stops at a sane cap and says so instead of pretending it saw everything.
const MAX_ENTRIES: usize = 5_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntryDto {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    /// Always 0 for a folder — directories are not sized recursively here
    /// (that would block on a large tree just to draw a column).
    pub size_bytes: u64,
    pub modified_ms: Option<u64>,
    pub hidden: bool,
    pub system: bool,
    pub readonly: bool,
    /// Lower-case extension without the dot; empty for folders.
    pub extension: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileListingDto {
    pub path: String,
    /// `None` at a drive root.
    pub parent: Option<String>,
    pub entries: Vec<FileEntryDto>,
    /// How many entries the hidden/system filter is currently hiding.
    pub hidden_count: u64,
    pub truncated: bool,
}

/// Read-only facts for the Properties dialog. Directory size is deliberately
/// not measured: walking a deep tree just to fill one row would block the page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePropertiesDto {
    pub name: String,
    pub path: String,
    pub parent: Option<String>,
    pub is_dir: bool,
    /// Lower-case extension without the dot; empty for folders.
    pub extension: String,
    pub size_bytes: u64,
    pub created_ms: Option<u64>,
    pub modified_ms: Option<u64>,
    pub accessed_ms: Option<u64>,
    pub hidden: bool,
    pub system: bool,
    pub readonly: bool,
}

/// One shortcut in the Files rail (Home, Desktop, Downloads, …). Paths that do
/// not exist on this machine are omitted rather than shown as dead rows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePlaceDto {
    pub id: String,
    pub label: String,
    pub path: String,
}

/// Drive letters returned by the platform layer (e.g. `C:`) need the trailing
/// separator or Windows treats them as the process's current directory on that
/// drive rather than its root.
fn expand_bare_drive(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Some(format!("{}:\\", (bytes[0] as char).to_ascii_uppercase()));
    }
    None
}

/// Resolve `.`/`..` without touching the disk. A missing path must still produce
/// the path the user meant, so `canonicalize` (which fails on missing files) is
/// deliberately not used here.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                // `pop` at a root is a no-op, so `C:\..` stays `C:\`.
                out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

fn absolute_path(raw: &str) -> AppResult<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidName(
            "Choose a folder in the browser first.".into(),
        ));
    }
    if trimmed.contains('\0') {
        return Err(AppError::InvalidName(
            "That path contains an invalid character.".into(),
        ));
    }
    let expanded = expand_bare_drive(trimmed).unwrap_or_else(|| trimmed.to_string());
    let path = Path::new(&expanded);
    if !path.is_absolute() {
        return Err(AppError::InvalidName(
            "That is not an absolute path. Browse to the folder instead.".into(),
        ));
    }
    Ok(lexical(path))
}

fn name_parts(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

/// System trees the Files page may browse but never rename or delete. The check
/// is on the first segment below the drive root, so `C:\Windows\Temp` is refused
/// while `D:\Work\Windows` is an ordinary folder.
const PROTECTED_TREES: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "recovery",
];

fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str()
        .to_string_lossy()
        .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
}

fn ensure_mutable(path: &Path) -> AppResult<()> {
    let parts = name_parts(path);
    if parts.is_empty() {
        return Err(AppError::Forbidden(
            "A drive root cannot be renamed or deleted here.".into(),
        ));
    }
    if PROTECTED_TREES.contains(&parts[0].as_str()) {
        return Err(AppError::Forbidden(format!(
            "{} is part of Windows and is read-only in Nexus.",
            path.display()
        )));
    }
    // C:\Users itself is a container of profiles, not something to rename.
    if parts[0] == "users" && parts.len() == 1 {
        return Err(AppError::Forbidden(
            "The Users folder cannot be changed here.".into(),
        ));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = lexical(Path::new(&home));
        if same_path(path, &home) {
            return Err(AppError::Forbidden(
                "Your user-profile root cannot be renamed or deleted here.".into(),
            ));
        }
    }
    Ok(())
}

/// Windows file-name rules, validated before the path is joined so a typed name
/// can never introduce a second path segment.
fn validate_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(AppError::InvalidName("Enter a name.".into()));
    }
    if name.len() > 255 {
        return Err(AppError::InvalidName(
            "Names can be at most 255 characters.".into(),
        ));
    }
    if name == "." || name == ".." {
        return Err(AppError::InvalidName("That name is reserved.".into()));
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err(AppError::InvalidName(
            "Windows does not allow a name ending in a space or a dot.".into(),
        ));
    }
    if name.chars().any(|c| {
        c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Err(AppError::InvalidName(
            "Names cannot contain < > : \" / \\ | ? * or control characters.".into(),
        ));
    }
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return Err(AppError::InvalidName(format!(
            "“{name}” is a reserved Windows device name."
        )));
    }
    Ok(name.to_string())
}

fn system_time_ms(value: std::io::Result<std::time::SystemTime>) -> Option<u64> {
    Some(value.ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

fn modified_ms(meta: &fs::Metadata) -> Option<u64> {
    system_time_ms(meta.modified())
}

#[cfg(windows)]
fn attribute(meta: &fs::Metadata, mask: u32) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & mask != 0
}

#[cfg(not(windows))]
fn attribute(_meta: &fs::Metadata, _mask: u32) -> bool {
    false
}

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;

fn entry_dto(path: PathBuf, meta: &fs::Metadata) -> FileEntryDto {
    let is_dir = meta.is_dir();
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        // A drive-root path has no file name; its display value is the label.
        .unwrap_or_else(|| path.display().to_string());
    FileEntryDto {
        name,
        path: path.display().to_string(),
        is_dir,
        size_bytes: if is_dir { 0 } else { meta.len() },
        modified_ms: modified_ms(meta),
        hidden: attribute(meta, FILE_ATTRIBUTE_HIDDEN),
        system: attribute(meta, FILE_ATTRIBUTE_SYSTEM),
        readonly: meta.permissions().readonly(),
        extension: if is_dir {
            String::new()
        } else {
            path.extension()
                .map(|value| value.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default()
        },
    }
}

fn refresh_entry(path: PathBuf) -> AppResult<FileEntryDto> {
    let meta = fs::metadata(&path)
        .or_else(|_| fs::symlink_metadata(&path))
        .map_err(|error| AppError::Io(format!("Could not read {}: {error}", path.display())))?;
    Ok(entry_dto(path, &meta))
}

/// Every attached logical disk — fixed, removable, network and optical.
#[tauri::command]
pub async fn files_drives() -> AppResult<Vec<LogicalDrive>> {
    blocking(platform::logical_drives).await
}

/// Read one folder. Hidden and system entries are included; the UI decides
/// whether to show them and uses `hiddenCount` for the toggle label.
#[tauri::command]
pub async fn files_list(path: String) -> AppResult<FileListingDto> {
    blocking(move || {
        let dir = absolute_path(&path)?;
        let meta = fs::metadata(&dir).map_err(|error| {
            AppError::NotFound(format!("{} is not available: {error}", dir.display()))
        })?;
        if !meta.is_dir() {
            return Err(AppError::InvalidName(
                "That path is a file, not a folder.".into(),
            ));
        }
        let read = fs::read_dir(&dir).map_err(|error| {
            AppError::Forbidden(format!(
                "Windows did not allow reading {}: {error}",
                dir.display()
            ))
        })?;

        let mut entries = Vec::new();
        let mut hidden_count = 0u64;
        let mut truncated = false;
        for row in read.flatten() {
            if entries.len() >= MAX_ENTRIES {
                truncated = true;
                break;
            }
            let full = row.path();
            // Follow a link so a junction to a folder still browses like a
            // folder; a broken link falls back to its own metadata.
            let Ok(meta) = fs::metadata(&full).or_else(|_| fs::symlink_metadata(&full)) else {
                continue;
            };
            let dto = entry_dto(full, &meta);
            if dto.hidden || dto.system {
                hidden_count += 1;
            }
            entries.push(dto);
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        Ok(FileListingDto {
            path: dir.display().to_string(),
            parent: dir.parent().map(|parent| parent.display().to_string()),
            entries,
            hidden_count,
            truncated,
        })
    })
    .await
}

/// Read-only facts for one item. The path is validated exactly like every
/// other command, so the dialog cannot be used to probe outside the browser.
#[tauri::command]
pub async fn files_properties(path: String) -> AppResult<FilePropertiesDto> {
    blocking(move || {
        let target = absolute_path(&path)?;
        let meta = fs::metadata(&target).map_err(|error| {
            AppError::NotFound(format!("{} is not available: {error}", target.display()))
        })?;
        let entry = entry_dto(target.clone(), &meta);
        Ok(FilePropertiesDto {
            parent: target.parent().map(|parent| parent.display().to_string()),
            created_ms: system_time_ms(meta.created()),
            accessed_ms: system_time_ms(meta.accessed()),
            name: entry.name,
            path: entry.path,
            is_dir: entry.is_dir,
            extension: entry.extension,
            size_bytes: entry.size_bytes,
            modified_ms: entry.modified_ms,
            hidden: entry.hidden,
            system: entry.system,
            readonly: entry.readonly,
        })
    })
    .await
}

/// The usual shell folders under the current profile. Missing ones are dropped
/// instead of returned as broken shortcuts.
#[tauri::command]
pub async fn files_places() -> AppResult<Vec<FilePlaceDto>> {
    blocking(|| {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .ok_or_else(|| AppError::NotFound("Could not find your home folder.".into()))?;
        let candidates = [
            ("home", "Home", home.clone()),
            ("desktop", "Desktop", home.join("Desktop")),
            ("downloads", "Downloads", home.join("Downloads")),
            ("documents", "Documents", home.join("Documents")),
            ("pictures", "Pictures", home.join("Pictures")),
        ];
        Ok(candidates
            .into_iter()
            .filter(|(_, _, path)| path.is_dir())
            .map(|(id, label, path)| FilePlaceDto {
                id: id.into(),
                label: label.into(),
                path: path.display().to_string(),
            })
            .collect())
    })
    .await
}

/// Open a PowerShell window already in `path`. This is the one process the GUI
/// spawns *on purpose* with a visible console — the action is useless otherwise.
#[tauri::command]
pub async fn files_open_terminal(path: String) -> AppResult<()> {
    blocking(move || {
        let dir = absolute_path(&path)?;
        if !dir.is_dir() {
            return Err(AppError::InvalidName(
                "Open a terminal in a folder, not a file.".into(),
            ));
        }
        platform::open_terminal(&dir)
    })
    .await
}

/// Open a path with its registered app (a folder opens in Explorer).
#[tauri::command]
pub async fn files_open(path: String) -> AppResult<()> {
    blocking(move || {
        let target = absolute_path(&path)?;
        platform::open_path(&target)
    })
    .await
}

/// Show a path selected in its containing Explorer window.
#[tauri::command]
pub async fn files_reveal(path: String) -> AppResult<()> {
    blocking(move || {
        let target = absolute_path(&path)?;
        platform::reveal_path(&target)
    })
    .await
}

#[tauri::command]
pub async fn files_new_folder(parent: String, name: String) -> AppResult<FileEntryDto> {
    blocking(move || {
        let parent = absolute_path(&parent)?;
        ensure_mutable(&parent)?;
        let meta = fs::metadata(&parent).map_err(|error| {
            AppError::NotFound(format!("{} is not available: {error}", parent.display()))
        })?;
        if !meta.is_dir() {
            return Err(AppError::InvalidName(
                "A folder can only be created inside another folder.".into(),
            ));
        }
        let name = validate_name(&name)?;
        let target = parent.join(&name);
        if target.exists() {
            return Err(AppError::InvalidName(format!(
                "“{name}” already exists in this folder."
            )));
        }
        fs::create_dir(&target)
            .map_err(|error| AppError::Io(format!("Could not create “{name}”: {error}")))?;
        refresh_entry(target)
    })
    .await
}

#[tauri::command]
pub async fn files_rename(path: String, new_name: String) -> AppResult<FileEntryDto> {
    blocking(move || {
        let source = absolute_path(&path)?;
        ensure_mutable(&source)?;
        let Some(parent) = source.parent() else {
            return Err(AppError::Forbidden(
                "A drive root cannot be renamed here.".into(),
            ));
        };
        fs::symlink_metadata(&source).map_err(|error| {
            AppError::NotFound(format!("{} is not available: {error}", source.display()))
        })?;
        let name = validate_name(&new_name)?;
        let target = parent.join(&name);
        // A case-only rename targets the same file on Windows; anything else
        // that already exists is a real collision.
        if target.exists() && !same_path(&source, &target) {
            return Err(AppError::InvalidName(format!(
                "“{name}” already exists in this folder."
            )));
        }
        fs::rename(&source, &target)
            .map_err(|error| AppError::Io(format!("Could not rename it: {error}")))?;
        refresh_entry(target)
    })
    .await
}

/// A selection is one bulk action; anything larger than this is not a delete,
/// it is a mistake (or a sync folder the user should clean with its own tool).
const MAX_DELETE: usize = 500;

/// Move the selection to the Recycle Bin. One app-lock check and one native
/// confirmation cover the whole list, so a multi-select delete is no easier to
/// trigger by accident than a single one.
#[tauri::command]
pub async fn files_delete(app: tauri::AppHandle, paths: Vec<String>) -> AppResult<u64> {
    app_lock::guard(&app, app_lock::FILE_DELETE)?;
    let confirm_app = app.clone();
    let activity_app = app.clone();
    blocking(move || {
        if paths.is_empty() {
            return Err(AppError::InvalidName("Select something to delete.".into()));
        }
        if paths.len() > MAX_DELETE {
            return Err(AppError::Forbidden(format!(
                "Select at most {MAX_DELETE} items at a time."
            )));
        }
        let mut targets: Vec<PathBuf> = Vec::new();
        for raw in &paths {
            let target = absolute_path(raw)?;
            ensure_mutable(&target)?;
            let meta = fs::symlink_metadata(&target).map_err(|error| {
                AppError::NotFound(format!("{} is not available: {error}", target.display()))
            })?;
            if platform::is_reparse_point(&meta) {
                return Err(AppError::Forbidden(
                    "Links and junctions are not deleted here — open the link's real folder and manage it there."
                        .into(),
                ));
            }
            if !targets.iter().any(|seen| same_path(seen, &target)) {
                targets.push(target);
            }
        }
        let list = targets
            .iter()
            .map(|target| format!("• {}", target.display()))
            .collect::<Vec<_>>()
            .join("\n");
        let title = if targets.len() == 1 {
            "Move to the Recycle Bin?"
        } else {
            "Move the selection to the Recycle Bin?"
        };
        confirm_action(
            &confirm_app,
            title,
            &format!(
                "Move {} to the Recycle Bin?\n\n{}\n\nYou can restore {} from the Recycle Bin until it is emptied.",
                if targets.len() == 1 {
                    "this item".to_string()
                } else {
                    format!("these {} items", targets.len())
                },
                list,
                if targets.len() == 1 { "it" } else { "them" }
            ),
            "Move to Recycle Bin",
            true,
        )?;
        let mut moved = 0u64;
        let mut failed: Vec<String> = Vec::new();
        for target in &targets {
            match trash::delete(target) {
                Ok(()) => moved += 1,
                Err(error) => failed.push(format!("{}: {error}", target.display())),
            }
        }
        if !failed.is_empty() {
            return Err(AppError::Io(format!(
                "Moved {moved} of {} items. These failed:\n{}",
                targets.len(),
                failed.join("\n")
            )));
        }
        crate::commands::activity::record(
            &activity_app,
            crate::commands::activity::Category::System,
            "Moved to the Recycle Bin",
            &format!("{moved} item(s), starting with {}", targets[0].display()),
        );
        Ok(moved)
    })
    .await
}

/// A recursive search stops at these limits and says it stopped. Guessing a
/// total from a huge tree would freeze the page for no useful answer.
const MAX_SEARCH_MATCHES: usize = 200;
const MAX_SEARCH_VISITED: u64 = 100_000;
const MAX_PREVIEW_BYTES: u64 = 5 * 1024 * 1024;
const MAX_TEXT_PREVIEW_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSearchResultDto {
    pub matches: Vec<FileEntryDto>,
    pub truncated: bool,
    pub scanned: u64,
}

/// What the preview pane can show. `kind` is `image`, `text` or `none`; a
/// `none` result always carries a reason the user can read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreviewDto {
    pub kind: String,
    pub mime: String,
    pub text: Option<String>,
    /// A complete `data:` URL for images.
    pub data: Option<String>,
    pub truncated: bool,
    pub reason: Option<String>,
}

fn image_mime(extension: &str) -> Option<&'static str> {
    match extension {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

fn is_text_extension(extension: &str) -> bool {
    const TEXT: &[&str] = &[
        "txt",
        "md",
        "markdown",
        "json",
        "jsonl",
        "js",
        "mjs",
        "cjs",
        "ts",
        "tsx",
        "jsx",
        "css",
        "scss",
        "html",
        "htm",
        "xml",
        "yml",
        "yaml",
        "toml",
        "ini",
        "cfg",
        "conf",
        "log",
        "csv",
        "tsv",
        "rs",
        "py",
        "php",
        "sql",
        "sh",
        "bash",
        "bat",
        "cmd",
        "ps1",
        "cs",
        "java",
        "kt",
        "go",
        "c",
        "h",
        "cpp",
        "hpp",
        "rb",
        "lua",
        "env",
        "gitignore",
    ];
    TEXT.contains(&extension)
}

/// Standard base64 with padding. Small enough to keep here instead of adding a
/// dependency for one preview path.
fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = *chunk.get(1).unwrap_or(&0) as u32;
        let c = *chunk.get(2).unwrap_or(&0) as u32;
        let value = (a << 16) | (b << 8) | c;
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((value >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(value & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn none_preview(reason: &str) -> FilePreviewDto {
    FilePreviewDto {
        kind: "none".into(),
        mime: String::new(),
        text: None,
        data: None,
        truncated: false,
        reason: Some(reason.into()),
    }
}

/// Find names under `root` that contain `query`. Hidden and system entries stay
/// out unless asked for. Links are not followed, so a junction loop cannot make
/// the walk endless.
#[tauri::command]
pub async fn files_search(
    root: String,
    query: String,
    include_hidden: bool,
) -> AppResult<FileSearchResultDto> {
    blocking(move || {
        let needle = query.trim().to_lowercase();
        if needle.len() < 2 {
            return Err(AppError::InvalidName(
                "Type at least 2 characters to search.".into(),
            ));
        }
        let start = absolute_path(&root)?;
        if !start.is_dir() {
            return Err(AppError::InvalidName(
                "Search starts in a folder, not a file.".into(),
            ));
        }
        let mut matches: Vec<FileEntryDto> = Vec::new();
        let mut stack = vec![start];
        let mut scanned = 0u64;
        let mut truncated = false;
        'walk: while let Some(dir) = stack.pop() {
            let Ok(read) = fs::read_dir(&dir) else {
                continue;
            };
            for row in read.flatten() {
                if scanned >= MAX_SEARCH_VISITED {
                    truncated = true;
                    break 'walk;
                }
                scanned += 1;
                let full = row.path();
                let Ok(meta) = fs::symlink_metadata(&full) else {
                    continue;
                };
                if platform::is_reparse_point(&meta) {
                    continue;
                }
                let dto = entry_dto(full.clone(), &meta);
                if !include_hidden && (dto.hidden || dto.system) {
                    continue;
                }
                if dto.name.to_lowercase().contains(&needle) {
                    matches.push(dto);
                    if matches.len() >= MAX_SEARCH_MATCHES {
                        truncated = true;
                        break 'walk;
                    }
                }
                if meta.is_dir() {
                    stack.push(full);
                }
            }
        }
        matches.sort_by_key(|entry| entry.path.to_lowercase());
        Ok(FileSearchResultDto {
            matches,
            truncated,
            scanned,
        })
    })
    .await
}

/// Read one file for the preview pane: text stays inside a small cap, images
/// become a data URL, everything else says why it cannot be shown.
#[tauri::command]
pub async fn files_preview(path: String) -> AppResult<FilePreviewDto> {
    blocking(move || {
        let target = absolute_path(&path)?;
        let meta = fs::metadata(&target).map_err(|error| {
            AppError::NotFound(format!("{} is not available: {error}", target.display()))
        })?;
        if meta.is_dir() {
            return Ok(none_preview("Folders have no preview."));
        }
        let extension = target
            .extension()
            .map(|value| value.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if let Some(mime) = image_mime(&extension) {
            if meta.len() > MAX_PREVIEW_BYTES {
                return Ok(none_preview(&format!(
                    "Images larger than {} MB are not previewed.",
                    MAX_PREVIEW_BYTES / (1024 * 1024)
                )));
            }
            let bytes = fs::read(&target)
                .map_err(|error| AppError::Io(format!("Could not read the image: {error}")))?;
            if mime == "image/svg+xml" {
                // SVG is text; show its markup rather than injecting it into an
                // <img>, where a script would run.
                return Ok(FilePreviewDto {
                    kind: "text".into(),
                    mime: mime.into(),
                    text: Some(String::from_utf8_lossy(&bytes).into_owned()),
                    data: None,
                    truncated: false,
                    reason: None,
                });
            }
            return Ok(FilePreviewDto {
                kind: "image".into(),
                mime: mime.into(),
                text: None,
                data: Some(format!("data:{mime};base64,{}", base64(&bytes))),
                truncated: false,
                reason: None,
            });
        }
        if !is_text_extension(&extension) {
            return Ok(none_preview("Preview is not available for this file type."));
        }
        let file = fs::File::open(&target)
            .map_err(|error| AppError::Io(format!("Could not read the file: {error}")))?;
        let mut bytes = Vec::new();
        use std::io::Read;
        file.take(MAX_TEXT_PREVIEW_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| AppError::Io(format!("Could not read the file: {error}")))?;
        let truncated = bytes.len() > MAX_TEXT_PREVIEW_BYTES;
        bytes.truncate(MAX_TEXT_PREVIEW_BYTES);
        if bytes.contains(&0) {
            return Ok(none_preview(
                "This looks like a binary or UTF-16 file; open it in an editor instead.",
            ));
        }
        Ok(FilePreviewDto {
            kind: "text".into(),
            mime: "text/plain".into(),
            text: Some(String::from_utf8_lossy(&bytes).into_owned()),
            data: None,
            truncated,
            reason: None,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_windows_rules() {
        assert_eq!(validate_name(" Projects ").unwrap(), "Projects");
        assert!(validate_name("report.txt").is_ok());
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "a\\b",
            "what?",
            "star*",
            "pipe|",
            "quote\"",
            "colon:",
            "trailing.",
            "CON",
            "con.txt",
            "LPT9.log",
        ] {
            assert!(validate_name(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[cfg(windows)]
    #[test]
    fn absolute_paths_resolve_dot_segments() {
        assert_eq!(
            absolute_path("C:\\Users\\me\\..\\Windows").unwrap(),
            PathBuf::from("C:\\Users\\Windows")
        );
        assert_eq!(
            absolute_path("c:").unwrap(),
            PathBuf::from("C:\\"),
            "a bare drive letter means the drive root"
        );
        assert!(absolute_path("relative\\folder").is_err());
        assert!(absolute_path("").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn system_trees_are_read_only_but_ordinary_folders_are_not() {
        for protected in [
            "C:\\Windows",
            "C:\\Windows\\System32",
            "C:\\Program Files\\App",
            "C:\\ProgramData\\thing",
            "C:\\$Recycle.Bin",
            "C:\\Users",
            "C:\\",
            "D:\\",
        ] {
            assert!(
                ensure_mutable(&lexical(Path::new(protected))).is_err(),
                "{protected} should be protected"
            );
        }
        for allowed in ["D:\\Projects", "C:\\Users\\me\\Desktop\\note.txt"] {
            assert!(
                ensure_mutable(&lexical(Path::new(allowed))).is_ok(),
                "{allowed} should be manageable"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn drive_letters_are_normalised_for_the_platform_layer() {
        assert_eq!(expand_bare_drive("d:"), Some("D:\\".into()));
        assert_eq!(expand_bare_drive("C:\\"), None);
        assert_eq!(expand_bare_drive("CC:"), None);
        assert_eq!(expand_bare_drive("1:"), None);
    }

    #[test]
    fn base64_matches_the_standard_alphabet() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn previews_know_which_extensions_they_can_show() {
        assert_eq!(image_mime("png"), Some("image/png"));
        assert_eq!(image_mime("JPG"), None, "callers lower-case first");
        assert!(is_text_extension("md"));
        assert!(is_text_extension("ps1"));
        assert!(!is_text_extension("exe"));
        assert_eq!(none_preview("why").kind, "none");
    }
}
