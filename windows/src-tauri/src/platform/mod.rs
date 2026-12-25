pub mod format_helpers;

#[cfg(not(target_os = "windows"))]
pub mod stub_impl;
#[cfg(target_os = "windows")]
pub mod windows_impl;

use std::sync::Arc;

use mepaste_core::{
    ActiveAppBackend, ClipboardBackend, DirectPasteBackend, HotKeyBackend, LaunchAtLoginBackend,
};

use crate::platform::format_helpers::PanelGeometry;

/// Asynchronous OS events delivered from the platform message loop to the Tauri controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    ClipboardUpdated,
    HotKeyPressed,
    SingleInstanceActivated,
}

pub type PlatformEventCallback = Arc<dyn Fn(PlatformEvent) + Send + Sync>;

#[cfg(target_os = "windows")]
pub use windows_impl::{
    acquire_single_instance, cursor_monitor_panel_geometry, PlatformHandle, SingleInstanceGuard,
};

#[cfg(not(target_os = "windows"))]
pub use stub_impl::{
    acquire_single_instance, cursor_monitor_panel_geometry, PlatformHandle, SingleInstanceGuard,
};

/// Platform service bundle wiring Win32 backends (or cross-platform stubs on macOS/Linux)
/// to `mepaste-core` traits.
pub struct PlatformServices {
    pub clipboard: Arc<dyn ClipboardBackend>,
    pub hotkey: Arc<dyn HotKeyBackend>,
    pub direct_paste: Arc<dyn DirectPasteBackend>,
    pub launch_at_login: Arc<dyn LaunchAtLoginBackend>,
    pub active_app: Arc<dyn ActiveAppBackend>,
    pub handle: PlatformHandle,
}

impl PlatformServices {
    pub fn start(callback: PlatformEventCallback) -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        {
            windows_impl::start_platform_services(callback)
        }
        #[cfg(not(target_os = "windows"))]
        {
            stub_impl::start_platform_services(callback)
        }
    }

    pub fn cursor_panel_geometry(&self) -> Option<PanelGeometry> {
        cursor_monitor_panel_geometry()
    }
}
