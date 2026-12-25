//! Cross-platform stub backend (`#[cfg(not(target_os = "windows"))]`) so `cargo check`
//! and `cargo test` run cleanly on macOS and Linux.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use mepaste_core::{
    ActiveAppBackend, ActiveApplicationInfo, ClipboardBackend, ClipboardRecord, CoreResult,
    DirectPasteBackend, HotKey, HotKeyBackend, LaunchAtLoginBackend, RawClipboardSnapshot,
    WindowIdentity,
};

use crate::platform::format_helpers::{compute_bottom_panel_geometry, PanelGeometry};
use crate::platform::{PlatformEventCallback, PlatformServices};

pub struct SingleInstanceGuard;

pub struct PlatformHandle;

pub fn acquire_single_instance() -> Result<Option<SingleInstanceGuard>, String> {
    Ok(Some(SingleInstanceGuard))
}

pub fn cursor_monitor_panel_geometry() -> Option<PanelGeometry> {
    Some(compute_bottom_panel_geometry(0, 0, 1440, 860, 96))
}

pub fn start_platform_services(_callback: PlatformEventCallback) -> Result<PlatformServices, String> {
    Ok(PlatformServices {
        clipboard: Arc::new(StubClipboardBackend::default()),
        hotkey: Arc::new(StubHotKeyBackend::default()),
        direct_paste: Arc::new(StubDirectPasteBackend),
        launch_at_login: Arc::new(StubLaunchAtLoginBackend::default()),
        active_app: Arc::new(StubActiveAppBackend),
        handle: PlatformHandle,
    })
}

#[derive(Default)]
struct StubClipboardBackend {
    seq: AtomicU32,
    last_text: Mutex<Option<String>>,
}

impl ClipboardBackend for StubClipboardBackend {
    fn sequence_number(&self) -> u32 {
        self.seq.load(Ordering::SeqCst)
    }

    fn read_current(&self) -> CoreResult<Option<RawClipboardSnapshot>> {
        Ok(None)
    }

    fn write_record(&self, record: &ClipboardRecord) -> CoreResult<()> {
        if let Ok(mut guard) = self.last_text.lock() {
            *guard = record.plain_text_for_pasting().map(ToString::to_string);
        }
        self.seq.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn write_plain_text(&self, text: &str) -> CoreResult<()> {
        if let Ok(mut guard) = self.last_text.lock() {
            *guard = Some(text.to_string());
        }
        self.seq.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Default)]
struct StubHotKeyBackend {
    registered: Mutex<Option<HotKey>>,
}

impl HotKeyBackend for StubHotKeyBackend {
    fn register(&self, hot_key: &HotKey) -> CoreResult<()> {
        if let Ok(mut guard) = self.registered.lock() {
            *guard = Some(hot_key.clone());
        }
        Ok(())
    }

    fn unregister(&self) -> CoreResult<()> {
        if let Ok(mut guard) = self.registered.lock() {
            *guard = None;
        }
        Ok(())
    }
}

struct StubDirectPasteBackend;

impl DirectPasteBackend for StubDirectPasteBackend {
    fn own_process_id(&self) -> u32 {
        std::process::id()
    }

    fn foreground_window(&self) -> Option<WindowIdentity> {
        None
    }

    fn are_modifiers_released(&self) -> bool {
        true
    }

    fn restore_focus(&self, _target: WindowIdentity) -> CoreResult<()> {
        Ok(())
    }

    fn send_paste_shortcut(&self, _target: WindowIdentity) -> CoreResult<()> {
        Ok(())
    }
}

#[derive(Default)]
struct StubLaunchAtLoginBackend {
    enabled: AtomicBool,
}

impl LaunchAtLoginBackend for StubLaunchAtLoginBackend {
    fn is_enabled(&self) -> CoreResult<bool> {
        Ok(self.enabled.load(Ordering::SeqCst))
    }

    fn set_enabled(&self, enabled: bool) -> CoreResult<()> {
        self.enabled.store(enabled, Ordering::SeqCst);
        Ok(())
    }
}

struct StubActiveAppBackend;

impl ActiveAppBackend for StubActiveAppBackend {
    fn frontmost_application(&self) -> Option<ActiveApplicationInfo> {
        None
    }

    fn list_running_applications(&self) -> Vec<ActiveApplicationInfo> {
        Vec::new()
    }
}
