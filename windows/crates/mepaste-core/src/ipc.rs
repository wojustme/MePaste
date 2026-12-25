use serde::{Deserialize, Serialize};

use crate::models::{
    ClipboardColorValue, ClipboardKind, ClipboardRecord, ExcludedApplication, HistoryScope, HotKey,
};
use crate::platform::ActiveApplicationInfo;

/// Canonical Tauri v2 event names shared across `windows/src-tauri` and `windows/src`.
pub mod events {
    pub const HISTORY_UPDATED: &str = "mepaste://history-updated";
    pub const SETTINGS_UPDATED: &str = "mepaste://settings-updated";
    pub const PANEL_SHOWN: &str = "mepaste://panel-shown";
    pub const PANEL_HIDDEN: &str = "mepaste://panel-hidden";
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardColorDto {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
    pub hex: String,
}

impl From<&ClipboardColorValue> for ClipboardColorDto {
    fn from(value: &ClipboardColorValue) -> Self {
        Self {
            red: value.red,
            green: value.green,
            blue: value.blue,
            alpha: value.alpha,
            hex: value.hex.clone(),
        }
    }
}

/// Lightweight clipboard record DTO sent to the frontend (image bytes are fetched lazily via
/// `get_record_thumbnail(id)` so listing hundreds of records stays fast and memory-light).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardRecordDto {
    pub id: String,
    pub created_at_ms: i64,
    pub kind: ClipboardKind,
    pub title: String,
    pub subtitle: String,
    pub preview_text: Option<String>,
    pub card_preview_text: Option<String>,
    pub is_preview_truncated: bool,
    pub is_favorite: bool,
    pub can_paste_plain_text: bool,
    pub quick_paste_number: Option<u8>,
    pub detected_url: Option<String>,
    pub detected_color: Option<ClipboardColorDto>,
    pub is_code_like: bool,
    pub file_names: Vec<String>,
    pub has_image: bool,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
    pub has_rtf: bool,
    pub has_html: bool,
    pub source_app_name: Option<String>,
    pub total_payload_bytes: usize,
}

impl ClipboardRecordDto {
    pub fn from_record(record: &ClipboardRecord, quick_paste_number: Option<u8>) -> Self {
        let dims = record.image_dimensions();
        Self {
            id: record.id.to_string(),
            created_at_ms: record.created_at.timestamp_millis(),
            kind: record.kind(),
            title: record.title().to_string(),
            subtitle: record.subtitle().to_string(),
            preview_text: record.preview_text().map(ToString::to_string),
            card_preview_text: record.card_preview_text().map(ToString::to_string),
            is_preview_truncated: record.is_preview_truncated(),
            is_favorite: record.is_favorite,
            can_paste_plain_text: record.plain_text_for_pasting().is_some(),
            quick_paste_number,
            detected_url: record.detected_url().map(ToString::to_string),
            detected_color: record.detected_color().map(ClipboardColorDto::from),
            is_code_like: record.is_code_like(),
            file_names: record.file_names().to_vec(),
            has_image: dims.is_some(),
            image_width: dims.map(|d| d.width),
            image_height: dims.map(|d| d.height),
            has_rtf: record.has_rtf(),
            has_html: record.has_html(),
            source_app_name: record.source_app_name.clone(),
            total_payload_bytes: record.total_payload_bytes(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStateDto {
    pub records: Vec<ClipboardRecordDto>,
    pub total_count: usize,
    pub favorite_count: usize,
    pub ordinary_count: usize,
    pub selected_record_id: Option<String>,
    pub history_scope: HistoryScope,
    pub kind_filter: Option<ClipboardKind>,
    pub search_text: String,
    pub is_capture_paused: bool,
    pub paste_to_active_application: bool,
    pub action_error_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotKeyDto {
    pub key: String,
    pub key_code: u32,
    pub modifiers: u32,
    pub display_name: String,
    pub is_default: bool,
}

impl From<&HotKey> for HotKeyDto {
    fn from(hk: &HotKey) -> Self {
        Self {
            key: hk.key.clone(),
            key_code: hk.key_code,
            modifiers: hk.modifiers,
            display_name: hk.display_name(),
            is_default: hk.is_default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedApplicationDto {
    pub identifier: String,
    pub name: String,
}

impl From<&ExcludedApplication> for ExcludedApplicationDto {
    fn from(app: &ExcludedApplication) -> Self {
        Self {
            identifier: app.identifier.clone(),
            name: app.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub launch_at_login: bool,
    pub paste_to_active_application: bool,
    pub hot_key: HotKeyDto,
    pub hot_key_error_message: Option<String>,
    pub maximum_record_count: usize,
    pub maximum_age_days: u32,
    pub is_capture_paused: bool,
    pub excluded_applications: Vec<ExcludedApplicationDto>,
    pub total_count: usize,
    pub favorite_count: usize,
    pub ordinary_count: usize,
    pub app_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningApplicationDto {
    pub identifier: String,
    pub name: String,
    pub executable_path: Option<String>,
}

impl From<ActiveApplicationInfo> for RunningApplicationDto {
    fn from(info: ActiveApplicationInfo) -> Self {
        Self {
            identifier: info.identifier,
            name: info.name,
            executable_path: info.executable_path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectRecordResultDto {
    pub success: bool,
    pub pasted_directly: bool,
    pub error_message: Option<String>,
}
