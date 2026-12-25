use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::models::{
    deserialize_apple_or_iso_date, serialize_apple_date, AppSettings, ClipboardPayload,
    ClipboardRecord,
};

/// Returns the default MePaste data directory:
/// - Windows: `%APPDATA%\MePaste`
/// - macOS: `~/Library/Application Support/MePaste`
/// - Linux/other: `$XDG_DATA_HOME/MePaste` or `~/.local/share/MePaste`
pub fn default_data_directory() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("MePaste");
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
                .join("MePaste");
        }
        PathBuf::from("MePaste")
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("MePaste");
        }
        PathBuf::from("MePaste")
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("MePaste");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("MePaste");
        }
        PathBuf::from("MePaste")
    }
}

/// Atomic JSON + content-addressed blob persistence with exact parity to macOS `HistoryStore.swift`.
#[derive(Debug, Clone)]
pub struct HistoryStore {
    directory: PathBuf,
    index_path: PathBuf,
    blobs_directory: PathBuf,
}

impl HistoryStore {
    /// Payloads at or above 64 KiB are offloaded to `<dir>/blobs/<sha256>.bin`.
    pub const EXTERNAL_BLOB_THRESHOLD_BYTES: usize = 64 * 1024;

    pub fn new(directory: PathBuf) -> Self {
        let index_path = directory.join("history.json");
        let blobs_directory = directory.join("blobs");
        Self {
            directory,
            index_path,
            blobs_directory,
        }
    }

    pub fn with_default_directory() -> Self {
        Self::new(default_data_directory())
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn index_path(&self) -> &Path {
        &self.index_path
    }

    pub fn blobs_directory(&self) -> &Path {
        &self.blobs_directory
    }

    /// Loads `history.json`, transparently resolving both legacy inline base64 payloads
    /// and content-addressed external blob files.
    pub fn load(&self) -> CoreResult<Vec<ClipboardRecord>> {
        if !self.index_path.exists() {
            return Ok(Vec::new());
        }
        let raw_bytes = fs::read(&self.index_path)?;
        let stored_records: Vec<StoredRecord> = serde_json::from_slice(&raw_bytes)?;

        let mut records = Vec::with_capacity(stored_records.len());
        for stored in stored_records {
            let mut payloads = Vec::with_capacity(stored.payloads.len());
            for entry in stored.payloads {
                if let Some(inline_b64) = entry.data {
                    if let Ok(bytes) = BASE64_STANDARD.decode(inline_b64.as_bytes()) {
                        payloads.push(ClipboardPayload::new(
                            entry.item_index,
                            entry.payload_type,
                            bytes,
                        ));
                    }
                } else if let Some(blob_key) = entry.blob {
                    // Prevent path traversal from malformed JSON.
                    if is_safe_blob_key(&blob_key) {
                        let blob_path = self.blobs_directory.join(&blob_key);
                        if let Ok(bytes) = fs::read(&blob_path) {
                            payloads.push(ClipboardPayload::new(
                                entry.item_index,
                                entry.payload_type,
                                bytes,
                            ));
                        }
                    }
                }
            }
            if payloads.is_empty() {
                continue;
            }
            records.push(ClipboardRecord::with_metadata(
                stored.id,
                stored.created_at,
                payloads,
                stored.is_favorite.unwrap_or(false),
                stored.source_app_name,
            ));
        }

        Ok(records)
    }

    /// Saves `history.json` atomically, offloading large payloads (>= 64 KiB) to content-addressed
    /// blobs and pruning unreferenced orphan blobs.
    pub fn save(&self, records: &[ClipboardRecord]) -> CoreResult<()> {
        self.save_cancellable(records, None)
    }

    /// Same as [`Self::save`], checking `cancelled` before writing so a cancelled save never
    /// overwrites an existing `history.json`.
    pub fn save_cancellable(
        &self,
        records: &[ClipboardRecord],
        cancelled: Option<&AtomicBool>,
    ) -> CoreResult<()> {
        check_cancelled(cancelled)?;
        fs::create_dir_all(&self.directory)?;

        let mut referenced_blobs: HashSet<String> = HashSet::new();
        let mut created_blobs_dir = false;
        let mut stored_records: Vec<StoredRecord> = Vec::with_capacity(records.len());

        for record in records {
            check_cancelled(cancelled)?;
            let mut stored_payloads = Vec::with_capacity(record.payloads.len());

            for payload in &record.payloads {
                if payload.data.len() >= Self::EXTERNAL_BLOB_THRESHOLD_BYTES {
                    if !created_blobs_dir {
                        fs::create_dir_all(&self.blobs_directory)?;
                        created_blobs_dir = true;
                    }
                    let blob_key = blob_key_for(&payload.data);
                    referenced_blobs.insert(blob_key.clone());
                    let blob_path = self.blobs_directory.join(&blob_key);
                    if !blob_path.exists() {
                        atomic_write(&blob_path, &payload.data)?;
                    }
                    stored_payloads.push(StoredPayload {
                        item_index: payload.item_index,
                        payload_type: payload.payload_type.clone(),
                        data: None,
                        blob: Some(blob_key),
                    });
                } else {
                    stored_payloads.push(StoredPayload {
                        item_index: payload.item_index,
                        payload_type: payload.payload_type.clone(),
                        data: Some(BASE64_STANDARD.encode(&payload.data)),
                        blob: None,
                    });
                }
            }

            stored_records.push(StoredRecord {
                id: record.id,
                created_at: record.created_at,
                payloads: stored_payloads,
                is_favorite: if record.is_favorite { Some(true) } else { None },
                source_app_name: record.source_app_name.clone(),
            });
        }

        let encoded = serde_json::to_vec(&stored_records)?;
        check_cancelled(cancelled)?;
        atomic_write(&self.index_path, &encoded)?;

        self.prune_unused_blobs(&referenced_blobs);
        Ok(())
    }

    fn prune_unused_blobs(&self, referenced_blobs: &HashSet<String>) {
        let Ok(entries) = fs::read_dir(&self.blobs_directory) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(name_str) = name.to_str() {
                if !referenced_blobs.contains(name_str) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// Atomic JSON persistence for `settings.json` alongside `history.json`.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    directory: PathBuf,
    settings_path: PathBuf,
}

impl SettingsStore {
    pub fn new(directory: PathBuf) -> Self {
        let settings_path = directory.join("settings.json");
        Self {
            directory,
            settings_path,
        }
    }

    pub fn with_default_directory() -> Self {
        Self::new(default_data_directory())
    }

    pub fn settings_path(&self) -> &Path {
        &self.settings_path
    }

    pub fn load(&self) -> CoreResult<AppSettings> {
        if !self.settings_path.exists() {
            return Ok(AppSettings::default());
        }
        let bytes = fs::read(&self.settings_path)?;
        let settings: AppSettings = serde_json::from_slice(&bytes)?;
        Ok(settings)
    }

    pub fn save(&self, settings: &AppSettings) -> CoreResult<()> {
        fs::create_dir_all(&self.directory)?;
        let bytes = serde_json::to_vec_pretty(settings)?;
        atomic_write(&self.settings_path, &bytes)
    }
}

fn check_cancelled(cancelled: Option<&AtomicBool>) -> CoreResult<()> {
    if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(CoreError::Cancelled);
    }
    Ok(())
}

fn atomic_write(target: &Path, bytes: &[u8]) -> CoreResult<()> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("mepaste");
    let temp_path = parent.join(format!(".{file_name}.{}.tmp", Uuid::new_v4()));

    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(CoreError::Io(err));
    }

    if let Err(err) = fs::rename(&temp_path, target) {
        let _ = fs::remove_file(&temp_path);
        return Err(CoreError::Io(err));
    }

    Ok(())
}

fn blob_key_for(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut hex = String::with_capacity(68);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex.push_str(".bin");
    hex
}

fn is_safe_blob_key(key: &str) -> bool {
    !key.is_empty() && !key.contains('/') && !key.contains('\\') && !key.contains("..")
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredRecord {
    id: Uuid,
    #[serde(
        serialize_with = "serialize_apple_date",
        deserialize_with = "deserialize_apple_or_iso_date"
    )]
    created_at: DateTime<Utc>,
    payloads: Vec<StoredPayload>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    is_favorite: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_app_name: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredPayload {
    item_index: i32,
    #[serde(rename = "type")]
    payload_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blob: Option<String>,
}
