//! Central application controller coordinating `mepaste-core`, persistence,
//! thumbnail caching, Win32 platform services, Tauri windows, and tray updates.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use mepaste_core::ipc::{
    events, HistoryStateDto, RunningApplicationDto, SelectRecordResultDto, SettingsDto,
};
use mepaste_core::{
    execute_direct_paste_loop, AppState, CaptureOutcome, ClipboardKind, DirectPasteGuard,
    ExcludedApplication, HistoryScope, HistoryStore, HotKey, SelectOutcome, SettingsStore,
    WindowIdentity,
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Wry};
use uuid::Uuid;

use crate::platform::{PlatformEvent, PlatformServices};
use crate::thumbnail_cache::ThumbnailCache;
use crate::tray::TrayHandles;

pub const WINDOW_HISTORY: &str = "history";
pub const WINDOW_SETTINGS: &str = "settings";

/// Minimum grace period after showing the history panel before blur-to-hide takes effect,
/// preventing spurious focus transitions during initial window activation on Windows.
const SHOW_BLUR_GRACE: Duration = Duration::from_millis(160);
const SAVE_DEBOUNCE: Duration = Duration::from_millis(250);

pub struct AppController {
    state: Mutex<AppState>,
    history_store: HistoryStore,
    settings_store: SettingsStore,
    thumbnails: ThumbnailCache,
    platform: PlatformServices,
    app_version: String,
    previous_window: Mutex<Option<WindowIdentity>>,
    panel_is_visible: Arc<AtomicBool>,
    panel_shown_at: Mutex<Option<Instant>>,
    save_generation: Arc<AtomicU64>,
    tray: Mutex<Option<TrayHandles>>,
}

impl AppController {
    pub fn new(
        history_store: HistoryStore,
        settings_store: SettingsStore,
        platform: PlatformServices,
        app_version: String,
    ) -> Self {
        let mut settings = settings_store.load().unwrap_or_default();
        if let Ok(actual_launch) = platform.launch_at_login.is_enabled() {
            settings.launch_at_login = actual_launch;
        }

        let mut app_state = AppState::new(settings);
        let initial_seq = platform.clipboard.sequence_number();
        app_state.initialize_clipboard_sequence(initial_seq);
        let _ = app_state.load_from_store(&history_store, Utc::now());

        let initial_hot_key = app_state.settings().hot_key.clone();
        if let Err(err) = platform.hotkey.register(&initial_hot_key) {
            eprintln!("MePaste: failed to register initial global hotkey: {err}");
        }

        Self {
            state: Mutex::new(app_state),
            history_store,
            settings_store,
            thumbnails: ThumbnailCache::new(),
            platform,
            app_version,
            previous_window: Mutex::new(None),
            panel_is_visible: Arc::new(AtomicBool::new(false)),
            panel_shown_at: Mutex::new(None),
            save_generation: Arc::new(AtomicU64::new(0)),
            tray: Mutex::new(None),
        }
    }

    pub fn attach_tray(&self, handles: TrayHandles) {
        if let Ok(mut guard) = self.tray.lock() {
            *guard = Some(handles);
        }
        self.refresh_tray();
    }

    pub fn handle_platform_event(self: &Arc<Self>, app: &AppHandle<Wry>, event: PlatformEvent) {
        match event {
            PlatformEvent::ClipboardUpdated => {
                self.capture_current_clipboard(app);
            }
            PlatformEvent::HotKeyPressed => {
                self.toggle_history_panel(app);
            }
            PlatformEvent::SingleInstanceActivated => {
                self.show_history_panel(app);
            }
        }
    }

    pub fn capture_current_clipboard(self: &Arc<Self>, app: &AppHandle<Wry>) {
        let session = {
            let Ok(guard) = self.state.lock() else {
                return;
            };
            if guard.settings().is_capture_paused {
                return;
            }
            guard.capture_session()
        };

        let snapshot = match self.platform.clipboard.read_current() {
            Ok(Some(snap)) => snap,
            _ => return,
        };

        let (outcome, history_dto, settings_dto, evicted_ids) = {
            let Ok(mut guard) = self.state.lock() else {
                return;
            };
            let prev_ids: Vec<Uuid> = guard.records().iter().map(|r| r.id).collect();
            let outcome = guard.process_clipboard_snapshot(snapshot, session, Utc::now());
            let next_ids: std::collections::HashSet<Uuid> =
                guard.records().iter().map(|r| r.id).collect();
            let evicted: Vec<Uuid> = prev_ids
                .into_iter()
                .filter(|id| !next_ids.contains(id))
                .collect();
            let h_dto = guard.to_history_state_dto();
            let s_dto = self.settings_dto_from_locked(&guard);
            (outcome, h_dto, s_dto, evicted)
        };

        if !evicted_ids.is_empty() {
            self.thumbnails.evict(&evicted_ids);
        }

        if matches!(outcome, CaptureOutcome::Captured(_)) {
            self.schedule_history_save();
            self.emit_history_updated(app, &history_dto);
            self.emit_settings_updated(app, &settings_dto);
            self.refresh_tray();
        }
    }

    // --- History Panel Visibility & Positioning ---

    pub fn toggle_history_panel(&self, app: &AppHandle<Wry>) {
        if self.panel_is_visible.load(Ordering::SeqCst) {
            self.dismiss_history_panel(app, true);
        } else {
            self.show_history_panel(app);
        }
    }

    pub fn show_history_panel(&self, app: &AppHandle<Wry>) {
        // Remember foreground window BEFORE our panel takes focus so we can restore
        // focus (and optionally Direct Paste) when the panel dismisses.
        if let Some(fg) = self.platform.direct_paste.foreground_window() {
            if fg.process_id != self.platform.direct_paste.own_process_id() {
                if let Ok(mut prev) = self.previous_window.lock() {
                    *prev = Some(fg);
                }
            }
        }

        let history_dto = {
            let Ok(mut guard) = self.state.lock() else {
                return;
            };
            guard.open_panel();
            guard.to_history_state_dto()
        };

        self.panel_is_visible.store(true, Ordering::SeqCst);
        if let Ok(mut shown_at) = self.panel_shown_at.lock() {
            *shown_at = Some(Instant::now());
        }

        if let Some(win) = app.get_webview_window(WINDOW_HISTORY) {
            if let Some(geom) = self.platform.cursor_panel_geometry() {
                let _ = win.set_size(PhysicalSize::new(geom.width, geom.height));
                let _ = win.set_position(PhysicalPosition::new(geom.x, geom.y));
            }
            let _ = win.show();
            let _ = win.set_focus();
        }

        let _ = app.emit(events::PANEL_SHOWN, &history_dto);
        self.emit_history_updated(app, &history_dto);
    }

    pub fn dismiss_history_panel(
        &self,
        app: &AppHandle<Wry>,
        restore_focus: bool,
    ) -> Option<WindowIdentity> {
        let target = if let Ok(mut prev) = self.previous_window.lock() {
            prev.take()
        } else {
            None
        };

        self.panel_is_visible.store(false, Ordering::SeqCst);
        if let Ok(mut shown_at) = self.panel_shown_at.lock() {
            *shown_at = None;
        }

        if let Ok(mut guard) = self.state.lock() {
            guard.hide_panel();
        }

        if let Some(win) = app.get_webview_window(WINDOW_HISTORY) {
            let _ = win.hide();
        }

        let _ = app.emit(events::PANEL_HIDDEN, serde_json::Value::Null);

        if restore_focus {
            if let Some(win_id) = target {
                if win_id.process_id != self.platform.direct_paste.own_process_id() {
                    let _ = self.platform.direct_paste.restore_focus(win_id);
                }
            }
        }

        target
    }

    /// Invoked when the `history` window loses focus (user clicked another app).
    /// Leaves focus on whichever window the user clicked, matching macOS `windowDidResignKey`.
    pub fn handle_history_blur(&self, app: &AppHandle<Wry>) {
        if !self.panel_is_visible.load(Ordering::SeqCst) {
            return;
        }
        if let Ok(shown_at) = self.panel_shown_at.lock() {
            if let Some(ts) = *shown_at {
                if ts.elapsed() < SHOW_BLUR_GRACE {
                    return;
                }
            }
        }
        let _ = self.dismiss_history_panel(app, false);
    }

    pub fn open_settings_window(&self, app: &AppHandle<Wry>) -> Result<(), String> {
        if self.panel_is_visible.load(Ordering::SeqCst) {
            let _ = self.dismiss_history_panel(app, false);
        }
        if let Some(win) = app.get_webview_window(WINDOW_SETTINGS) {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
            let settings_dto = self.get_settings();
            self.emit_settings_updated(app, &settings_dto);
            Ok(())
        } else {
            Err("settings window not found".to_string())
        }
    }

    // --- History Commands ---

    pub fn get_history_state(&self) -> HistoryStateDto {
        self.state
            .lock()
            .map(|g| g.to_history_state_dto())
            .unwrap_or_else(|_| AppState::default().to_history_state_dto())
    }

    pub fn get_record_thumbnail(&self, id: &str) -> Option<String> {
        let uuid = Uuid::parse_str(id).ok()?;
        if let Some(cached) = self.thumbnails.get(&uuid) {
            return Some(cached);
        }
        let image_bytes = {
            let guard = self.state.lock().ok()?;
            let record = guard.record_by_id(uuid)?;
            record.image_data().map(|b| b.to_vec())?
        };
        if let Some(data_url) = self.thumbnails.get_or_decode(uuid, &image_bytes) {
            return Some(data_url);
        }
        // Fallback to raw data URL from core if image crate couldn't re-encode
        let guard = self.state.lock().ok()?;
        guard.record_image_data_url(uuid)
    }

    pub fn set_search_text(&self, app: &AppHandle<Wry>, text: String) -> HistoryStateDto {
        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            guard.set_search_text(text);
            guard.to_history_state_dto()
        };
        self.emit_history_updated(app, &dto);
        dto
    }

    pub fn set_history_scope(&self, app: &AppHandle<Wry>, scope: HistoryScope) -> HistoryStateDto {
        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            guard.set_history_scope(scope);
            guard.to_history_state_dto()
        };
        self.emit_history_updated(app, &dto);
        dto
    }

    pub fn set_kind_filter(
        &self,
        app: &AppHandle<Wry>,
        kind: Option<ClipboardKind>,
    ) -> HistoryStateDto {
        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            guard.set_kind_filter(kind);
            guard.to_history_state_dto()
        };
        self.emit_history_updated(app, &dto);
        dto
    }

    pub fn set_selected_record(&self, app: &AppHandle<Wry>, id: Option<String>) -> HistoryStateDto {
        let parsed = id.and_then(|s| Uuid::parse_str(&s).ok());
        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            guard.set_selected_record(parsed);
            guard.to_history_state_dto()
        };
        self.emit_history_updated(app, &dto);
        dto
    }

    pub fn move_selection(&self, app: &AppHandle<Wry>, offset: isize) -> HistoryStateDto {
        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            guard.move_selection(offset);
            guard.to_history_state_dto()
        };
        self.emit_history_updated(app, &dto);
        dto
    }

    pub fn select_record(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        id: &str,
        as_plain_text: bool,
        copy_only: bool,
    ) -> SelectRecordResultDto {
        let Ok(uuid) = Uuid::parse_str(id) else {
            return SelectRecordResultDto {
                success: false,
                pasted_directly: false,
                error_message: Some("无效的记录 ID".to_string()),
            };
        };

        let (outcome, history_dto, guard_handle) = {
            let mut guard = self.state.lock().expect("state lock");
            let outcome = guard.select_record(
                uuid,
                as_plain_text,
                copy_only,
                self.platform.clipboard.as_ref(),
                Utc::now(),
            );
            let dto = guard.to_history_state_dto();
            let paste_guard = guard.direct_paste_guard();
            (outcome, dto, paste_guard)
        };

        self.finalize_select_outcome(app, outcome, history_dto, guard_handle)
    }

    pub fn select_current_record(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        as_plain_text: bool,
    ) -> SelectRecordResultDto {
        let (outcome, history_dto, guard_handle) = {
            let mut guard = self.state.lock().expect("state lock");
            let outcome = guard.select_current_record(
                as_plain_text,
                self.platform.clipboard.as_ref(),
                Utc::now(),
            );
            let dto = guard.to_history_state_dto();
            let paste_guard = guard.direct_paste_guard();
            (outcome, dto, paste_guard)
        };

        self.finalize_select_outcome(app, outcome, history_dto, guard_handle)
    }

    pub fn quick_paste(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        number: u8,
        as_plain_text: bool,
    ) -> SelectRecordResultDto {
        let (outcome, history_dto, guard_handle) = {
            let mut guard = self.state.lock().expect("state lock");
            let outcome = guard.quick_paste(
                number,
                as_plain_text,
                self.platform.clipboard.as_ref(),
                Utc::now(),
            );
            let dto = guard.to_history_state_dto();
            let paste_guard = guard.direct_paste_guard();
            (outcome, dto, paste_guard)
        };

        self.finalize_select_outcome(app, outcome, history_dto, guard_handle)
    }

    fn finalize_select_outcome(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        outcome: SelectOutcome,
        history_dto: HistoryStateDto,
        paste_guard: Arc<DirectPasteGuard>,
    ) -> SelectRecordResultDto {
        self.emit_history_updated(app, &history_dto);

        match outcome {
            SelectOutcome::NotFound => SelectRecordResultDto {
                success: false,
                pasted_directly: false,
                error_message: Some("未找到选中的剪贴板记录。".to_string()),
            },
            SelectOutcome::UnsupportedPlainText(msg) | SelectOutcome::ClipboardWriteFailed(msg) => {
                SelectRecordResultDto {
                    success: false,
                    pasted_directly: false,
                    error_message: Some(msg),
                }
            }
            SelectOutcome::Copied {
                should_direct_paste,
                expected_clipboard_seq,
                ..
            } => {
                self.schedule_history_save();
                let target = self.dismiss_history_panel(app, true);

                let mut pasted_directly = false;
                if should_direct_paste {
                    if let Some(target_win) = target {
                        let own_pid = self.platform.direct_paste.own_process_id();
                        if let Some(session) = paste_guard.begin_session(
                            target_win,
                            0,
                            own_pid,
                            expected_clipboard_seq,
                            DirectPasteGuard::DEFAULT_MAX_ATTEMPTS,
                        ) {
                            pasted_directly = true;
                            let paste_backend = Arc::clone(&self.platform.direct_paste);
                            let clipboard_backend = Arc::clone(&self.platform.clipboard);
                            let panel_visible = Arc::clone(&self.panel_is_visible);
                            thread::spawn(move || {
                                let _ = execute_direct_paste_loop(
                                    &paste_guard,
                                    session,
                                    paste_backend.as_ref(),
                                    clipboard_backend.as_ref(),
                                    &panel_visible,
                                    DirectPasteGuard::DEFAULT_RETRY_DELAY,
                                );
                            });
                        }
                    }
                }

                SelectRecordResultDto {
                    success: true,
                    pasted_directly,
                    error_message: None,
                }
            }
        }
    }

    pub fn toggle_favorite(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        id: &str,
    ) -> HistoryStateDto {
        let Ok(uuid) = Uuid::parse_str(id) else {
            return self.get_history_state();
        };

        let (changed, history_dto, settings_dto, evicted_ids) = {
            let mut guard = self.state.lock().expect("state lock");
            let prev_ids: Vec<Uuid> = guard.records().iter().map(|r| r.id).collect();
            let changed = guard.toggle_favorite(uuid, Utc::now());
            let next_ids: std::collections::HashSet<Uuid> =
                guard.records().iter().map(|r| r.id).collect();
            let evicted: Vec<Uuid> = prev_ids
                .into_iter()
                .filter(|id| !next_ids.contains(id))
                .collect();
            let h_dto = guard.to_history_state_dto();
            let s_dto = self.settings_dto_from_locked(&guard);
            (changed, h_dto, s_dto, evicted)
        };

        if !evicted_ids.is_empty() {
            self.thumbnails.evict(&evicted_ids);
        }

        if changed {
            self.schedule_history_save();
            self.emit_history_updated(app, &history_dto);
            self.emit_settings_updated(app, &settings_dto);
            self.refresh_tray();
        }
        history_dto
    }

    pub fn delete_record(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        id: &str,
    ) -> HistoryStateDto {
        let Ok(uuid) = Uuid::parse_str(id) else {
            return self.get_history_state();
        };

        let (changed, history_dto, settings_dto) = {
            let mut guard = self.state.lock().expect("state lock");
            let changed = guard.delete_record(uuid);
            let h_dto = guard.to_history_state_dto();
            let s_dto = self.settings_dto_from_locked(&guard);
            (changed, h_dto, s_dto)
        };

        if changed {
            self.thumbnails.evict(&[uuid]);
            self.schedule_history_save();
            self.emit_history_updated(app, &history_dto);
            self.emit_settings_updated(app, &settings_dto);
            self.refresh_tray();
        }
        history_dto
    }

    pub fn clear_history(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        include_favorites: bool,
    ) -> HistoryStateDto {
        let (removed, history_dto, settings_dto, evicted_ids) = {
            let mut guard = self.state.lock().expect("state lock");
            let prev_ids: Vec<Uuid> = guard.records().iter().map(|r| r.id).collect();
            let removed = guard.clear_history(include_favorites);
            let next_ids: std::collections::HashSet<Uuid> =
                guard.records().iter().map(|r| r.id).collect();
            let evicted: Vec<Uuid> = prev_ids
                .into_iter()
                .filter(|id| !next_ids.contains(id))
                .collect();
            let h_dto = guard.to_history_state_dto();
            let s_dto = self.settings_dto_from_locked(&guard);
            (removed, h_dto, s_dto, evicted)
        };

        if include_favorites {
            self.thumbnails.clear();
        } else if !evicted_ids.is_empty() {
            self.thumbnails.evict(&evicted_ids);
        }

        if removed > 0 {
            self.schedule_history_save();
            self.emit_history_updated(app, &history_dto);
            self.emit_settings_updated(app, &settings_dto);
            self.refresh_tray();
        }
        history_dto
    }

    // --- Settings Commands ---

    pub fn get_settings(&self) -> SettingsDto {
        let launch_actual = self.platform.launch_at_login.is_enabled().ok();
        let mut guard = self.state.lock().expect("state lock");
        if let Some(enabled) = launch_actual {
            guard.set_launch_at_login(enabled);
        }
        self.settings_dto_from_locked(&guard)
    }

    pub fn set_launch_at_login(
        &self,
        app: &AppHandle<Wry>,
        enabled: bool,
    ) -> Result<SettingsDto, String> {
        self.platform
            .launch_at_login
            .set_enabled(enabled)
            .map_err(|e| e.to_string())?;
        let actual = self
            .platform
            .launch_at_login
            .is_enabled()
            .unwrap_or(enabled);

        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            guard.set_launch_at_login(actual);
            let _ = self.settings_store.save(guard.settings());
            self.settings_dto_from_locked(&guard)
        };

        self.emit_settings_updated(app, &dto);
        self.refresh_tray();
        Ok(dto)
    }

    pub fn set_paste_to_active_application(
        &self,
        app: &AppHandle<Wry>,
        enabled: bool,
    ) -> SettingsDto {
        let (history_dto, settings_dto) = {
            let mut guard = self.state.lock().expect("state lock");
            guard.set_paste_to_active_application(enabled);
            let _ = self.settings_store.save(guard.settings());
            (
                guard.to_history_state_dto(),
                self.settings_dto_from_locked(&guard),
            )
        };
        self.emit_history_updated(app, &history_dto);
        self.emit_settings_updated(app, &settings_dto);
        settings_dto
    }

    pub fn update_hot_key(
        &self,
        app: &AppHandle<Wry>,
        key_code: u32,
        modifiers: u32,
        key: Option<String>,
    ) -> SettingsDto {
        let new_hk = HotKey::new(key_code, modifiers, key);
        let (ok, dto) = {
            let mut guard = self.state.lock().expect("state lock");
            let res = guard.update_hot_key(new_hk, self.platform.hotkey.as_ref());
            if res.is_ok() {
                let _ = self.settings_store.save(guard.settings());
            }
            (res.is_ok(), self.settings_dto_from_locked(&guard))
        };

        self.emit_settings_updated(app, &dto);
        if ok {
            self.refresh_tray();
        }
        dto
    }

    pub fn reset_hot_key(&self, app: &AppHandle<Wry>) -> SettingsDto {
        let (ok, dto) = {
            let mut guard = self.state.lock().expect("state lock");
            let res = guard.reset_hot_key(self.platform.hotkey.as_ref());
            if res.is_ok() {
                let _ = self.settings_store.save(guard.settings());
            }
            (res.is_ok(), self.settings_dto_from_locked(&guard))
        };

        self.emit_settings_updated(app, &dto);
        if ok {
            self.refresh_tray();
        }
        dto
    }

    pub fn set_retention_policy(
        self: &Arc<Self>,
        app: &AppHandle<Wry>,
        maximum_record_count: usize,
        maximum_age_days: u32,
    ) -> SettingsDto {
        let (history_changed, history_dto, settings_dto, evicted_ids) = {
            let mut guard = self.state.lock().expect("state lock");
            let prev_ids: Vec<Uuid> = guard.records().iter().map(|r| r.id).collect();
            guard.set_retention_policy(maximum_record_count, maximum_age_days, Utc::now());
            let _ = self.settings_store.save(guard.settings());
            let next_ids: std::collections::HashSet<Uuid> =
                guard.records().iter().map(|r| r.id).collect();
            let evicted: Vec<Uuid> = prev_ids
                .into_iter()
                .filter(|id| !next_ids.contains(id))
                .collect();
            let changed = !evicted.is_empty();
            (
                changed,
                guard.to_history_state_dto(),
                self.settings_dto_from_locked(&guard),
                evicted,
            )
        };

        if !evicted_ids.is_empty() {
            self.thumbnails.evict(&evicted_ids);
        }
        if history_changed {
            self.schedule_history_save();
            self.emit_history_updated(app, &history_dto);
            self.refresh_tray();
        }
        self.emit_settings_updated(app, &settings_dto);
        settings_dto
    }

    pub fn set_capture_paused(&self, app: &AppHandle<Wry>, paused: bool) -> SettingsDto {
        let seq = self.platform.clipboard.sequence_number();
        let (history_dto, settings_dto) = {
            let mut guard = self.state.lock().expect("state lock");
            guard.set_capture_paused(paused, seq);
            let _ = self.settings_store.save(guard.settings());
            (
                guard.to_history_state_dto(),
                self.settings_dto_from_locked(&guard),
            )
        };

        self.emit_history_updated(app, &history_dto);
        self.emit_settings_updated(app, &settings_dto);
        self.refresh_tray();
        settings_dto
    }

    pub fn add_excluded_application(
        &self,
        app: &AppHandle<Wry>,
        identifier: String,
        name: String,
    ) -> SettingsDto {
        let seq = self.platform.clipboard.sequence_number();
        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            if let Some(excluded) = ExcludedApplication::new(identifier, name) {
                if guard.exclude_application(excluded, seq) {
                    let _ = self.settings_store.save(guard.settings());
                }
            }
            self.settings_dto_from_locked(&guard)
        };
        self.emit_settings_updated(app, &dto);
        dto
    }

    pub fn remove_excluded_application(
        &self,
        app: &AppHandle<Wry>,
        identifier: &str,
    ) -> SettingsDto {
        let seq = self.platform.clipboard.sequence_number();
        let dto = {
            let mut guard = self.state.lock().expect("state lock");
            if guard.remove_excluded_application(identifier, seq) {
                let _ = self.settings_store.save(guard.settings());
            }
            self.settings_dto_from_locked(&guard)
        };
        self.emit_settings_updated(app, &dto);
        dto
    }

    pub fn list_running_applications(&self) -> Vec<RunningApplicationDto> {
        self.platform
            .active_app
            .list_running_applications()
            .into_iter()
            .map(RunningApplicationDto::from)
            .collect()
    }

    // --- Persistence & Shutdown ---

    fn schedule_history_save(self: &Arc<Self>) {
        let generation = self.save_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let controller = Arc::clone(self);
        thread::spawn(move || {
            thread::sleep(SAVE_DEBOUNCE);
            if controller.save_generation.load(Ordering::SeqCst) != generation {
                return;
            }
            controller.flush_pending_history();
        });
    }

    pub fn flush_pending_history(&self) {
        if let Ok(mut guard) = self.state.lock() {
            if let Err(err) = guard.flush_pending_history(&self.history_store) {
                eprintln!("MePaste: failed to persist clipboard history: {err}");
            }
        }
    }

    pub fn shutdown_and_flush(&self) {
        if let Ok(guard) = self.state.lock() {
            guard.direct_paste_guard().cancel();
            let _ = self.settings_store.save(guard.settings());
        }
        let _ = self.platform.hotkey.unregister();
        self.flush_pending_history();
    }

    // --- Internal Helpers ---

    fn settings_dto_from_locked(&self, state: &AppState) -> SettingsDto {
        state.to_settings_dto(state.settings().launch_at_login, &self.app_version)
    }

    fn emit_history_updated(&self, app: &AppHandle<Wry>, dto: &HistoryStateDto) {
        let _ = app.emit(events::HISTORY_UPDATED, dto);
    }

    fn emit_settings_updated(&self, app: &AppHandle<Wry>, dto: &SettingsDto) {
        let _ = app.emit(events::SETTINGS_UPDATED, dto);
    }

    fn refresh_tray(&self) {
        let settings = {
            let Ok(guard) = self.state.lock() else {
                return;
            };
            self.settings_dto_from_locked(&guard)
        };
        if let Ok(tray_guard) = self.tray.lock() {
            if let Some(ref handles) = *tray_guard {
                handles.update(
                    &settings.hot_key.display_name,
                    settings.total_count,
                    settings.favorite_count,
                    settings.is_capture_paused,
                    settings.launch_at_login,
                );
            }
        }
    }
}
