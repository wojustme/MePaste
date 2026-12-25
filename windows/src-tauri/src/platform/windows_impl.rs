//! Native Windows (Win32) platform integration for MePaste.
//!
//! Implements:
//! - Single-instance named mutex + activation message forwarding to existing `HWND_MESSAGE` window.
//! - Dedicated message-only window (`HWND_MESSAGE`) loop hosting `AddClipboardFormatListener`
//!   (`WM_CLIPBOARDUPDATE`) and `RegisterHotKey` (`WM_HOTKEY`).
//! - Clipboard reading & writing (`CF_UNICODETEXT`, `PNG`, `CF_DIBV5`, `CF_DIB`, `Rich Text Format`,
//!   `HTML Format`, `CF_HDROP`) with privacy/transient format filtering.
//! - Active & running application lookup (`GetForegroundWindow`, `EnumWindows`, `OpenProcess`,
//!   `QueryFullProcessImageNameW`).
//! - Direct paste (`SetForegroundWindow`, `GetAsyncKeyState`, `SendInput` Ctrl+V).
//! - Launch at Login (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
//! - Bottom-anchored multi-monitor DPI-aware History Panel positioning (`MonitorFromPoint`,
//!   `GetMonitorInfoW`, `GetDpiForMonitor`).

use std::collections::{BTreeMap, HashSet};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr;
use std::slice;
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mepaste_core::{
    payload_types, privacy_markers, ActiveAppBackend, ActiveApplicationInfo, ClipboardBackend,
    ClipboardFormatMarker, ClipboardPayload, ClipboardRecord, CoreError, CoreResult,
    DirectPasteBackend, HotKey, HotKeyBackend, LaunchAtLoginBackend, RawClipboardSnapshot,
    WindowIdentity,
};
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, GlobalFree, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND,
    ERROR_SUCCESS, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, TRUE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, EnumClipboardFormats,
    GetClipboardData, GetClipboardFormatNameW, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
    REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, ReleaseMutex,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, HOT_KEY_MODIFIERS, INPUT,
    INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOD_NOREPEAT,
    VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EnumWindows, FindWindowExW, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongW,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, ShowWindow,
    TranslateMessage, GWL_EXSTYLE, GWLP_USERDATA, HWND_MESSAGE, MSG, SW_RESTORE, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE, WM_DESTROY, WM_HOTKEY, WNDCLASSEXW,
    WS_EX_TOOLWINDOW,
};

use crate::platform::format_helpers::{
    build_dropfiles_buffer, compute_bottom_panel_geometry, dib_to_png, ensure_png, extract_cf_html,
    file_url_to_windows_path, image_to_dib, windows_path_to_file_url, wrap_cf_html, PanelGeometry,
};
use crate::platform::{PlatformEvent, PlatformEventCallback, PlatformServices};

const MESSAGE_WINDOW_CLASS: PCWSTR = w!("MePasteMessageWindow");
const SINGLE_INSTANCE_MUTEX: PCWSTR = w!("Local\\com.xurenhe.MePaste.SingleInstance");
const RUN_REG_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_REG_VALUE_NAME: PCWSTR = w!("MePaste");

const HOTKEY_ID: i32 = 1;
const WM_MEPASTE_ACTIVATE: u32 = WM_APP + 1;
const WM_MEPASTE_SET_HOTKEY: u32 = WM_APP + 2;
const WM_MEPASTE_UNREGISTER_HOTKEY: u32 = WM_APP + 3;
const WM_MEPASTE_SHUTDOWN: u32 = WM_APP + 4;

// ============================================================================
// Single-instance protection
// ============================================================================

pub struct SingleInstanceGuard {
    handle: usize,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            let h = HANDLE(self.handle as *mut c_void);
            unsafe {
                let _ = ReleaseMutex(h);
                let _ = CloseHandle(h);
            }
        }
    }
}

/// Acquires the per-session Windows mutex for MePaste.
/// If another instance is already running, notifies its hidden message-only window to
/// show/focus the History Panel and returns `Ok(None)` so this process can exit cleanly.
pub fn acquire_single_instance() -> Result<Option<SingleInstanceGuard>, String> {
    unsafe {
        let handle = CreateMutexW(None, false, SINGLE_INSTANCE_MUTEX)
            .map_err(|e| format!("CreateMutexW failed: {e}"))?;

        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            if let Ok(existing_hwnd) =
                FindWindowExW(Some(HWND_MESSAGE), None, MESSAGE_WINDOW_CLASS, PCWSTR::null())
            {
                if !existing_hwnd.0.is_null() {
                    let mut existing_pid = 0u32;
                    GetWindowThreadProcessId(existing_hwnd, Some(&mut existing_pid));
                    if existing_pid != 0 {
                        let _ = AllowSetForegroundWindow(existing_pid);
                    }
                    let _ = PostMessageW(
                        Some(existing_hwnd),
                        WM_MEPASTE_ACTIVATE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            return Ok(None);
        }

        Ok(Some(SingleInstanceGuard {
            handle: handle.0 as usize,
        }))
    }
}

// ============================================================================
// Hidden HWND_MESSAGE event loop (Clipboard listener + Global HotKey + Activate)
// ============================================================================

struct HotKeyRequest {
    hot_key: Option<HotKey>,
    reply: SyncSender<CoreResult<()>>,
}

struct MessageWindowState {
    callback: PlatformEventCallback,
    pending_hotkey: Mutex<Option<HotKeyRequest>>,
}

pub struct PlatformHandle {
    hwnd_raw: usize,
    thread: Option<JoinHandle<()>>,
}

impl Drop for PlatformHandle {
    fn drop(&mut self) {
        if self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_MEPASTE_SHUTDOWN, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub fn start_platform_services(callback: PlatformEventCallback) -> Result<PlatformServices, String> {
    let state = Arc::new(MessageWindowState {
        callback,
        pending_hotkey: Mutex::new(None),
    });
    let state_for_thread = Arc::clone(&state);
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<usize, String>>(1);

    let thread = thread::Builder::new()
        .name("mepaste-win32-loop".to_string())
        .spawn(move || {
            run_message_loop(state_for_thread, ready_tx);
        })
        .map_err(|e| format!("failed to spawn win32 message thread: {e}"))?;

    let hwnd_raw = ready_rx
        .recv()
        .map_err(|e| format!("win32 message thread failed before init: {e}"))??;

    Ok(PlatformServices {
        clipboard: Arc::new(WindowsClipboardBackend),
        hotkey: Arc::new(WindowsHotKeyBackend {
            hwnd_raw,
            state,
            op_lock: Mutex::new(()),
        }),
        direct_paste: Arc::new(WindowsDirectPasteBackend),
        launch_at_login: Arc::new(WindowsLaunchAtLoginBackend),
        active_app: Arc::new(WindowsActiveAppBackend),
        handle: PlatformHandle {
            hwnd_raw,
            thread: Some(thread),
        },
    })
}

fn run_message_loop(state: Arc<MessageWindowState>, ready_tx: SyncSender<Result<usize, String>>) {
    unsafe {
        let hmodule = match GetModuleHandleW(PCWSTR::null()) {
            Ok(m) => m,
            Err(e) => {
                let _ = ready_tx.send(Err(format!("GetModuleHandleW failed: {e}")));
                return;
            }
        };
        let hinstance = HINSTANCE(hmodule.0);

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(message_wnd_proc),
            hInstance: hinstance,
            lpszClassName: MESSAGE_WINDOW_CLASS,
            ..zeroed()
        };

        // RegisterClassExW returns 0 if already registered in this process (e.g. during tests).
        let _ = RegisterClassExW(&wc);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            MESSAGE_WINDOW_CLASS,
            w!("MePaste Message Window"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready_tx.send(Err(format!("CreateWindowExW failed: {e}")));
                return;
            }
        };

        let state_ptr = Arc::into_raw(state);
        set_window_userdata(hwnd, state_ptr as isize);

        if let Err(e) = AddClipboardFormatListener(hwnd) {
            set_window_userdata(hwnd, 0);
            let _ = Arc::from_raw(state_ptr);
            let _ = DestroyWindow(hwnd);
            let _ = ready_tx.send(Err(format!("AddClipboardFormatListener failed: {e}")));
            return;
        }

        let _ = ready_tx.send(Ok(hwnd.0 as usize));

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Cleanup after loop exits
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
        let _ = RemoveClipboardFormatListener(hwnd);
        set_window_userdata(hwnd, 0);
        let _ = Arc::from_raw(state_ptr);
    }
}

unsafe extern "system" fn message_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = get_window_userdata(hwnd) as *const MessageWindowState;
    if !ptr.is_null() {
        let state = &*ptr;
        match msg {
            WM_CLIPBOARDUPDATE => {
                (state.callback)(PlatformEvent::ClipboardUpdated);
                return LRESULT(0);
            }
            WM_HOTKEY => {
                if wparam.0 == HOTKEY_ID as usize {
                    (state.callback)(PlatformEvent::HotKeyPressed);
                }
                return LRESULT(0);
            }
            WM_MEPASTE_ACTIVATE => {
                (state.callback)(PlatformEvent::SingleInstanceActivated);
                return LRESULT(0);
            }
            WM_MEPASTE_SET_HOTKEY => {
                if let Ok(mut guard) = state.pending_hotkey.lock() {
                    if let Some(req) = guard.take() {
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                        let res = if let Some(hk) = req.hot_key {
                            let mods = HOT_KEY_MODIFIERS(hk.modifiers) | MOD_NOREPEAT;
                            RegisterHotKey(Some(hwnd), HOTKEY_ID, mods, hk.key_code).map_err(|e| {
                                CoreError::HotKeyRegistrationFailed(format!(
                                    "RegisterHotKey failed: {e}"
                                ))
                            })
                        } else {
                            Ok(())
                        };
                        let _ = req.reply.send(res);
                    }
                }
                return LRESULT(0);
            }
            WM_MEPASTE_UNREGISTER_HOTKEY => {
                if let Ok(mut guard) = state.pending_hotkey.lock() {
                    if let Some(req) = guard.take() {
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                        let _ = req.reply.send(Ok(()));
                    }
                }
                return LRESULT(0);
            }
            WM_MEPASTE_SHUTDOWN => {
                let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                let _ = RemoveClipboardFormatListener(hwnd);
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[inline]
#[cfg(target_pointer_width = "64")]
unsafe fn get_window_userdata(hwnd: HWND) -> isize {
    windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
}

#[inline]
#[cfg(target_pointer_width = "32")]
unsafe fn get_window_userdata(hwnd: HWND) -> isize {
    GetWindowLongW(hwnd, GWLP_USERDATA) as isize
}

#[inline]
#[cfg(target_pointer_width = "64")]
unsafe fn set_window_userdata(hwnd: HWND, value: isize) {
    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(hwnd, GWLP_USERDATA, value);
}

#[inline]
#[cfg(target_pointer_width = "32")]
unsafe fn set_window_userdata(hwnd: HWND, value: isize) {
    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowLongW(
        hwnd,
        GWLP_USERDATA,
        value as i32,
    );
}

// ============================================================================
// Global HotKey backend
// ============================================================================

struct WindowsHotKeyBackend {
    hwnd_raw: usize,
    state: Arc<MessageWindowState>,
    op_lock: Mutex<()>,
}

impl HotKeyBackend for WindowsHotKeyBackend {
    fn register(&self, hot_key: &HotKey) -> CoreResult<()> {
        let _op_guard = self
            .op_lock
            .lock()
            .map_err(|_| CoreError::Platform("hotkey op mutex poisoned".to_string()))?;
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut guard = self
                .state
                .pending_hotkey
                .lock()
                .map_err(|_| CoreError::Platform("hotkey mutex poisoned".to_string()))?;
            *guard = Some(HotKeyRequest {
                hot_key: Some(hot_key.clone()),
                reply: tx,
            });
        }
        let hwnd = HWND(self.hwnd_raw as *mut c_void);
        unsafe {
            PostMessageW(Some(hwnd), WM_MEPASTE_SET_HOTKEY, WPARAM(0), LPARAM(0)).map_err(
                |e| CoreError::HotKeyRegistrationFailed(format!("PostMessageW failed: {e}")),
            )?;
        }
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| CoreError::HotKeyRegistrationFailed("hotkey registration timed out".into()))?
    }

    fn unregister(&self) -> CoreResult<()> {
        let _op_guard = self
            .op_lock
            .lock()
            .map_err(|_| CoreError::Platform("hotkey op mutex poisoned".to_string()))?;
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut guard = self
                .state
                .pending_hotkey
                .lock()
                .map_err(|_| CoreError::Platform("hotkey mutex poisoned".to_string()))?;
            *guard = Some(HotKeyRequest {
                hot_key: None,
                reply: tx,
            });
        }
        let hwnd = HWND(self.hwnd_raw as *mut c_void);
        unsafe {
            PostMessageW(
                Some(hwnd),
                WM_MEPASTE_UNREGISTER_HOTKEY,
                WPARAM(0),
                LPARAM(0),
            )
            .map_err(|e| CoreError::Platform(format!("PostMessageW failed: {e}")))?;
        }
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| CoreError::Platform("hotkey unregister timed out".into()))?
    }
}

// ============================================================================
// Clipboard backend
// ============================================================================

struct ClipboardGuard;

impl ClipboardGuard {
    fn open() -> CoreResult<Self> {
        for attempt in 0..10 {
            let res = unsafe { OpenClipboard(None) };
            if res.is_ok() {
                return Ok(Self);
            }
            if attempt < 9 {
                thread::sleep(Duration::from_millis(15));
            }
        }
        Err(CoreError::Clipboard(
            "failed to open Windows clipboard after retries".to_string(),
        ))
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct WindowsClipboardBackend;

impl ClipboardBackend for WindowsClipboardBackend {
    fn sequence_number(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn read_current(&self) -> CoreResult<Option<RawClipboardSnapshot>> {
        let source_app = WindowsActiveAppBackend.frontmost_application();
        let _guard = ClipboardGuard::open()?;
        let sequence_number = unsafe { GetClipboardSequenceNumber() };

        // 1. Enumerate all clipboard formats and immediately reject privacy/transient copies
        //    before touching text/image payload memory.
        let mut markers = Vec::new();
        let mut fmt = 0u32;
        loop {
            fmt = unsafe { EnumClipboardFormats(fmt) };
            if fmt == 0 {
                break;
            }
            if fmt >= 0xC000 {
                if let Some(name) = get_registered_format_name(fmt) {
                    if privacy_markers::is_unconditional_private_marker(&name) {
                        return Ok(None);
                    }
                    if name
                        .trim()
                        .eq_ignore_ascii_case(privacy_markers::CAN_INCLUDE_IN_CLIPBOARD_HISTORY)
                    {
                        let data = read_clipboard_raw_bytes(fmt);
                        if privacy_markers::is_private_marker(&name, data.as_deref()) {
                            return Ok(None);
                        }
                        markers.push(ClipboardFormatMarker::new(name, data));
                    }
                }
            }
        }

        let mut payloads: Vec<ClipboardPayload> = Vec::new();

        // 2. File drops (CF_HDROP)
        if is_format_available(CF_HDROP.0 as u32) {
            if let Some(paths) = read_clipboard_hdrop() {
                for (idx, path) in paths.into_iter().enumerate() {
                    let file_url = windows_path_to_file_url(&path);
                    payloads.push(ClipboardPayload::new(
                        idx as i32,
                        payload_types::FILE_URL,
                        file_url.into_bytes(),
                    ));
                }
            }
        }

        // 3. Unicode text (CF_UNICODETEXT)
        if is_format_available(CF_UNICODETEXT.0 as u32) {
            if let Some(text) = read_clipboard_unicode_text() {
                if !text.is_empty() {
                    payloads.push(ClipboardPayload::utf8_text(0, &text));
                }
            }
        }

        // 4. Rich Text Format ("Rich Text Format")
        let rtf_fmt = unsafe { RegisterClipboardFormatW(w!("Rich Text Format")) };
        if rtf_fmt != 0 && is_format_available(rtf_fmt) {
            if let Some(mut bytes) = read_clipboard_raw_bytes(rtf_fmt) {
                trim_trailing_nuls(&mut bytes);
                if !bytes.is_empty() {
                    payloads.push(ClipboardPayload::new(0, payload_types::RTF, bytes));
                }
            }
        }

        // 5. HTML Format ("HTML Format")
        let html_fmt = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
        if html_fmt != 0 && is_format_available(html_fmt) {
            if let Some(mut bytes) = read_clipboard_raw_bytes(html_fmt) {
                trim_trailing_nuls(&mut bytes);
                let extracted = extract_cf_html(&bytes);
                if !extracted.is_empty() {
                    payloads.push(ClipboardPayload::new(0, payload_types::HTML, extracted));
                }
            }
        }

        // 6. Images: prefer registered "PNG", else CF_DIBV5, else CF_DIB -> PNG bytes
        let png_fmt = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        let image_png = if png_fmt != 0 && is_format_available(png_fmt) {
            read_clipboard_raw_bytes(png_fmt).and_then(|b| ensure_png(&b))
        } else if is_format_available(CF_DIBV5.0 as u32) {
            read_clipboard_raw_bytes(CF_DIBV5.0 as u32).and_then(|b| dib_to_png(&b))
        } else if is_format_available(CF_DIB.0 as u32) {
            read_clipboard_raw_bytes(CF_DIB.0 as u32).and_then(|b| dib_to_png(&b))
        } else {
            None
        };

        if let Some(png_bytes) = image_png {
            payloads.push(ClipboardPayload::new(0, payload_types::PNG, png_bytes));
        }

        if payloads.is_empty() {
            return Ok(None);
        }

        Ok(Some(RawClipboardSnapshot {
            sequence_number,
            payloads,
            markers,
            source_app,
        }))
    }

    fn write_record(&self, record: &ClipboardRecord) -> CoreResult<()> {
        let _guard = ClipboardGuard::open()?;
        unsafe {
            EmptyClipboard().map_err(|e| CoreError::Clipboard(format!("EmptyClipboard: {e}")))?;
        }

        let mut wrote_any = false;

        // 1. File URLs -> CF_HDROP
        let mut file_paths = Vec::new();
        for payload in &record.payloads {
            if payload.payload_type == payload_types::FILE_URL {
                if let Ok(url_str) = std::str::from_utf8(&payload.data) {
                    if let Some(path) = file_url_to_windows_path(url_str) {
                        file_paths.push(path);
                    }
                }
            }
        }
        if let Some(drop_buf) = build_dropfiles_buffer(&file_paths) {
            if set_clipboard_bytes(CF_HDROP.0 as u32, &drop_buf).is_ok() {
                wrote_any = true;
            }
        }

        // 2. Plain text -> CF_UNICODETEXT (preserve item ordering if multi-item text)
        let mut text_by_item: BTreeMap<i32, String> = BTreeMap::new();
        for payload in &record.payloads {
            if payload.payload_type == payload_types::UTF8_TEXT {
                if let Ok(s) = std::str::from_utf8(&payload.data) {
                    text_by_item
                        .entry(payload.item_index)
                        .or_insert_with(|| s.to_string());
                }
            } else if payload.payload_type == payload_types::UTF16_TEXT {
                if let Some(s) = decode_utf16_bytes(&payload.data) {
                    text_by_item.entry(payload.item_index).or_insert(s);
                }
            } else if payload.payload_type == payload_types::URL {
                if let Ok(s) = std::str::from_utf8(&payload.data) {
                    text_by_item
                        .entry(payload.item_index)
                        .or_insert_with(|| s.to_string());
                }
            }
        }
        if !text_by_item.is_empty() {
            let joined = text_by_item.into_values().collect::<Vec<_>>().join("\n");
            set_clipboard_unicode_text(&joined)?;
            wrote_any = true;
        }

        // 3. RTF -> "Rich Text Format"
        if let Some(rtf) = record
            .payloads
            .iter()
            .find(|p| p.payload_type == payload_types::RTF)
        {
            let rtf_fmt = unsafe { RegisterClipboardFormatW(w!("Rich Text Format")) };
            if rtf_fmt != 0 {
                let mut bytes = rtf.data.clone();
                if !bytes.ends_with(&[0]) {
                    bytes.push(0);
                }
                if set_clipboard_bytes(rtf_fmt, &bytes).is_ok() {
                    wrote_any = true;
                }
            }
        }

        // 4. HTML -> "HTML Format"
        if let Some(html) = record
            .payloads
            .iter()
            .find(|p| p.payload_type == payload_types::HTML)
        {
            let html_fmt = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
            if html_fmt != 0 {
                let mut wrapped = wrap_cf_html(&html.data);
                if !wrapped.ends_with(&[0]) {
                    wrapped.push(0);
                }
                if set_clipboard_bytes(html_fmt, &wrapped).is_ok() {
                    wrote_any = true;
                }
            }
        }

        // 5. Image -> registered "PNG" + CF_DIB (modern + legacy app compatibility)
        if let Some(img_payload) = record.payloads.iter().find(|p| {
            matches!(
                p.payload_type.as_str(),
                payload_types::PNG
                    | payload_types::TIFF
                    | payload_types::JPEG
                    | payload_types::BMP
            )
        }) {
            if let Some(png_bytes) = ensure_png(&img_payload.data) {
                let png_fmt = unsafe { RegisterClipboardFormatW(w!("PNG")) };
                if png_fmt != 0 && set_clipboard_bytes(png_fmt, &png_bytes).is_ok() {
                    wrote_any = true;
                }
            }
            if let Some(dib_bytes) = image_to_dib(&img_payload.data) {
                if set_clipboard_bytes(CF_DIB.0 as u32, &dib_bytes).is_ok() {
                    wrote_any = true;
                }
            }
        }

        if !wrote_any {
            return Err(CoreError::Clipboard(
                "no supported Windows clipboard payload found in record".to_string(),
            ));
        }

        Ok(())
    }

    fn write_plain_text(&self, text: &str) -> CoreResult<()> {
        let _guard = ClipboardGuard::open()?;
        unsafe {
            EmptyClipboard().map_err(|e| CoreError::Clipboard(format!("EmptyClipboard: {e}")))?;
        }
        set_clipboard_unicode_text(text)
    }
}

fn is_format_available(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format).is_ok() }
}

fn get_registered_format_name(format: u32) -> Option<String> {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClipboardFormatNameW(format, &mut buf) };
    if len <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn read_clipboard_raw_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format).ok()?;
        let hmem = HGLOBAL(handle.0);
        let size = GlobalSize(hmem);
        if size == 0 {
            return None;
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            return None;
        }
        let bytes = slice::from_raw_parts(ptr as *const u8, size).to_vec();
        let _ = GlobalUnlock(hmem);
        Some(bytes)
    }
}

fn read_clipboard_unicode_text() -> Option<String> {
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let hmem = HGLOBAL(handle.0);
        let size_bytes = GlobalSize(hmem);
        if size_bytes < 2 {
            return None;
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            return None;
        }
        let units = slice::from_raw_parts(ptr as *const u16, size_bytes / 2);
        let nul_pos = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..nul_pos]);
        let _ = GlobalUnlock(hmem);
        Some(text)
    }
}

fn read_clipboard_hdrop() -> Option<Vec<String>> {
    unsafe {
        let handle = GetClipboardData(CF_HDROP.0 as u32).ok()?;
        let hdrop = HDROP(handle.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        if count == 0 {
            return None;
        }
        let mut paths = Vec::with_capacity(count as usize);
        for idx in 0..count {
            let char_len = DragQueryFileW(hdrop, idx, None);
            if char_len == 0 {
                continue;
            }
            let mut buf = vec![0u16; char_len as usize + 1];
            let copied = DragQueryFileW(hdrop, idx, Some(&mut buf));
            if copied > 0 {
                paths.push(String::from_utf16_lossy(&buf[..copied as usize]));
            }
        }
        if paths.is_empty() {
            None
        } else {
            Some(paths)
        }
    }
}

fn set_clipboard_unicode_text(text: &str) -> CoreResult<()> {
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    utf16.push(0);
    let bytes = unsafe { slice::from_raw_parts(utf16.as_ptr() as *const u8, utf16.len() * 2) };
    set_clipboard_bytes(CF_UNICODETEXT.0 as u32, bytes)
}

fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> CoreResult<()> {
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())
            .map_err(|e| CoreError::Clipboard(format!("GlobalAlloc failed: {e}")))?;
        let dst = GlobalLock(hmem);
        if dst.is_null() {
            let _ = GlobalFree(Some(hmem));
            return Err(CoreError::Clipboard("GlobalLock returned null".to_string()));
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), dst as *mut u8, bytes.len());
        let _ = GlobalUnlock(hmem);

        if let Err(e) = SetClipboardData(format, Some(HANDLE(hmem.0))) {
            let _ = GlobalFree(Some(hmem));
            return Err(CoreError::Clipboard(format!("SetClipboardData failed: {e}")));
        }
        Ok(())
    }
}

fn trim_trailing_nuls(bytes: &mut Vec<u8>) {
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
}

fn decode_utf16_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 2 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    if units.is_empty() {
        None
    } else {
        Some(String::from_utf16_lossy(&units))
    }
}

// ============================================================================
// Active & running applications backend
// ============================================================================

struct WindowsActiveAppBackend;

impl ActiveAppBackend for WindowsActiveAppBackend {
    fn frontmost_application(&self) -> Option<ActiveApplicationInfo> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return None;
            }
            process_info_from_pid(pid)
        }
    }

    fn list_running_applications(&self) -> Vec<ActiveApplicationInfo> {
        struct EnumContext {
            own_pid: u32,
            seen_ids: HashSet<String>,
            apps: Vec<ActiveApplicationInfo>,
        }

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut EnumContext);
            if !IsWindowVisible(hwnd).as_bool() {
                return TRUE;
            }
            if GetWindowTextLengthW(hwnd) <= 0 {
                return TRUE;
            }
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
                return TRUE;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == ctx.own_pid {
                return TRUE;
            }
            if let Some(info) = process_info_from_pid(pid) {
                let key = info.identifier.to_ascii_lowercase();
                if ctx.seen_ids.insert(key) {
                    ctx.apps.push(info);
                }
            }
            TRUE
        }

        let mut ctx = EnumContext {
            own_pid: unsafe { GetCurrentProcessId() },
            seen_ids: HashSet::new(),
            apps: Vec::new(),
        };

        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut EnumContext as isize));
        }

        ctx.apps
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        ctx.apps
    }
}

fn process_info_from_pid(pid: u32) -> Option<ActiveApplicationInfo> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let query_ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !query_ok || len == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        let file_name = Path::new(&full_path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
            .filter(|s| !s.is_empty())?;
        let display_name = file_name
            .strip_suffix(".exe")
            .or_else(|| file_name.strip_suffix(".EXE"))
            .unwrap_or(&file_name)
            .to_string();

        Some(ActiveApplicationInfo {
            identifier: file_name,
            name: display_name,
            process_id: pid,
            executable_path: Some(full_path),
        })
    }
}

// ============================================================================
// Direct paste backend (SetForegroundWindow + GetAsyncKeyState + SendInput)
// ============================================================================

struct WindowsDirectPasteBackend;

impl DirectPasteBackend for WindowsDirectPasteBackend {
    fn own_process_id(&self) -> u32 {
        unsafe { GetCurrentProcessId() }
    }

    fn foreground_window(&self) -> Option<WindowIdentity> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            Some(WindowIdentity::new(hwnd.0 as usize as u64, pid))
        }
    }

    fn are_modifiers_released(&self) -> bool {
        let modifier_vks: [VIRTUAL_KEY; 11] = [
            VK_CONTROL,
            VK_LCONTROL,
            VK_RCONTROL,
            VK_SHIFT,
            VK_LSHIFT,
            VK_RSHIFT,
            VK_MENU,
            VK_LMENU,
            VK_RMENU,
            VK_LWIN,
            VK_RWIN,
        ];
        unsafe {
            modifier_vks
                .iter()
                .all(|vk| (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) == 0)
        }
    }

    fn restore_focus(&self, target: WindowIdentity) -> CoreResult<()> {
        if !target.is_valid() {
            return Err(CoreError::Platform("invalid target HWND".to_string()));
        }
        let hwnd = HWND(target.window_handle as usize as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return Err(CoreError::Platform("target window no longer exists".into()));
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if target.process_id != 0 {
                let _ = AllowSetForegroundWindow(target.process_id);
            }
            if !SetForegroundWindow(hwnd).as_bool() {
                return Err(CoreError::Platform("SetForegroundWindow returned FALSE".into()));
            }
        }
        Ok(())
    }

    fn send_paste_shortcut(&self, target: WindowIdentity) -> CoreResult<()> {
        let target_hwnd = HWND(target.window_handle as usize as *mut c_void);
        unsafe {
            // Final focus safeguard right before synthesizing Ctrl+V
            let current = GetForegroundWindow();
            if current != target_hwnd {
                let mut current_pid = 0u32;
                GetWindowThreadProcessId(current, Some(&mut current_pid));
                if target.process_id == 0 || current_pid != target.process_id {
                    return Err(CoreError::Cancelled);
                }
            }

            let make_key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };

            let inputs = [
                make_key(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
                make_key(VK_V, KEYBD_EVENT_FLAGS(0)),
                make_key(VK_V, KEYEVENTF_KEYUP),
                make_key(VK_CONTROL, KEYEVENTF_KEYUP),
            ];

            let sent = SendInput(&inputs, size_of::<INPUT>() as i32);
            if sent != inputs.len() as u32 {
                return Err(CoreError::Platform(format!(
                    "SendInput sent {sent}/{} events",
                    inputs.len()
                )));
            }
        }
        Ok(())
    }
}

// ============================================================================
// Launch at Login backend (HKCU\Software\Microsoft\Windows\CurrentVersion\Run)
// ============================================================================

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

struct WindowsLaunchAtLoginBackend;

impl LaunchAtLoginBackend for WindowsLaunchAtLoginBackend {
    fn is_enabled(&self) -> CoreResult<bool> {
        unsafe {
            let mut key = HKEY::default();
            let err = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                RUN_REG_SUBKEY,
                None,
                KEY_READ,
                &mut key,
            );
            if err == ERROR_FILE_NOT_FOUND {
                return Ok(false);
            }
            if err != ERROR_SUCCESS {
                return Err(CoreError::Platform(format!("RegOpenKeyExW failed: {err:?}")));
            }
            let _guard = RegKeyGuard(key);

            let mut value_type = REG_VALUE_TYPE(0);
            let mut byte_len = 0u32;
            let qerr = RegQueryValueExW(
                key,
                RUN_REG_VALUE_NAME,
                None,
                Some(&mut value_type),
                None,
                Some(&mut byte_len),
            );
            if qerr == ERROR_FILE_NOT_FOUND {
                return Ok(false);
            }
            if qerr != ERROR_SUCCESS {
                return Err(CoreError::Platform(format!(
                    "RegQueryValueExW failed: {qerr:?}"
                )));
            }
            Ok(byte_len > 2)
        }
    }

    fn set_enabled(&self, enabled: bool) -> CoreResult<()> {
        if enabled {
            let exe = std::env::current_exe().map_err(CoreError::Io)?;
            let quoted = format!("\"{}\"", exe.display());
            let mut utf16: Vec<u16> = quoted.encode_utf16().collect();
            utf16.push(0);
            let bytes =
                unsafe { slice::from_raw_parts(utf16.as_ptr() as *const u8, utf16.len() * 2) };

            unsafe {
                let mut key = HKEY::default();
                let err = RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    RUN_REG_SUBKEY,
                    None,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    None,
                    &mut key,
                    None,
                );
                if err != ERROR_SUCCESS {
                    return Err(CoreError::Platform(format!(
                        "RegCreateKeyExW failed: {err:?}"
                    )));
                }
                let _guard = RegKeyGuard(key);

                let serr = RegSetValueExW(
                    key,
                    RUN_REG_VALUE_NAME,
                    None,
                    REG_SZ,
                    Some(bytes),
                );
                if serr != ERROR_SUCCESS {
                    return Err(CoreError::Platform(format!(
                        "RegSetValueExW failed: {serr:?}"
                    )));
                }
            }
            Ok(())
        } else {
            unsafe {
                let mut key = HKEY::default();
                let err = RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    RUN_REG_SUBKEY,
                    None,
                    KEY_SET_VALUE,
                    &mut key,
                );
                if err == ERROR_FILE_NOT_FOUND {
                    return Ok(());
                }
                if err != ERROR_SUCCESS {
                    return Err(CoreError::Platform(format!("RegOpenKeyExW failed: {err:?}")));
                }
                let _guard = RegKeyGuard(key);

                let derr = RegDeleteValueW(key, RUN_REG_VALUE_NAME);
                if derr == ERROR_SUCCESS || derr == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(CoreError::Platform(format!(
                        "RegDeleteValueW failed: {derr:?}"
                    )))
                }
            }
        }
    }
}

// ============================================================================
// Bottom-anchored monitor work-area geometry
// ============================================================================

pub fn cursor_monitor_panel_geometry() -> Option<PanelGeometry> {
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt).is_err() {
            return None;
        }
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        if hmon.0.is_null() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..zeroed()
        };
        if !GetMonitorInfoW(hmon, &mut info).as_bool() {
            return None;
        }

        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);

        let rc = info.rcWork;
        Some(compute_bottom_panel_geometry(
            rc.left, rc.top, rc.right, rc.bottom, dpi_x,
        ))
    }
}
