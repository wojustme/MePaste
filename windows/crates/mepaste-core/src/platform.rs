use crate::error::CoreResult;
use crate::models::{ClipboardPayload, ClipboardRecord, HotKey};

/// A format marker observed on the system clipboard (used to detect sensitive/transient copies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardFormatMarker {
    pub format_name: String,
    pub data: Option<Vec<u8>>,
}

impl ClipboardFormatMarker {
    pub fn new(format_name: impl Into<String>, data: Option<Vec<u8>>) -> Self {
        Self {
            format_name: format_name.into(),
            data,
        }
    }
}

/// Raw snapshot captured from the OS clipboard by `ClipboardBackend`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawClipboardSnapshot {
    pub sequence_number: u32,
    pub payloads: Vec<ClipboardPayload>,
    pub markers: Vec<ClipboardFormatMarker>,
    pub source_app: Option<ActiveApplicationInfo>,
}

/// Identifies a native OS window and owning process (HWND + PID on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowIdentity {
    pub window_handle: u64,
    pub process_id: u32,
}

impl WindowIdentity {
    pub const fn new(window_handle: u64, process_id: u32) -> Self {
        Self {
            window_handle,
            process_id,
        }
    }

    pub const fn is_valid(self) -> bool {
        self.window_handle != 0
    }
}

/// Information about a foreground or running desktop application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveApplicationInfo {
    /// Executable name or bundle identifier, e.g. `"KeePassXC.exe"`.
    pub identifier: String,
    /// Human-readable display name, e.g. `"KeePassXC"`.
    pub name: String,
    pub process_id: u32,
    pub executable_path: Option<String>,
}

/// Platform clipboard access implemented by `windows/src-tauri` using Win32 APIs.
pub trait ClipboardBackend: Send + Sync {
    fn sequence_number(&self) -> u32;
    fn read_current(&self) -> CoreResult<Option<RawClipboardSnapshot>>;
    fn write_record(&self, record: &ClipboardRecord) -> CoreResult<()>;
    fn write_plain_text(&self, text: &str) -> CoreResult<()>;
}

/// Platform global hotkey registration implemented using Win32 `RegisterHotKey`/`UnregisterHotKey`.
pub trait HotKeyBackend: Send + Sync {
    fn register(&self, hot_key: &HotKey) -> CoreResult<()>;
    fn unregister(&self) -> CoreResult<()>;
}

/// Platform direct-paste automation implemented using Win32 `SetForegroundWindow`/`SendInput`.
pub trait DirectPasteBackend: Send + Sync {
    /// On Windows `SendInput` does not require a separate Accessibility consent prompt,
    /// so this defaults to `true` (overridable in tests or restricted environments).
    fn is_authorized(&self) -> bool {
        true
    }

    fn own_process_id(&self) -> u32;
    fn foreground_window(&self) -> Option<WindowIdentity>;
    fn are_modifiers_released(&self) -> bool;
    fn restore_focus(&self, target: WindowIdentity) -> CoreResult<()>;
    fn send_paste_shortcut(&self, target: WindowIdentity) -> CoreResult<()>;
}

/// Platform Launch-at-Login toggle implemented using `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub trait LaunchAtLoginBackend: Send + Sync {
    fn is_enabled(&self) -> CoreResult<bool>;
    fn set_enabled(&self, enabled: bool) -> CoreResult<()>;
}

/// Platform active/running application lookup implemented using Win32 process/window enumeration.
pub trait ActiveAppBackend: Send + Sync {
    fn frontmost_application(&self) -> Option<ActiveApplicationInfo>;
    fn list_running_applications(&self) -> Vec<ActiveApplicationInfo>;
}
