//! Password vault.
//!
//! Entry metadata (title, username, URL, notes, tags) lives in
//! `credentials.json` in the app data folder. Each password lives in the OS
//! credential vault (Windows Credential Manager / macOS Keychain) under the
//! entry id, so it is never written to disk by us and never returned by a list
//! command — only `credential_reveal` hands one back, on an explicit action.
//!
//! Export is self-contained: a versioned JSON payload sealed with Argon2id +
//! AES-256-GCM under a passphrase the user types. The file starts with
//! `NXVLT001` so a wrong file is rejected before any crypto runs.
//!
//! Import also accepts plaintext `.json` and `.csv` files for moving in from
//! other managers. Those formats are never written by Nexus (they expose the
//! passwords), so the native confirmation calls that out explicitly. Every
//! format is additive and skips an entry whose title + username already exist.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::Argon2;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use zeroize::Zeroize;

use crate::commands::{blocking, confirm_action};
use crate::error::{AppError, AppResult};

const FILE: &str = "credentials.json";
const SERVICE: &str = "nexus-console.credentials";

const EXPORT_MAGIC: &[u8; 8] = b"NXVLT001";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const EXPORT_VERSION: u32 = 1;

const MAX_TITLE: usize = 120;
const MAX_USERNAME: usize = 256;
const MAX_URL: usize = 2048;
const MAX_NOTES: usize = 10_000;
const MAX_TAGS: usize = 10;
const MAX_TAG: usize = 32;
const MAX_PASSWORD: usize = 1024;

/// Plaintext imports are held in memory only; cap them so a mis-picked huge
/// file cannot exhaust the app.
const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;
const MAX_IMPORT_ENTRIES: usize = 10_000;

const UPPERCASE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWERCASE: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const NUMBERS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{};:,.?/";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredCredential {
    id: String,
    title: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    created_ms: u64,
    #[serde(default)]
    updated_ms: u64,
}

/// What the list sends. `hasPassword` is the only password-shaped fact that
/// crosses IPC unasked; the secret itself needs `credential_reveal`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialDto {
    pub id: String,
    pub title: String,
    pub username: String,
    pub url: Option<String>,
    pub notes: Option<String>,
    pub tags: Vec<String>,
    pub has_password: bool,
    pub created_ms: u64,
    pub updated_ms: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialInput {
    /// `None` creates an entry; `Some` updates that entry.
    pub id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub username: String,
    pub url: Option<String>,
    pub notes: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// `Some` stores this password (an empty string removes it); `None` keeps
    /// whatever the vault already holds.
    pub password: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportEntry {
    // Aliases cover the common field names in hand-written and third-party
    // JSON exports. CSV headers are matched case-insensitively elsewhere.
    #[serde(default, alias = "name", alias = "displayName")]
    title: String,
    #[serde(default, alias = "login", alias = "user", alias = "email")]
    username: String,
    #[serde(default, alias = "pass", alias = "pwd")]
    password: Option<String>,
    #[serde(default, alias = "website", alias = "uri", alias = "link")]
    url: Option<String>,
    #[serde(default, alias = "note", alias = "comment", alias = "comments")]
    notes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_tags")]
    tags: Vec<String>,
}

/// Accept `["a", "b"]` or `"a;b"` / `"a|b"` / `"a,b"` for tags, so a plain
/// JSON export does not need to reshape its tag field.
fn deserialize_tags<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Tags {
        List(Vec<String>),
        Text(String),
    }
    match Option::<Tags>::deserialize(deserializer)? {
        None => Ok(Vec::new()),
        Some(Tags::List(list)) => Ok(list),
        Some(Tags::Text(text)) => Ok(split_tags(&text)),
    }
}

fn split_tags(raw: &str) -> Vec<String> {
    raw.split([';', '|', ','])
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect()
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportPayload {
    version: u32,
    exported_ms: u64,
    entries: Vec<ExportEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImportFormat {
    NxVault,
    Json,
    Csv,
}

impl ImportFormat {
    fn as_str(self) -> &'static str {
        match self {
            ImportFormat::NxVault => "nxvault",
            ImportFormat::Json => "json",
            ImportFormat::Csv => "csv",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummaryDto {
    pub imported: usize,
    pub skipped: usize,
    pub format: String,
}

fn store_path(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(FILE))
        .map_err(|e| AppError::Io(format!("no app data folder: {e}")))
}

fn load(path: &Path) -> AppResult<Vec<StoredCredential>> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&raw).map_err(|e| AppError::Parse(format!("{FILE} is not readable: {e}")))
}

fn save(path: &Path, entries: &[StoredCredential]) -> AppResult<()> {
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| AppError::Io(format!("cannot encode {FILE}: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .map_err(|e| AppError::Io(format!("cannot write {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        AppError::Io(format!("cannot replace {}: {e}", path.display()))
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// --- credential vault -------------------------------------------------------

#[cfg(any(windows, target_os = "macos"))]
fn store_password(id: &str, password: &str) -> AppResult<()> {
    keyring::Entry::new(SERVICE, id)
        .and_then(|entry| entry.set_password(password))
        .map_err(|e| AppError::Shell(format!("credential vault refused the password: {e}")))
}

#[cfg(any(windows, target_os = "macos"))]
fn read_password(id: &str) -> AppResult<Option<String>> {
    let entry = keyring::Entry::new(SERVICE, id)
        .map_err(|e| AppError::Shell(format!("credential vault: {e}")))?;
    match entry.get_password() {
        Ok(password) => Ok(Some(password)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::Shell(format!("credential vault: {e}"))),
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn delete_password(id: &str) -> AppResult<()> {
    let entry = keyring::Entry::new(SERVICE, id)
        .map_err(|e| AppError::Shell(format!("credential vault: {e}")))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::Shell(format!("credential vault: {e}"))),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn store_password(_id: &str, _password: &str) -> AppResult<()> {
    Err(AppError::Unsupported(
        "saving passwords needs the Windows credential vault or the macOS Keychain".into(),
    ))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read_password(_id: &str) -> AppResult<Option<String>> {
    Ok(None)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn delete_password(_id: &str) -> AppResult<()> {
    Ok(())
}

// --- validation -------------------------------------------------------------

fn validated_title(title: &str) -> AppResult<String> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE {
        return Err(AppError::InvalidName(format!(
            "title must be 1–{MAX_TITLE} characters"
        )));
    }
    if title.chars().any(char::is_control) {
        return Err(AppError::InvalidName(
            "title must not contain control characters".into(),
        ));
    }
    Ok(title.to_string())
}

fn validated_username(username: &str) -> AppResult<String> {
    let username = username.trim();
    if username.chars().count() > MAX_USERNAME {
        return Err(AppError::InvalidName(format!(
            "username must be at most {MAX_USERNAME} characters"
        )));
    }
    if username.chars().any(char::is_control) {
        return Err(AppError::InvalidName(
            "username must not contain control characters".into(),
        ));
    }
    Ok(username.to_string())
}

fn validated_url(url: Option<&str>) -> AppResult<Option<String>> {
    let Some(url) = url.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if url.len() > MAX_URL {
        return Err(AppError::InvalidName(format!(
            "URL must be at most {MAX_URL} characters"
        )));
    }
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(AppError::InvalidName(
            "URL must start with http:// or https://".into(),
        ));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::InvalidName(
            "URL must not contain spaces or control characters".into(),
        ));
    }
    Ok(Some(url.to_string()))
}

fn validated_notes(notes: Option<&str>) -> AppResult<Option<String>> {
    let Some(notes) = notes.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if notes.chars().count() > MAX_NOTES {
        return Err(AppError::InvalidName(format!(
            "notes must be at most {MAX_NOTES} characters"
        )));
    }
    if notes
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(AppError::InvalidName(
            "notes must not contain control characters".into(),
        ));
    }
    Ok(Some(notes.to_string()))
}

fn validated_tags(tags: &[String]) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > MAX_TAG {
            return Err(AppError::InvalidName(format!(
                "tags must be at most {MAX_TAG} characters"
            )));
        }
        if tag.chars().any(char::is_control) {
            return Err(AppError::InvalidName(
                "tags must not contain control characters".into(),
            ));
        }
        if !out.iter().any(|kept| kept.eq_ignore_ascii_case(tag)) {
            out.push(tag.to_string());
        }
    }
    if out.len() > MAX_TAGS {
        return Err(AppError::InvalidName(format!(
            "at most {MAX_TAGS} tags per entry"
        )));
    }
    Ok(out)
}

// --- fallback tags ----------------------------------------------------------

/// Registrable-ish domain used as a fallback tag when an import row carries no
/// tags. Subdomains are dropped (`mail.google.com` → `google.com`) and a small
/// list of common two-part public suffixes is honoured (`shop.example.co.uk` →
/// `example.co.uk`). No public-suffix crate is pulled in for this one job.
fn main_domain(url: &str) -> Option<String> {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme);
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        // IPv6 literal such as `[::1]:8080`.
        rest.split(']').next().unwrap_or(rest)
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    let host = host.trim_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }

    let labels: Vec<&str> = host.split('.').filter(|label| !label.is_empty()).collect();
    if labels.len() <= 2 {
        return Some(host);
    }

    const TWO_PART_SUFFIXES: &[&str] = &[
        "co.uk", "org.uk", "gov.uk", "ac.uk", "me.uk", "net.uk", "co.in", "net.in", "org.in",
        "gov.in", "co.nz", "net.nz", "org.nz", "co.jp", "ne.jp", "or.jp", "com.au", "net.au",
        "org.au", "co.za", "org.za", "com.br", "com.mx", "com.tr", "com.sg", "com.hk", "com.tw",
        "com.cn", "com.pk", "com.bd", "co.id", "co.kr", "com.my", "com.ph", "com.vn", "co.th",
        "com.sa", "com.ae", "co.il", "com.ar", "com.co", "com.pe", "com.uy", "com.ve", "com.ec",
        "com.ng", "co.ke", "co.tz", "com.gh", "com.eg", "com.ua", "com.pl", "com.ru", "co.at",
        "or.at", "co.no", "co.dk", "com.se", "com.fi", "com.es", "com.pt", "com.gr", "com.it",
        "co.it",
    ];
    let last_two = labels[labels.len() - 2..].join(".");
    let take = if TWO_PART_SUFFIXES.contains(&last_two.as_str()) {
        3
    } else {
        2
    };
    Some(labels[labels.len().saturating_sub(take)..].join("."))
}

/// Tags for a row that did not carry any: the main domain when the URL is
/// valid, otherwise the entry title. Values are clipped to `MAX_TAG` so a long
/// name can never invalidate the whole tag list.
fn fallback_tags(title: &str, url: Option<&str>) -> Vec<String> {
    let candidate = url.and_then(main_domain).or_else(|| {
        let title = title.trim();
        if title.is_empty() {
            None
        } else {
            Some(title.to_string())
        }
    });
    candidate
        .map(|tag| tag.chars().take(MAX_TAG).collect::<String>())
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty() && !tag.chars().any(char::is_control))
        .into_iter()
        .collect()
}

fn validated_password(password: &str) -> AppResult<()> {
    if password.len() > MAX_PASSWORD {
        return Err(AppError::InvalidName(format!(
            "password must be at most {MAX_PASSWORD} characters"
        )));
    }
    if password.chars().any(char::is_control) {
        return Err(AppError::InvalidName(
            "password must not contain control characters".into(),
        ));
    }
    Ok(())
}

fn validated_passphrase(passphrase: &str) -> AppResult<()> {
    if passphrase.chars().count() < 8 {
        return Err(AppError::InvalidName(
            "the passphrase needs at least 8 characters".into(),
        ));
    }
    if passphrase.chars().count() > 1024 {
        return Err(AppError::InvalidName("the passphrase is too long".into()));
    }
    if passphrase.chars().any(char::is_control) {
        return Err(AppError::InvalidName(
            "the passphrase must not contain control characters".into(),
        ));
    }
    Ok(())
}

fn dto(entry: &StoredCredential) -> CredentialDto {
    CredentialDto {
        id: entry.id.clone(),
        title: entry.title.clone(),
        username: entry.username.clone(),
        url: entry.url.clone(),
        notes: entry.notes.clone(),
        tags: entry.tags.clone(),
        has_password: read_password(&entry.id).ok().flatten().is_some(),
        created_ms: entry.created_ms,
        updated_ms: entry.updated_ms,
    }
}

// --- encryption -------------------------------------------------------------

fn derive_key(passphrase: &str, salt: &[u8]) -> AppResult<[u8; 32]> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| AppError::Shell(format!("key derivation failed: {e}")))?;
    Ok(key)
}

fn encrypt(plain: &[u8], passphrase: &str) -> AppResult<Vec<u8>> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    let mut rng = OsRng;
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce);

    let mut key = derive_key(passphrase, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| AppError::Shell("cipher setup failed".into()))?;
    let sealed = cipher.encrypt(Nonce::from_slice(&nonce), plain);
    key.zeroize();
    let sealed = sealed.map_err(|_| AppError::Shell("encryption failed".into()))?;

    let mut out = Vec::with_capacity(EXPORT_MAGIC.len() + SALT_LEN + NONCE_LEN + sealed.len());
    out.extend_from_slice(EXPORT_MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

fn decrypt(bytes: &[u8], passphrase: &str) -> AppResult<Vec<u8>> {
    let header = EXPORT_MAGIC.len() + SALT_LEN + NONCE_LEN;
    if bytes.len() <= header || &bytes[..EXPORT_MAGIC.len()] != EXPORT_MAGIC {
        return Err(AppError::Parse(
            "that file is not a Nexus vault export".into(),
        ));
    }
    let salt = &bytes[EXPORT_MAGIC.len()..EXPORT_MAGIC.len() + SALT_LEN];
    let nonce = &bytes[EXPORT_MAGIC.len() + SALT_LEN..header];
    let ciphertext = &bytes[header..];

    let mut key = derive_key(passphrase, salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| AppError::Shell("cipher setup failed".into()))?;
    let plain = cipher.decrypt(Nonce::from_slice(nonce), ciphertext);
    key.zeroize();
    plain.map_err(|_| AppError::Forbidden("wrong passphrase, or the export file is damaged".into()))
}

// --- plaintext import -------------------------------------------------------

/// Decide what the picked file is. Extension is a hint, but content wins: the
/// `NXVLT001` magic always means the encrypted format, and an `.nxvault` file
/// without it is a corrupt/old export rather than CSV.
fn detect_format(bytes: &[u8], path: &Path) -> AppResult<ImportFormat> {
    if bytes.starts_with(EXPORT_MAGIC) {
        return Ok(ImportFormat::NxVault);
    }
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension == "nxvault" {
        return Err(AppError::Parse(
            "that .nxvault file is not a valid Nexus vault export".into(),
        ));
    }
    if extension == "json" {
        return Ok(ImportFormat::Json);
    }
    if extension == "csv" {
        return Ok(ImportFormat::Csv);
    }

    let text = std::str::from_utf8(bytes).map_err(|_| {
        AppError::Parse("that file is not a Nexus vault, JSON or CSV export".into())
    })?;
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if text.is_empty() {
        return Err(AppError::Parse("that file is empty".into()));
    }
    if text.starts_with('{') || text.starts_with('[') {
        Ok(ImportFormat::Json)
    } else {
        Ok(ImportFormat::Csv)
    }
}

/// A JSON export may be a bare array of entries or `{ "entries": [...] }`
/// (the shape of a decrypted Nexus export). A single object is treated as one
/// entry, which makes hand-written files forgiving.
fn parse_json_entries(bytes: &[u8]) -> AppResult<Vec<ExportEntry>> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| AppError::Parse(format!("that file is not valid JSON: {error}")))?;
    let items = match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(mut map) => {
            let envelope = map
                .remove("entries")
                .or_else(|| map.remove("Entries"))
                .or_else(|| map.remove("items"))
                .or_else(|| map.remove("Items"));
            match envelope {
                Some(serde_json::Value::Array(items)) => items,
                Some(_) => {
                    return Err(AppError::Parse(
                        "the entries field in that JSON file is not an array".into(),
                    ))
                }
                None => vec![serde_json::Value::Object(map)],
            }
        }
        _ => {
            return Err(AppError::Parse(
                "a JSON export must be an array of entries or an object with an entries array"
                    .into(),
            ))
        }
    };
    items
        .into_iter()
        .map(|item| {
            serde_json::from_value::<ExportEntry>(item)
                .map_err(|error| AppError::Parse(format!("invalid JSON vault entry: {error}")))
        })
        .collect()
}

/// Pick the delimiter from the header line. Spreadsheet exports are often
/// tab- or semicolon-separated even when saved with a `.csv` name, so the
/// delimiter with the most occurrences outside quotes wins.
fn detect_delimiter(input: &str) -> char {
    let header = input
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    let mut in_quotes = false;
    let mut tabs = 0usize;
    let mut semicolons = 0usize;
    let mut commas = 0usize;
    for ch in header.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if !in_quotes {
            match ch {
                '\t' => tabs += 1,
                ';' => semicolons += 1,
                ',' => commas += 1,
                _ => {}
            }
        }
    }
    if tabs > commas && tabs >= semicolons {
        '\t'
    } else if semicolons > commas && semicolons > tabs {
        ';'
    } else {
        ','
    }
}

/// Small RFC 4180 reader: quoted fields, doubled quotes and embedded newlines
/// are handled without pulling in a CSV dependency for one import path.
fn parse_csv_rows(input: &str, delimiter: char) -> AppResult<Vec<Vec<String>>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = input.chars().peekable();
    let mut in_quotes = false;
    let mut saw_content = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => {
                in_quotes = true;
                saw_content = true;
            }
            ch if ch == delimiter => {
                row.push(std::mem::take(&mut field));
                saw_content = true;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                saw_content = false;
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                saw_content = false;
            }
            _ => {
                field.push(ch);
                saw_content = true;
            }
        }
    }

    if in_quotes {
        return Err(AppError::Parse(
            "the CSV file has an unterminated quoted field".into(),
        ));
    }
    if saw_content || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// Header-driven CSV import. Only `title` (or `name`) is required; every other
/// column is optional. Header names are matched case-insensitively and accept
/// the aliases people get from other password managers.
fn parse_csv_entries(bytes: &[u8]) -> AppResult<Vec<ExportEntry>> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| AppError::Parse("the CSV file must be UTF-8 text".into()))?;
    let text = text.trim_start_matches('\u{feff}');
    let rows = parse_csv_rows(text, detect_delimiter(text))?;
    let header_at = rows
        .iter()
        .position(|row| row.iter().any(|field| !field.trim().is_empty()))
        .ok_or_else(|| AppError::Parse("the CSV file is empty".into()))?;
    let header = &rows[header_at];

    let column = |names: &[&str]| -> Option<usize> {
        header.iter().position(|cell| {
            let cell = cell.trim();
            names.iter().any(|name| cell.eq_ignore_ascii_case(name))
        })
    };
    let title_at = column(&["title", "name", "displayname", "display_name"])
        .ok_or_else(|| AppError::Parse("the CSV needs a title or name column".into()))?;
    let username_at = column(&["username", "login", "user", "email"]);
    let password_at = column(&["password", "pass", "pwd"]);
    let url_at = column(&["url", "website", "uri", "link"]);
    let notes_at = column(&["notes", "note", "comment", "comments"]);
    let tags_at = column(&["tags", "tag", "labels", "label"]);

    let value = |row: &[String], at: Option<usize>| -> Option<String> {
        at.and_then(|index| row.get(index))
            .map(|field| field.trim().to_string())
            .filter(|field| !field.is_empty())
    };

    let mut entries = Vec::new();
    for row in rows.iter().skip(header_at + 1) {
        if row.iter().all(|field| field.trim().is_empty()) {
            continue;
        }
        entries.push(ExportEntry {
            title: value(row, Some(title_at)).unwrap_or_default(),
            username: value(row, username_at).unwrap_or_default(),
            password: value(row, password_at),
            url: value(row, url_at),
            notes: value(row, notes_at),
            tags: value(row, tags_at)
                .map(|raw| split_tags(&raw))
                .unwrap_or_default(),
        });
    }
    Ok(entries)
}

// --- commands ---------------------------------------------------------------

#[tauri::command]
pub async fn credentials_list(app: AppHandle) -> AppResult<Vec<CredentialDto>> {
    blocking(move || {
        let path = store_path(&app)?;
        let mut entries = load(&path)?;
        entries.sort_by_key(|entry| entry.title.to_lowercase());
        Ok(entries.iter().map(dto).collect())
    })
    .await
}

#[tauri::command]
pub async fn credential_save(app: AppHandle, input: CredentialInput) -> AppResult<CredentialDto> {
    blocking(move || {
        let path = store_path(&app)?;
        let mut entries = load(&path)?;

        let title = validated_title(&input.title)?;
        let username = validated_username(&input.username)?;
        let url = validated_url(input.url.as_deref())?;
        let notes = validated_notes(input.notes.as_deref())?;
        let tags = validated_tags(&input.tags)?;
        if let Some(password) = input.password.as_deref() {
            validated_password(password)?;
        }

        let index = match input.id.as_deref() {
            Some(id) => Some(
                entries
                    .iter()
                    .position(|entry| entry.id == id)
                    .ok_or_else(|| AppError::NotFound("that entry no longer exists".into()))?,
            ),
            None => None,
        };

        let stamp = now_ms();
        let entry = match index {
            Some(index) => {
                let entry = &mut entries[index];
                entry.title = title;
                entry.username = username;
                entry.url = url;
                entry.notes = notes;
                entry.tags = tags;
                entry.updated_ms = stamp;
                entry.clone()
            }
            None => {
                let entry = StoredCredential {
                    id: uuid::Uuid::new_v4().to_string(),
                    title,
                    username,
                    url,
                    notes,
                    tags,
                    created_ms: stamp,
                    updated_ms: stamp,
                };
                entries.push(entry.clone());
                entry
            }
        };

        // Store the secret before the metadata, so a failed keyring write never
        // leaves a row claiming to have a password it doesn't have.
        if let Some(password) = input.password.as_deref() {
            if password.is_empty() {
                delete_password(&entry.id)?;
            } else {
                store_password(&entry.id, password)?;
            }
        }

        save(&path, &entries)?;
        Ok(dto(&entry))
    })
    .await
}

#[tauri::command]
pub async fn credential_delete(app: AppHandle, id: String) -> AppResult<()> {
    crate::app_lock::guard(&app, crate::app_lock::DELETE_CREDENTIAL)?;
    blocking(move || {
        let path = store_path(&app)?;
        let mut entries = load(&path)?;
        let index = entries
            .iter()
            .position(|entry| entry.id == id)
            .ok_or_else(|| AppError::NotFound("that entry no longer exists".into()))?;
        let entry = entries.remove(index);

        confirm_action(
            &app,
            "Delete this vault entry?",
            &format!(
                "“{}” and its saved password will be removed from this machine. \
                 This cannot be undone.",
                entry.title
            ),
            "Delete",
            true,
        )?;

        delete_password(&entry.id)?;
        save(&path, &entries)
    })
    .await
}

/// Delete several entries behind ONE native confirmation. Looping
/// `credential_delete` would raise one dialog per row, which is unusable for a
/// bulk selection. Unknown ids are ignored (the visible list can be stale) and
/// the command reports how many entries were actually removed.
#[tauri::command]
pub async fn credential_delete_many(app: AppHandle, ids: Vec<String>) -> AppResult<usize> {
    crate::app_lock::guard(&app, crate::app_lock::DELETE_CREDENTIALS)?;
    blocking(move || {
        let mut wanted: Vec<String> = Vec::new();
        for id in ids {
            if !id.is_empty() && !wanted.contains(&id) {
                wanted.push(id);
            }
        }
        if wanted.is_empty() {
            return Ok(0);
        }

        let path = store_path(&app)?;
        let entries = load(&path)?;
        let selected: Vec<&StoredCredential> = entries
            .iter()
            .filter(|entry| wanted.contains(&entry.id))
            .collect();
        if selected.is_empty() {
            return Err(AppError::NotFound("those entries no longer exist".into()));
        }

        // Name a few so the dialog is informative without becoming a wall of
        // text when dozens of rows are selected.
        let mut lines: Vec<String> = selected
            .iter()
            .map(|entry| format!("• {}", entry.title))
            .collect();
        let listed = lines.len().min(10);
        lines.truncate(listed);
        let mut message = format!(
            "{} entries and their saved passwords will be removed from this machine. \
             This cannot be undone.\n\n{}",
            selected.len(),
            lines.join("\n")
        );
        if selected.len() > listed {
            message.push_str(&format!("\n…and {} more", selected.len() - listed));
        }

        confirm_action(
            &app,
            "Delete these vault entries?",
            &message,
            "Delete",
            true,
        )?;

        // Deleting a secret cannot be undone, so persist metadata for exactly
        // the entries whose password was removed, even if one delete fails.
        let mut removed: Vec<String> = Vec::new();
        let mut failure: Option<AppError> = None;
        for entry in &selected {
            match delete_password(&entry.id) {
                Ok(()) => removed.push(entry.id.clone()),
                Err(error) => {
                    if failure.is_none() {
                        failure = Some(error);
                    }
                }
            }
        }

        let keep: Vec<StoredCredential> = entries
            .into_iter()
            .filter(|entry| !removed.contains(&entry.id))
            .collect();
        save(&path, &keep)?;

        if let Some(error) = failure {
            return Err(error);
        }
        Ok(removed.len())
    })
    .await
}

#[tauri::command]
pub async fn credential_reveal(app: AppHandle, id: String) -> AppResult<String> {
    crate::app_lock::guard(&app, crate::app_lock::REVEAL_CREDENTIAL)?;
    blocking(move || {
        let path = store_path(&app)?;
        let entries = load(&path)?;
        if !entries.iter().any(|entry| entry.id == id) {
            return Err(AppError::NotFound("that entry no longer exists".into()));
        }
        read_password(&id)?
            .ok_or_else(|| AppError::NotFound("no password is saved for this entry".into()))
    })
    .await
}

/// Generate a password locally with the OS RNG. Every selected set is
/// guaranteed at least one character; the rest is drawn from the union.
#[tauri::command]
pub fn credential_generate(
    length: u8,
    uppercase: bool,
    lowercase: bool,
    numbers: bool,
    symbols: bool,
) -> AppResult<String> {
    let length = length as usize;
    if !(8..=128).contains(&length) {
        return Err(AppError::InvalidName(
            "length must be between 8 and 128".into(),
        ));
    }

    let mut sets: Vec<&[u8]> = Vec::new();
    if uppercase {
        sets.push(UPPERCASE);
    }
    if lowercase {
        sets.push(LOWERCASE);
    }
    if numbers {
        sets.push(NUMBERS);
    }
    if symbols {
        sets.push(SYMBOLS);
    }
    if sets.is_empty() {
        return Err(AppError::InvalidName(
            "pick at least one character set".into(),
        ));
    }

    let mut rng = OsRng;
    let mut chars: Vec<u8> = Vec::with_capacity(length);
    for set in &sets {
        chars.push(set[(rng.next_u32() as usize) % set.len()]);
    }
    let pool: Vec<u8> = sets.iter().flat_map(|set| set.iter().copied()).collect();
    while chars.len() < length {
        chars.push(pool[(rng.next_u32() as usize) % pool.len()]);
    }
    for index in (1..chars.len()).rev() {
        let swap = (rng.next_u32() as usize) % (index + 1);
        chars.swap(index, swap);
    }

    String::from_utf8(chars)
        .map_err(|_| AppError::Shell("the generator produced invalid text".into()))
}

#[tauri::command]
pub async fn credential_export(app: AppHandle, passphrase: String) -> AppResult<Option<String>> {
    crate::app_lock::guard(&app, crate::app_lock::EXPORT_CREDENTIALS)?;
    blocking(move || {
        use tauri_plugin_dialog::DialogExt;

        validated_passphrase(&passphrase)?;
        let path = store_path(&app)?;
        let entries = load(&path)?;
        if entries.is_empty() {
            return Err(AppError::InvalidName(
                "the vault is empty — there is nothing to export".into(),
            ));
        }

        let mut export = Vec::with_capacity(entries.len());
        for entry in &entries {
            export.push(ExportEntry {
                title: entry.title.clone(),
                username: entry.username.clone(),
                password: read_password(&entry.id)?,
                url: entry.url.clone(),
                notes: entry.notes.clone(),
                tags: entry.tags.clone(),
            });
        }
        let payload = ExportPayload {
            version: EXPORT_VERSION,
            exported_ms: now_ms(),
            entries: export,
        };
        let mut plain = serde_json::to_vec(&payload)
            .map_err(|e| AppError::Io(format!("cannot encode the export: {e}")))?;
        let sealed = encrypt(&plain, &passphrase);
        plain.zeroize();
        let sealed = sealed?;

        let Some(target) = app
            .dialog()
            .file()
            .set_title("Export the vault")
            .add_filter("Nexus vault", &["nxvault"])
            .set_file_name("nexus-vault.nxvault")
            .blocking_save_file()
            .and_then(|file| file.into_path().ok())
        else {
            return Ok(None);
        };

        std::fs::write(&target, sealed)
            .map_err(|e| AppError::Io(format!("cannot write {}: {e}", target.display())))?;
        Ok(Some(target.to_string_lossy().into_owned()))
    })
    .await
}

/// Shared tail of every import format: validate, skip duplicates, store
/// passwords, then persist the metadata in one write.
fn apply_import(
    app: &AppHandle,
    entries: Vec<ExportEntry>,
    kind: ImportFormat,
) -> AppResult<ImportSummaryDto> {
    let path = store_path(app)?;
    let mut stored = load(&path)?;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    let stamp = now_ms();

    for item in entries {
        let Ok(title) = validated_title(&item.title) else {
            skipped += 1;
            continue;
        };
        let Ok(username) = validated_username(&item.username) else {
            skipped += 1;
            continue;
        };
        if stored.iter().any(|entry| {
            entry.title.eq_ignore_ascii_case(&title)
                && entry.username.eq_ignore_ascii_case(&username)
        }) {
            skipped += 1;
            continue;
        }

        let id = uuid::Uuid::new_v4().to_string();
        if let Some(password) = item.password.as_deref().filter(|value| !value.is_empty()) {
            if validated_password(password).is_err() {
                skipped += 1;
                continue;
            }
            if let Err(error) = store_password(&id, password) {
                let _ = delete_password(&id);
                return Err(error);
            }
        }

        let url = validated_url(item.url.as_deref()).unwrap_or(None);
        let tags = if item.tags.iter().all(|tag| tag.trim().is_empty()) {
            // No tags in the source: fall back to the main domain (or the name
            // when there is no usable URL) so every imported row is findable.
            fallback_tags(&title, url.as_deref())
        } else {
            validated_tags(&item.tags).unwrap_or_default()
        };

        stored.push(StoredCredential {
            id,
            title,
            username,
            url,
            notes: validated_notes(item.notes.as_deref()).unwrap_or(None),
            tags,
            created_ms: stamp,
            updated_ms: stamp,
        });
        imported += 1;
    }

    save(&path, &stored)?;
    Ok(ImportSummaryDto {
        imported,
        skipped,
        format: kind.as_str().to_string(),
    })
}

#[tauri::command]
pub async fn credential_import(
    app: AppHandle,
    passphrase: Option<String>,
) -> AppResult<Option<ImportSummaryDto>> {
    crate::app_lock::guard(&app, crate::app_lock::IMPORT_CREDENTIALS)?;
    blocking(move || {
        use tauri_plugin_dialog::DialogExt;

        let Some(source) = app
            .dialog()
            .file()
            .set_title("Import a vault")
            .add_filter("Vault files", &["nxvault", "json", "csv"])
            .add_filter("Nexus vault", &["nxvault"])
            .add_filter("JSON", &["json"])
            .add_filter("CSV", &["csv"])
            .blocking_pick_file()
            .and_then(|file| file.into_path().ok())
        else {
            return Ok(None);
        };

        let bytes = std::fs::read(&source)
            .map_err(|e| AppError::Io(format!("cannot read {}: {e}", source.display())))?;
        if bytes.len() > MAX_IMPORT_BYTES {
            return Err(AppError::InvalidName(
                "that import file is larger than 10 MB".into(),
            ));
        }

        let kind = detect_format(&bytes, &source)?;
        let entries = match kind {
            ImportFormat::NxVault => {
                let passphrase = passphrase
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| {
                        AppError::InvalidName(
                            "this .nxvault file is encrypted — enter its passphrase and try again"
                                .into(),
                        )
                    })?;
                validated_passphrase(passphrase)?;

                let mut plain = decrypt(&bytes, passphrase)?;
                let payload: ExportPayload = serde_json::from_slice(&plain).map_err(|e| {
                    AppError::Parse(format!("that file is not a Nexus vault export: {e}"))
                })?;
                plain.zeroize();

                if payload.version != EXPORT_VERSION {
                    return Err(AppError::Parse(format!(
                        "that export uses format version {}, which this build cannot read",
                        payload.version
                    )));
                }
                payload.entries
            }
            ImportFormat::Json => parse_json_entries(&bytes)?,
            ImportFormat::Csv => parse_csv_entries(&bytes)?,
        };

        if entries.is_empty() {
            return Err(AppError::Parse("that import holds no entries".into()));
        }
        if entries.len() > MAX_IMPORT_ENTRIES {
            return Err(AppError::InvalidName(format!(
                "that import holds more than {MAX_IMPORT_ENTRIES} entries"
            )));
        }

        let (title, message) = match kind {
            ImportFormat::NxVault => (
                "Import this vault?".to_string(),
                format!(
                    "{} entries from this encrypted export will be added to your vault. \
                     Entries whose title and username already exist are skipped, never overwritten.",
                    entries.len()
                ),
            ),
            ImportFormat::Json | ImportFormat::Csv => (
                format!("Import this {} file?", kind.as_str().to_uppercase()),
                format!(
                    "{} entries will be added to your vault. Entries whose title and username \
                     already exist are skipped, never overwritten.\n\nThis file is not encrypted — \
                     anyone who can open it can read its passwords. Delete it after importing.",
                    entries.len()
                ),
            ),
        };
        confirm_action(&app, &title, &message, "Import", false)?;

        Ok(Some(apply_import(&app, entries, kind)?))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_round_trip_returns_the_same_payload() {
        let plain = br#"{"version":1,"entries":[]}"#;
        let sealed = encrypt(plain, "correct horse battery").expect("encrypt");
        assert_eq!(&sealed[..EXPORT_MAGIC.len()], &EXPORT_MAGIC[..]);
        let opened = decrypt(&sealed, "correct horse battery").expect("decrypt");
        assert_eq!(opened, plain);
    }

    #[test]
    fn a_wrong_passphrase_never_decrypts() {
        let sealed = encrypt(b"secret payload", "correct horse battery").expect("encrypt");
        assert!(decrypt(&sealed, "wrong horse battery").is_err());
    }

    #[test]
    fn a_foreign_file_is_rejected_before_crypto() {
        let mut bytes = b"NOTAVAULT".to_vec();
        bytes.extend_from_slice(&[0u8; 64]);
        assert!(decrypt(&bytes, "correct horse battery").is_err());
        assert!(decrypt(b"short", "correct horse battery").is_err());
    }

    #[test]
    fn csv_import_reads_quoted_fields_aliases_and_tags() {
        let csv = concat!(
            "name,login,password,website,note,tags\r\n",
            "\"Bank, personal\",me@example.com,\"pa\"\"ss\",https://bank.test,\"line1\nline2\",money;personal\r\n",
            "Router,admin,secret,,,\r\n",
        );
        let entries = parse_csv_entries(csv.as_bytes()).expect("csv");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].title, "Bank, personal");
        assert_eq!(entries[0].username, "me@example.com");
        assert_eq!(entries[0].password.as_deref(), Some("pa\"ss"));
        assert_eq!(entries[0].url.as_deref(), Some("https://bank.test"));
        assert_eq!(entries[0].notes.as_deref(), Some("line1\nline2"));
        assert_eq!(entries[0].tags, vec!["money", "personal"]);
        assert_eq!(entries[1].title, "Router");
        assert_eq!(entries[1].username, "admin");
    }

    #[test]
    fn csv_import_accepts_tab_separated_files() {
        let tsv = concat!(
            "name\turl\tusername\tpassword\tnote\n",
            "GitHub\thttps://github.com\tme@example.com\ts3cret\twork\n",
        );
        let entries = parse_csv_entries(tsv.as_bytes()).expect("tsv");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "GitHub");
        assert_eq!(entries[0].url.as_deref(), Some("https://github.com"));
        assert_eq!(entries[0].username, "me@example.com");
        assert_eq!(entries[0].password.as_deref(), Some("s3cret"));
        assert_eq!(entries[0].notes.as_deref(), Some("work"));
    }

    #[test]
    fn csv_import_needs_a_title_column() {
        let error = parse_csv_entries(b"username,password\nadmin,secret\n").unwrap_err();
        assert!(matches!(error, AppError::Parse(_)));
    }

    #[test]
    fn main_domain_drops_subdomains_and_keeps_two_part_suffixes() {
        assert_eq!(
            main_domain("https://mail.google.com/mail/u/0").as_deref(),
            Some("google.com")
        );
        assert_eq!(
            main_domain("http://www.example.co.uk:8080/path").as_deref(),
            Some("example.co.uk")
        );
        assert_eq!(
            main_domain("https://user:pass@sub.example.com:443/x").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            main_domain("https://github.com").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            main_domain("https://localhost:3000").as_deref(),
            Some("localhost")
        );
        assert_eq!(main_domain(""), None);
    }

    #[test]
    fn fallback_tags_prefer_the_domain_then_the_title() {
        assert_eq!(
            fallback_tags("Google", Some("https://accounts.google.com/signin")),
            vec!["google.com".to_string()]
        );
        assert_eq!(fallback_tags("My Bank", None), vec!["My Bank".to_string()]);
        assert_eq!(fallback_tags("   ", None), Vec::<String>::new());
    }

    #[test]
    fn fallback_tags_clip_a_long_title_to_the_tag_limit() {
        let long = "x".repeat(MAX_TAG + 10);
        let tags = fallback_tags(&long, None);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].chars().count(), MAX_TAG);
    }

    #[test]
    fn json_import_accepts_a_bare_array_or_an_entries_envelope() {
        let bare = br#"[{"title":"A","username":"u","tags":["x","y"]}]"#;
        let entries = parse_json_entries(bare).expect("bare array");
        assert_eq!(entries[0].title, "A");
        assert_eq!(entries[0].tags, vec!["x", "y"]);

        let wrapped = br#"{"version":1,"entries":[{"name":"B","login":"v","tags":"x;y"}]}"#;
        let entries = parse_json_entries(wrapped).expect("envelope");
        assert_eq!(entries[0].title, "B");
        assert_eq!(entries[0].username, "v");
        assert_eq!(entries[0].tags, vec!["x", "y"]);
    }

    #[test]
    fn import_format_uses_magic_extension_and_content() {
        assert_eq!(
            detect_format(EXPORT_MAGIC, Path::new("x.nxvault")).unwrap(),
            ImportFormat::NxVault
        );
        assert_eq!(
            detect_format(br#"[{"title":"x"}]"#, Path::new("x.txt")).unwrap(),
            ImportFormat::Json
        );
        assert_eq!(
            detect_format(b"title,username\nA,b\n", Path::new("x.csv")).unwrap(),
            ImportFormat::Csv
        );
        assert!(detect_format(b"nope", Path::new("x.nxvault")).is_err());
    }

    #[test]
    fn the_generator_honours_length_and_every_selected_set() {
        for _ in 0..50 {
            let generated = credential_generate(24, true, true, true, true).expect("generated");
            assert_eq!(generated.len(), 24);
            assert!(generated.chars().any(|c| c.is_ascii_uppercase()));
            assert!(generated.chars().any(|c| c.is_ascii_lowercase()));
            assert!(generated.chars().any(|c| c.is_ascii_digit()));
            assert!(generated.chars().any(|c| SYMBOLS.contains(&(c as u8))));
            assert!(generated
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || SYMBOLS.contains(&(c as u8))));
        }
    }

    #[test]
    fn the_generator_refuses_an_empty_or_short_request() {
        assert!(credential_generate(4, true, false, false, false).is_err());
        assert!(credential_generate(20, false, false, false, false).is_err());
        assert!(credential_generate(129, true, false, false, false).is_err());
    }

    #[test]
    fn validation_trims_and_rejects_unsafe_values() {
        assert_eq!(validated_title("  Router  ").unwrap(), "Router");
        assert!(validated_title("   ").is_err());
        assert!(validated_title("bad\u{7}title").is_err());
        assert!(validated_url(Some("ftp://example.com")).is_err());
        assert!(validated_url(Some("https://example.com/a b")).is_err());
        assert_eq!(
            validated_url(Some(" https://example.com "))
                .unwrap()
                .as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            validated_tags(&[" api ".into(), "API".into(), "".into()]).unwrap(),
            vec!["api".to_string()]
        );
        assert!(validated_password("ok-password").is_ok());
        assert!(validated_password("bad\u{0}password").is_err());
        assert!(validated_passphrase("short").is_err());
        assert!(validated_passphrase("long enough").is_ok());
    }

    /// Real round-trip through the OS vault. Ignored by default because it
    /// writes to the machine's credential store; run explicitly with
    /// `cargo test real_vault_round_trip -- --ignored`.
    #[test]
    #[ignore = "writes to the real Windows credential vault / macOS Keychain"]
    fn real_vault_round_trip() {
        let id = format!("nexus-test-{}", uuid::Uuid::new_v4());
        store_password(&id, "s3cret-value").expect("store");
        assert_eq!(
            read_password(&id).expect("read").as_deref(),
            Some("s3cret-value")
        );
        delete_password(&id).expect("delete");
        assert_eq!(read_password(&id).expect("read after delete"), None);
    }
}
