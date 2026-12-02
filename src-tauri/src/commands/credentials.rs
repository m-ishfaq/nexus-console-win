//! Password vault.
//!
//! Entry metadata (title, username, URL, notes, tags) lives in
//! `credentials.json` in the app data folder. Each password lives in the OS
//! credential vault (Windows Credential Manager / macOS Keychain) under the
//! entry id, so it is never written to disk by us and never returned by a list
//! command — only `credential_reveal` hands one back, on an explicit action.
//!
//! Export/import is self-contained: a versioned JSON payload sealed with
//! Argon2id + AES-256-GCM under a passphrase the user types. The file starts
//! with `NXVLT001` so a wrong file is rejected before any crypto runs.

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
    title: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportPayload {
    version: u32,
    exported_ms: u64,
    entries: Vec<ExportEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummaryDto {
    pub imported: usize,
    pub skipped: usize,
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

#[tauri::command]
pub async fn credential_reveal(app: AppHandle, id: String) -> AppResult<String> {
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

#[tauri::command]
pub async fn credential_import(
    app: AppHandle,
    passphrase: String,
) -> AppResult<Option<ImportSummaryDto>> {
    blocking(move || {
        use tauri_plugin_dialog::DialogExt;

        validated_passphrase(&passphrase)?;

        let Some(source) = app
            .dialog()
            .file()
            .set_title("Import a vault export")
            .add_filter("Nexus vault", &["nxvault"])
            .blocking_pick_file()
            .and_then(|file| file.into_path().ok())
        else {
            return Ok(None);
        };

        let bytes = std::fs::read(&source)
            .map_err(|e| AppError::Io(format!("cannot read {}: {e}", source.display())))?;
        let mut plain = decrypt(&bytes, &passphrase)?;
        let payload: ExportPayload = serde_json::from_slice(&plain)
            .map_err(|e| AppError::Parse(format!("that file is not a Nexus vault export: {e}")))?;
        plain.zeroize();

        if payload.version != EXPORT_VERSION {
            return Err(AppError::Parse(format!(
                "that export uses format version {}, which this build cannot read",
                payload.version
            )));
        }
        if payload.entries.is_empty() {
            return Err(AppError::Parse("that export holds no entries".into()));
        }

        confirm_action(
            &app,
            "Import this vault?",
            &format!(
                "{} entries from this file will be added to your vault. Entries whose \
                 title and username already exist are skipped, never overwritten.",
                payload.entries.len()
            ),
            "Import",
            false,
        )?;

        let path = store_path(&app)?;
        let mut entries = load(&path)?;
        let mut imported = 0usize;
        let mut skipped = 0usize;
        let stamp = now_ms();

        for item in payload.entries {
            let Ok(title) = validated_title(&item.title) else {
                skipped += 1;
                continue;
            };
            let Ok(username) = validated_username(&item.username) else {
                skipped += 1;
                continue;
            };
            if entries.iter().any(|entry| {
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

            entries.push(StoredCredential {
                id,
                title,
                username,
                url: validated_url(item.url.as_deref()).unwrap_or(None),
                notes: validated_notes(item.notes.as_deref()).unwrap_or(None),
                tags: validated_tags(&item.tags).unwrap_or_default(),
                created_ms: stamp,
                updated_ms: stamp,
            });
            imported += 1;
        }

        save(&path, &entries)?;
        Ok(Some(ImportSummaryDto { imported, skipped }))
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
