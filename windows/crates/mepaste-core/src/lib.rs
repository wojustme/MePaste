pub mod app_state;
pub mod direct_paste;
pub mod error;
pub mod image_meta;
pub mod ipc;
pub mod models;
pub mod plain_text;
pub mod platform;
pub mod search;
pub mod store;
pub mod version;

pub use app_state::{AppState, CaptureOutcome, SelectOutcome};
pub use direct_paste::{
    execute_direct_paste_loop, DirectPasteCancelReason, DirectPasteGuard, DirectPasteOutcome,
    DirectPasteSession, DirectPasteSnapshot, DirectPasteStep,
};
pub use error::{CoreError, CoreResult};
pub use image_meta::{inspect_image_dimensions, ImageDimensions};
pub use models::{
    hotkey_modifiers, payload_types, privacy_markers, AppSettings, ClipboardColorValue,
    ClipboardKind, ClipboardPayload, ClipboardRecord, ExcludedApplication, HistoryScope, HotKey,
    RetentionPolicy, SearchQuery,
};
pub use plain_text::{decode_rtf_to_plain_text, PlainTextConverter};
pub use platform::{
    ActiveAppBackend, ActiveApplicationInfo, ClipboardBackend, ClipboardFormatMarker,
    DirectPasteBackend, HotKeyBackend, LaunchAtLoginBackend, RawClipboardSnapshot, WindowIdentity,
};
pub use search::HistorySearch;
pub use store::{default_data_directory, HistoryStore, SettingsStore};
pub use version::AppVersion;
