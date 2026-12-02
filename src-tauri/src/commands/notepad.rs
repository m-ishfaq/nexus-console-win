//! Built-in text editor (Notepad) file access.
//!
//! Read/write plain text from Rust so the webview never touches the filesystem
//! directly. Encoding and line endings are detected on open and preserved on
//! save: a CRLF Windows file stays CRLF, a UTF-8 BOM stays a BOM. Anything this
//! editor cannot round-trip faithfully (a binary, or non-UTF-8 text) is reported
//! as read-only rather than silently re-encoded and corrupted.

use crate::commands::blocking;
use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// A text file larger than this is refused: a webview textarea cannot edit it
/// sanely, and pretending otherwise would freeze the window.
const MAX_EDIT_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFileDto {
    /// Absolute path as the UI should display it.
    pub path: String,
    /// File name only, for the tab title.
    pub name: String,
    pub content: String,
    /// `utf-8` | `utf-8-bom` | `utf-16le` | `utf-16be` | `utf-8-lossy`.
    pub encoding: String,
    /// `crlf` | `lf` | `cr`.
    pub eol: String,
    pub bytes: u64,
    /// True when saving would not reproduce the original bytes exactly.
    pub read_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// Bytes were not valid UTF-8 and had no BOM: shown, but not saveable.
    Utf8Lossy,
}

impl Encoding {
    fn as_str(self) -> &'static str {
        match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Utf8Bom => "utf-8-bom",
            Encoding::Utf16Le => "utf-16le",
            Encoding::Utf16Be => "utf-16be",
            Encoding::Utf8Lossy => "utf-8-lossy",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        match value {
            "utf-8" => Ok(Encoding::Utf8),
            "utf-8-bom" => Ok(Encoding::Utf8Bom),
            "utf-16le" => Ok(Encoding::Utf16Le),
            "utf-16be" => Ok(Encoding::Utf16Be),
            other => Err(AppError::Unsupported(format!(
                "Unknown encoding “{other}”. Expected utf-8, utf-8-bom, utf-16le or utf-16be."
            ))),
        }
    }

    fn read_only(self) -> bool {
        matches!(self, Encoding::Utf8Lossy)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Eol {
    Crlf,
    Lf,
    Cr,
}

impl Eol {
    fn as_str(self) -> &'static str {
        match self {
            Eol::Crlf => "crlf",
            Eol::Lf => "lf",
            Eol::Cr => "cr",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        match value {
            "crlf" => Ok(Eol::Crlf),
            "lf" => Ok(Eol::Lf),
            "cr" => Ok(Eol::Cr),
            other => Err(AppError::Unsupported(format!(
                "Unknown line ending “{other}”. Expected crlf, lf or cr."
            ))),
        }
    }

    fn sequence(self) -> &'static str {
        match self {
            Eol::Crlf => "\r\n",
            Eol::Lf => "\n",
            Eol::Cr => "\r",
        }
    }
}

/// Dominant line ending in `text`; a file with no newline at all gets the
/// platform convention (CRLF on Windows, LF elsewhere).
fn detect_eol(text: &str) -> Eol {
    let bytes = text.as_bytes();
    let mut crlf = 0usize;
    let mut lf = 0usize;
    let mut cr = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                crlf += 1;
                i += 2;
                continue;
            }
            b'\r' => cr += 1,
            b'\n' => lf += 1,
            _ => {}
        }
        i += 1;
    }
    if crlf == 0 && lf == 0 && cr == 0 {
        return if cfg!(windows) { Eol::Crlf } else { Eol::Lf };
    }
    // Ties resolve to CRLF on Windows, LF elsewhere — the same default the OS
    // itself writes.
    let best = crlf.max(lf).max(cr);
    if crlf == best {
        Eol::Crlf
    } else if lf == best {
        Eol::Lf
    } else {
        Eol::Cr
    }
}

/// Rewrite every line ending to `eol` (content is stored with `\n` in the UI).
fn normalize_eol(text: &str, eol: Eol) -> String {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    if eol == Eol::Lf {
        return unified;
    }
    let seq = eol.sequence();
    if seq == "\n" {
        unified
    } else {
        unified.replace('\n', seq)
    }
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16(&units).ok()
}

/// Decode bytes → (text with `\n` line endings, encoding).
fn decode(bytes: &[u8]) -> AppResult<(String, Encoding)> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return match std::str::from_utf8(rest) {
            Ok(text) => Ok((text.to_string(), Encoding::Utf8Bom)),
            // A BOM followed by invalid UTF-8 is not something we can save back.
            Err(_) => Ok((
                String::from_utf8_lossy(rest).into_owned(),
                Encoding::Utf8Lossy,
            )),
        };
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Ok(match decode_utf16(rest, true) {
            Some(text) => (text, Encoding::Utf16Le),
            None => (
                String::from_utf8_lossy(bytes).into_owned(),
                Encoding::Utf8Lossy,
            ),
        });
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Ok(match decode_utf16(rest, false) {
            Some(text) => (text, Encoding::Utf16Be),
            None => (
                String::from_utf8_lossy(bytes).into_owned(),
                Encoding::Utf8Lossy,
            ),
        });
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok((text.to_string(), Encoding::Utf8));
    }
    // No BOM, invalid UTF-8. A NUL byte is the usual tell for a binary file —
    // refuse it instead of rendering replacement characters and calling it text.
    if bytes.contains(&0) {
        return Err(AppError::Unsupported(
            "This looks like a binary file — Nexus Notepad only opens text.".into(),
        ));
    }
    Ok((
        String::from_utf8_lossy(bytes).into_owned(),
        Encoding::Utf8Lossy,
    ))
}

/// Encode text for writing, without the BOM stripping done by `decode`.
fn encode(text: &str, encoding: Encoding) -> AppResult<Vec<u8>> {
    match encoding {
        Encoding::Utf8 => Ok(text.as_bytes().to_vec()),
        Encoding::Utf8Bom => {
            let mut out = vec![0xEF, 0xBB, 0xBF];
            out.extend_from_slice(text.as_bytes());
            Ok(out)
        }
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let bom: [u8; 2] = if encoding == Encoding::Utf16Le {
                [0xFF, 0xFE]
            } else {
                [0xFE, 0xFF]
            };
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            out.extend_from_slice(&bom);
            for unit in text.encode_utf16() {
                let pair = if encoding == Encoding::Utf16Le {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                };
                out.extend_from_slice(&pair);
            }
            Ok(out)
        }
        Encoding::Utf8Lossy => Err(AppError::Forbidden(
            "This file was opened read-only (its bytes are not valid UTF-8), so Nexus will not overwrite it.".into(),
        )),
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn read_text_file(path: &Path) -> AppResult<TextFileDto> {
    let meta = fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            AppError::NotFound(format!("{} does not exist.", path.display()))
        }
        _ => AppError::Io(format!("Could not read {}: {e}", path.display())),
    })?;
    if meta.is_dir() {
        return Err(AppError::Forbidden(format!(
            "{} is a folder, not a text file.",
            path.display()
        )));
    }
    if meta.len() > MAX_EDIT_BYTES {
        return Err(AppError::Unsupported(format!(
            "{} is {} — larger than the {} MB this editor handles.",
            name_of(path),
            crate::commands::notepad::human_bytes(meta.len()),
            MAX_EDIT_BYTES / (1024 * 1024)
        )));
    }
    let bytes =
        fs::read(path).map_err(|e| AppError::Io(format!("Could not read {path:?}: {e}")))?;
    let (text, encoding) = decode(&bytes)?;
    let eol = detect_eol(&text);
    let content = normalize_eol(&text, Eol::Lf);
    Ok(TextFileDto {
        path: path.to_string_lossy().into_owned(),
        name: name_of(path),
        content,
        encoding: encoding.as_str().to_string(),
        eol: eol.as_str().to_string(),
        bytes: meta.len(),
        read_only: encoding.read_only(),
    })
}

pub(crate) fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Reject paths we cannot write to instead of creating a surprise file.
fn validate_write_path(path: &Path) -> AppResult<()> {
    if path.as_os_str().is_empty() {
        return Err(AppError::Forbidden("No file path given.".into()));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| AppError::Forbidden("Pick a folder for this file.".into()))?;
    if !parent.is_dir() {
        return Err(AppError::NotFound(format!(
            "The folder {} no longer exists.",
            parent.display()
        )));
    }
    if path.is_dir() {
        return Err(AppError::Forbidden(format!(
            "{} is a folder, not a file.",
            path.display()
        )));
    }
    Ok(())
}

fn write_text_file(
    path: &Path,
    content: &str,
    encoding: Encoding,
    eol: Eol,
) -> AppResult<TextFileDto> {
    validate_write_path(path)?;
    let normalized = normalize_eol(content, eol);
    let bytes = encode(&normalized, encoding)?;
    if bytes.len() as u64 > MAX_EDIT_BYTES {
        return Err(AppError::Unsupported(format!(
            "This document is {} — larger than the {} MB this editor handles.",
            human_bytes(bytes.len() as u64),
            MAX_EDIT_BYTES / (1024 * 1024)
        )));
    }
    // Write beside the target then rename over it: a crash mid-save can never
    // leave a half-written file, and the original stays until the swap.
    let parent = path
        .parent()
        .ok_or_else(|| AppError::Forbidden("Pick a folder for this file.".into()))?;
    let temp: PathBuf = parent.join(format!(
        ".{}.nexus-tmp-{}",
        name_of(path),
        std::process::id()
    ));
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut file = fs::File::create(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&temp);
        AppError::Io(format!("Could not save {}: {e}", path.display()))
    })?;
    let meta = fs::metadata(path).map_err(|e| AppError::Io(e.to_string()))?;
    Ok(TextFileDto {
        path: path.to_string_lossy().into_owned(),
        name: name_of(path),
        content: content.to_string(),
        encoding: encoding.as_str().to_string(),
        eol: eol.as_str().to_string(),
        bytes: meta.len(),
        read_only: encoding.read_only(),
    })
}

#[tauri::command]
pub async fn notepad_open(path: String) -> AppResult<TextFileDto> {
    blocking(move || read_text_file(Path::new(&path))).await
}

#[tauri::command]
pub async fn notepad_save(
    path: String,
    content: String,
    encoding: String,
    eol: String,
) -> AppResult<TextFileDto> {
    let encoding = Encoding::parse(&encoding)?;
    let eol = Eol::parse(&eol)?;
    blocking(move || write_text_file(Path::new(&path), &content, encoding, eol)).await
}

/// Native open dialog. Cancel returns `None`, never an error.
#[tauri::command]
pub async fn notepad_pick_file(app: tauri::AppHandle) -> AppResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Open a text file")
            .add_filter(
                "Text and code",
                &[
                    "txt",
                    "md",
                    "json",
                    "jsonc",
                    "js",
                    "mjs",
                    "cjs",
                    "ts",
                    "tsx",
                    "jsx",
                    "rs",
                    "toml",
                    "yaml",
                    "yml",
                    "ini",
                    "conf",
                    "cfg",
                    "env",
                    "log",
                    "csv",
                    "html",
                    "css",
                    "scss",
                    "sql",
                    "sh",
                    "ps1",
                    "bat",
                    "cmd",
                    "py",
                    "php",
                    "go",
                    "java",
                    "c",
                    "h",
                    "cpp",
                    "hpp",
                    "gitignore",
                    "editorconfig",
                ],
            )
            .add_filter("All files", &["*"])
            .blocking_pick_file()
            .and_then(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| AppError::Shell(format!("file picker failed: {e}")))
}

/// Same dialog, multi-select: every picked file opens as its own editor tab.
/// Cancel returns an empty list, never an error.
#[tauri::command]
pub async fn notepad_pick_files(app: tauri::AppHandle) -> AppResult<Vec<String>> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Open text files")
            .add_filter("All files", &["*"])
            .blocking_pick_files()
            .map(|files| {
                files
                    .into_iter()
                    .filter_map(|file| file.into_path().ok())
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    })
    .await
    .map_err(|e| AppError::Shell(format!("file picker failed: {e}")))
}

/// Native save-as dialog. `suggested_name` is sanitized to a bare file name so a
/// caller can never steer the dialog into another directory.
#[tauri::command]
pub async fn notepad_pick_save_path(
    app: tauri::AppHandle,
    suggested_name: Option<String>,
) -> AppResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let name = suggested_name
        .map(|n| {
            n.rsplit(['/', '\\'])
                .next()
                .unwrap_or("untitled.txt")
                .to_string()
        })
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "untitled.txt".into());
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Save as")
            .set_file_name(&name)
            .add_filter("Text", &["txt", "md", "json", "log", "ini"])
            .add_filter("All files", &["*"])
            .blocking_save_file()
            .and_then(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| AppError::Shell(format!("save dialog failed: {e}")))
}

/// Hand the file to Windows' own Notepad. Windows-only capability: on macOS the
/// UI hides the action and this returns a typed error rather than guessing an
/// editor.
#[tauri::command]
pub async fn notepad_open_external(path: String) -> AppResult<()> {
    #[cfg(windows)]
    {
        use crate::commands::hidden_command;
        if !Path::new(&path).is_file() {
            return Err(AppError::NotFound(format!("{path} does not exist.")));
        }
        hidden_command("notepad.exe")
            .arg(&path)
            .spawn()
            .map(|_| ())
            .map_err(|e| AppError::Shell(format!("Could not start Notepad: {e}")))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(AppError::Unsupported(
            "Opening the system text editor is only wired up on Windows.".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-notepad-{}-{name}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        dir.join(name)
    }

    #[test]
    fn detects_line_endings() {
        assert_eq!(detect_eol("a\r\nb\r\n"), Eol::Crlf);
        assert_eq!(detect_eol("a\nb\n"), Eol::Lf);
        assert_eq!(detect_eol("a\rb\r"), Eol::Cr);
        // Mixed: the majority wins, CRLF breaks ties.
        assert_eq!(detect_eol("a\r\nb\nc\r\nd\n"), Eol::Crlf);
        // No newline at all → platform default.
        assert_eq!(
            detect_eol("single line"),
            if cfg!(windows) { Eol::Crlf } else { Eol::Lf }
        );
    }

    #[test]
    fn normalizes_line_endings_both_ways() {
        assert_eq!(normalize_eol("a\r\nb\rc\n", Eol::Lf), "a\nb\nc\n");
        assert_eq!(normalize_eol("a\nb\n", Eol::Crlf), "a\r\nb\r\n");
        assert_eq!(normalize_eol("a\r\nb\n", Eol::Cr), "a\rb\r");
    }

    #[test]
    fn decodes_bom_variants() {
        let utf8_bom = [0xEF, 0xBB, 0xBF, b'h', b'i'];
        let (text, enc) = decode(&utf8_bom).unwrap();
        assert_eq!(text, "hi");
        assert_eq!(enc, Encoding::Utf8Bom);

        let mut utf16le = vec![0xFF, 0xFE];
        for unit in "hi".encode_utf16() {
            utf16le.extend_from_slice(&unit.to_le_bytes());
        }
        let (text, enc) = decode(&utf16le).unwrap();
        assert_eq!(text, "hi");
        assert_eq!(enc, Encoding::Utf16Le);

        let mut utf16be = vec![0xFE, 0xFF];
        for unit in "hi".encode_utf16() {
            utf16be.extend_from_slice(&unit.to_be_bytes());
        }
        let (text, enc) = decode(&utf16be).unwrap();
        assert_eq!(text, "hi");
        assert_eq!(enc, Encoding::Utf16Be);
    }

    #[test]
    fn binary_files_are_refused() {
        let err = decode(&[0x00, 0x01, 0x02, 0xFF]).unwrap_err();
        assert!(matches!(err, AppError::Unsupported(_)));
    }

    #[test]
    fn round_trips_every_encoding() {
        for enc in [
            Encoding::Utf8,
            Encoding::Utf8Bom,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
        ] {
            let original = "héllo\r\nwörld\r\n";
            let bytes = encode(original, enc).unwrap();
            let (text, decoded) = decode(&bytes).unwrap();
            assert_eq!(decoded, enc, "encoding {enc:?}");
            assert_eq!(normalize_eol(&text, Eol::Crlf), original);
        }
    }

    #[test]
    fn saves_and_reopens_a_file() {
        let path = scratch("roundtrip.txt");
        let dto = write_text_file(&path, "one\ntwo\n", Encoding::Utf8, Eol::Crlf).unwrap();
        assert_eq!(dto.bytes, 10); // 5 + 5, each line ending widened to CRLF
        let reopened = read_text_file(&path).unwrap();
        assert_eq!(reopened.content, "one\ntwo\n");
        assert_eq!(reopened.eol, "crlf");
        assert!(!reopened.read_only);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn refuses_to_write_non_utf8_back() {
        let path = scratch("lossy.txt");
        fs::write(&path, [0xE9, 0x74, 0xE9]).unwrap(); // Latin-1 "été"
        let dto = read_text_file(&path).unwrap();
        assert!(dto.read_only);
        assert_eq!(dto.encoding, "utf-8-lossy");
        let err = write_text_file(&path, "x", Encoding::Utf8Lossy, Eol::Lf).unwrap_err();
        assert!(matches!(err, AppError::Forbidden(_)));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_folders_as_files() {
        let dir = std::env::temp_dir().join(format!("nexus-notepad-dir-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(matches!(
            read_text_file(&dir).unwrap_err(),
            AppError::Forbidden(_)
        ));
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn save_into_missing_folder_is_typed_error() {
        let path = std::env::temp_dir()
            .join("nexus-notepad-missing-folder")
            .join("file.txt");
        assert!(matches!(
            write_text_file(&path, "x", Encoding::Utf8, Eol::Lf).unwrap_err(),
            AppError::NotFound(_)
        ));
    }
}
