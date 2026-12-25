use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::direct_paste::DirectPasteGuard;
use crate::error::CoreResult;
use crate::ipc::{
    ClipboardRecordDto, ExcludedApplicationDto, HistoryStateDto, HotKeyDto, SettingsDto,
};
use crate::models::{
    privacy_markers, AppSettings, ClipboardKind, ClipboardRecord, ExcludedApplication,
    HistoryScope, HotKey, SearchQuery,
};
use crate::platform::{ClipboardBackend, HotKeyBackend, RawClipboardSnapshot};
use crate::search::HistorySearch;
use crate::store::HistoryStore;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureOutcome {
    Captured(Uuid),
    SkippedPaused,
    SkippedStaleSession,
    SkippedDuplicateSequence,
    SkippedExcludedApp,
    SkippedPrivateMarker,
    SkippedEmpty,
    SkippedOutOfOrderDuplicate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectOutcome {
    NotFound,
    UnsupportedPlainText(String),
    ClipboardWriteFailed(String),
    Copied {
        record_id: Uuid,
        should_direct_paste: bool,
        expected_clipboard_seq: u32,
    },
}

/// Core stateful application model with full behavioral parity to macOS `AppModel.swift`.
pub struct AppState {
    records: Vec<ClipboardRecord>,
    filtered_ids: Vec<Uuid>,
    quick_paste_index_by_id: HashMap<Uuid, u8>,
    selected_record_id: Option<Uuid>,
    history_scope: HistoryScope,
    kind_filter: Option<ClipboardKind>,
    search_text: String,
    search_query: SearchQuery,
    settings: AppSettings,
    action_error_message: Option<String>,
    hot_key_error_message: Option<String>,
    is_panel_visible: bool,
    save_revision: u64,
    persisted_revision: u64,
    capture_session: u64,
    last_clipboard_seq: Option<u32>,
    direct_paste_guard: Arc<DirectPasteGuard>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(AppSettings::default())
    }
}

impl AppState {
    pub fn new(settings: AppSettings) -> Self {
        Self {
            records: Vec::new(),
            filtered_ids: Vec::new(),
            quick_paste_index_by_id: HashMap::new(),
            selected_record_id: None,
            history_scope: HistoryScope::All,
            kind_filter: None,
            search_text: String::new(),
            search_query: SearchQuery::new(""),
            settings,
            action_error_message: None,
            hot_key_error_message: None,
            is_panel_visible: false,
            save_revision: 0,
            persisted_revision: 0,
            capture_session: 1,
            last_clipboard_seq: None,
            direct_paste_guard: Arc::new(DirectPasteGuard::new()),
        }
    }

    // --- Accessors ---

    pub fn records(&self) -> &[ClipboardRecord] {
        &self.records
    }

    pub fn filtered_records(&self) -> Vec<&ClipboardRecord> {
        self.filtered_ids
            .iter()
            .filter_map(|id| self.records.iter().find(|r| r.id == *id))
            .collect()
    }

    pub fn filtered_ids(&self) -> &[Uuid] {
        &self.filtered_ids
    }

    pub fn favorite_count(&self) -> usize {
        self.records.iter().filter(|r| r.is_favorite).count()
    }

    pub fn ordinary_record_count(&self) -> usize {
        self.records.len().saturating_sub(self.favorite_count())
    }

    pub fn selected_record_id(&self) -> Option<Uuid> {
        self.selected_record_id
    }

    pub fn history_scope(&self) -> HistoryScope {
        self.history_scope
    }

    pub fn kind_filter(&self) -> Option<ClipboardKind> {
        self.kind_filter
    }

    pub fn search_text(&self) -> &str {
        &self.search_text
    }

    pub fn is_searching(&self) -> bool {
        !self.search_query.is_empty()
    }

    pub fn has_active_filters(&self) -> bool {
        self.is_searching() || self.kind_filter.is_some()
    }

    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    pub fn action_error_message(&self) -> Option<&str> {
        self.action_error_message.as_deref()
    }

    pub fn hot_key_error_message(&self) -> Option<&str> {
        self.hot_key_error_message.as_deref()
    }

    pub fn is_panel_visible(&self) -> bool {
        self.is_panel_visible
    }

    pub fn quick_paste_number(&self, id: Uuid) -> Option<u8> {
        self.quick_paste_index_by_id.get(&id).copied()
    }

    pub fn capture_session(&self) -> u64 {
        self.capture_session
    }

    pub fn has_pending_save(&self) -> bool {
        self.save_revision != self.persisted_revision
    }

    pub fn direct_paste_guard(&self) -> Arc<DirectPasteGuard> {
        Arc::clone(&self.direct_paste_guard)
    }

    pub fn record_by_id(&self, id: Uuid) -> Option<&ClipboardRecord> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn record_image_data_url(&self, id: Uuid) -> Option<String> {
        self.record_by_id(id).and_then(ClipboardRecord::image_data_url)
    }

    // --- Persistence ---

    /// Loads records from `HistoryStore`, applies the current retention policy, and refreshes filters.
    /// Marks state dirty if retention trimmed any records.
    pub fn load_from_store(&mut self, store: &HistoryStore, now: DateTime<Utc>) -> CoreResult<usize> {
        let loaded = store.load()?;
        let original_len = loaded.len();
        let retained = self.settings.retention_policy().apply(loaded, now);
        let retained_len = retained.len();
        self.records = retained;
        self.refresh_filtered_records(None);
        if retained_len != original_len {
            self.mark_dirty();
        }
        Ok(retained_len)
    }

    /// Flushes pending history changes to `HistoryStore` if any mutation occurred since the last save.
    /// Does NOT create or overwrite `history.json` when there are no pending changes.
    pub fn flush_pending_history(&mut self, store: &HistoryStore) -> CoreResult<bool> {
        if self.persisted_revision == self.save_revision {
            return Ok(false);
        }
        let revision = self.save_revision;
        store.save(&self.records)?;
        self.persisted_revision = self.persisted_revision.max(revision);
        Ok(true)
    }

    // --- Capture & Privacy ---

    /// Records the initial OS clipboard sequence number on startup so pre-existing clipboard
    /// content is not spuriously captured when monitoring starts.
    pub fn initialize_clipboard_sequence(&mut self, seq: u32) {
        self.last_clipboard_seq = Some(seq);
    }

    /// Resets the capture boundary (invalidates in-flight captures and advances the seen sequence
    /// number) so copies made while paused or from an excluded app are never backfilled later.
    pub fn reset_capture_boundary(&mut self, current_clipboard_seq: u32) {
        self.capture_session = self.capture_session.wrapping_add(1);
        self.last_clipboard_seq = Some(current_clipboard_seq);
    }

    /// Returns `true` if `active_app_identifier` matches any configured excluded application.
    pub fn is_application_excluded(&self, active_app_identifier: &str) -> bool {
        self.settings
            .excluded_applications
            .iter()
            .any(|app| app.matches(active_app_identifier))
    }

    /// Processes a raw OS clipboard snapshot with full privacy marker, excluded-app, pause,
    /// and sequence-number checks.
    pub fn process_clipboard_snapshot(
        &mut self,
        snapshot: RawClipboardSnapshot,
        observed_session: u64,
        now: DateTime<Utc>,
    ) -> CaptureOutcome {
        if observed_session != self.capture_session {
            return CaptureOutcome::SkippedStaleSession;
        }
        if self.last_clipboard_seq == Some(snapshot.sequence_number) {
            return CaptureOutcome::SkippedDuplicateSequence;
        }
        self.last_clipboard_seq = Some(snapshot.sequence_number);

        if self.settings.is_capture_paused {
            return CaptureOutcome::SkippedPaused;
        }

        if let Some(ref source_app) = snapshot.source_app {
            let excluded_by_id = self.is_application_excluded(&source_app.identifier);
            let excluded_by_path = source_app
                .executable_path
                .as_deref()
                .is_some_and(|p| self.is_application_excluded(p));
            if excluded_by_id || excluded_by_path {
                return CaptureOutcome::SkippedExcludedApp;
            }
        }

        // Check explicit format markers AND payload types for sensitive/transient/auto-generated flags.
        let has_marker = snapshot
            .markers
            .iter()
            .any(|m| privacy_markers::is_private_marker(&m.format_name, m.data.as_deref()))
            || snapshot
                .payloads
                .iter()
                .any(|p| privacy_markers::is_private_marker(&p.payload_type, Some(&p.data)));
        if has_marker {
            return CaptureOutcome::SkippedPrivateMarker;
        }

        if snapshot.payloads.is_empty() {
            return CaptureOutcome::SkippedEmpty;
        }

        let source_app_name = snapshot.source_app.map(|app| app.name);
        let record = ClipboardRecord::with_metadata(
            Uuid::new_v4(),
            now,
            snapshot.payloads,
            false,
            source_app_name,
        );
        let id = record.id;
        if self.insert_record(record, now) {
            CaptureOutcome::Captured(id)
        } else {
            CaptureOutcome::SkippedOutOfOrderDuplicate
        }
    }

    /// Inserts a `ClipboardRecord` with deduplication (preserving favorite status), chronological
    /// ordering, and immediate retention policy enforcement.
    ///
    /// Returns `false` if an out-of-order older duplicate was dropped.
    pub fn insert_record(&mut self, mut record: ClipboardRecord, now: DateTime<Utc>) -> bool {
        if let Some(existing_idx) = self
            .records
            .iter()
            .position(|existing| existing.has_same_content(&record))
        {
            if self.records[existing_idx].created_at > record.created_at {
                return false;
            }
            record.is_favorite = record.is_favorite || self.records[existing_idx].is_favorite;
            self.records.remove(existing_idx);
        }

        let insertion_index = self
            .records
            .iter()
            .position(|r| r.created_at < record.created_at)
            .unwrap_or(self.records.len());

        let record_id = record.id;
        self.records.insert(insertion_index, record);

        let retained = self
            .settings
            .retention_policy()
            .apply(std::mem::take(&mut self.records), now);
        self.records = retained;

        let preferred = if insertion_index == 0 {
            Some(record_id)
        } else {
            self.selected_record_id
        };
        self.refresh_filtered_records(preferred);
        self.mark_dirty();
        true
    }

    // --- Selection, Navigation, and Paste ---

    pub fn open_panel(&mut self) {
        self.direct_paste_guard.cancel();
        self.action_error_message = None;
        self.is_panel_visible = true;
        self.selected_record_id = self.filtered_ids.first().copied();
    }

    pub fn hide_panel(&mut self) {
        self.direct_paste_guard.cancel();
        self.is_panel_visible = false;
    }

    pub fn set_selected_record(&mut self, id: Option<Uuid>) {
        if let Some(target_id) = id {
            if self.filtered_ids.contains(&target_id) {
                self.selected_record_id = Some(target_id);
            }
        } else {
            self.selected_record_id = None;
        }
    }

    pub fn move_selection(&mut self, offset: isize) {
        if self.filtered_ids.is_empty() {
            return;
        }
        let current_index = self
            .selected_record_id
            .and_then(|id| self.filtered_ids.iter().position(|x| *x == id))
            .unwrap_or(0) as isize;
        let max_index = (self.filtered_ids.len() - 1) as isize;
        let target_index = (current_index + offset).clamp(0, max_index) as usize;
        self.selected_record_id = Some(self.filtered_ids[target_index]);
    }

    pub fn select_record(
        &mut self,
        id: Uuid,
        as_plain_text: bool,
        copy_only: bool,
        clipboard: &dyn ClipboardBackend,
        now: DateTime<Utc>,
    ) -> SelectOutcome {
        self.direct_paste_guard.cancel();
        self.action_error_message = None;

        let Some(record) = self.records.iter().find(|r| r.id == id).cloned() else {
            return SelectOutcome::NotFound;
        };

        if as_plain_text {
            let Some(plain_text) = record.plain_text_for_pasting() else {
                let msg = "无法将此内容转换为纯文本，剪贴板未更改。".to_string();
                self.action_error_message = Some(msg.clone());
                return SelectOutcome::UnsupportedPlainText(msg);
            };
            if let Err(_err) = clipboard.write_plain_text(plain_text) {
                let msg = "无法写入剪贴板，请重试。".to_string();
                self.action_error_message = Some(msg.clone());
                return SelectOutcome::ClipboardWriteFailed(msg);
            }
        } else if let Err(_err) = clipboard.write_record(&record) {
            let msg = "无法写入剪贴板，请重试。".to_string();
            self.action_error_message = Some(msg.clone());
            return SelectOutcome::ClipboardWriteFailed(msg);
        }

        // Ignore our own clipboard write so it isn't re-captured as a new entry.
        let expected_seq = clipboard.sequence_number();
        self.last_clipboard_seq = Some(expected_seq);

        self.promote_to_most_recent(id, now);

        SelectOutcome::Copied {
            record_id: id,
            should_direct_paste: !copy_only && self.settings.paste_to_active_application,
            expected_clipboard_seq: expected_seq,
        }
    }

    pub fn select_current_record(
        &mut self,
        as_plain_text: bool,
        clipboard: &dyn ClipboardBackend,
        now: DateTime<Utc>,
    ) -> SelectOutcome {
        let Some(selected_id) = self.selected_record_id else {
            return SelectOutcome::NotFound;
        };
        if !self.filtered_ids.contains(&selected_id) {
            return SelectOutcome::NotFound;
        }
        self.select_record(selected_id, as_plain_text, false, clipboard, now)
    }

    pub fn quick_paste(
        &mut self,
        number: u8,
        as_plain_text: bool,
        clipboard: &dyn ClipboardBackend,
        now: DateTime<Utc>,
    ) -> SelectOutcome {
        if !(1..=9).contains(&number) {
            return SelectOutcome::NotFound;
        }
        let idx = (number - 1) as usize;
        let Some(&record_id) = self.filtered_ids.get(idx) else {
            return SelectOutcome::NotFound;
        };
        self.selected_record_id = Some(record_id);
        self.select_record(record_id, as_plain_text, false, clipboard, now)
    }

    fn promote_to_most_recent(&mut self, id: Uuid, now: DateTime<Utc>) {
        let Some(record_index) = self.records.iter().position(|r| r.id == id) else {
            return;
        };
        let promoted_date = if let Some(newest) = self.records.first() {
            if newest.id != id && newest.created_at >= now {
                newest.created_at + Duration::milliseconds(1)
            } else {
                now.max(self.records[record_index].created_at)
            }
        } else {
            now.max(self.records[record_index].created_at)
        };

        let promoted = self.records[record_index].touched(promoted_date);
        self.records.remove(record_index);
        self.records.insert(0, promoted);

        if let Some(filtered_index) = self.filtered_ids.iter().position(|x| *x == id) {
            self.filtered_ids.remove(filtered_index);
            self.filtered_ids.insert(0, id);
            self.rebuild_quick_paste_map();
        }
        self.selected_record_id = Some(id);
        self.mark_dirty();
    }

    // --- Favorites, Deletion, Clear ---

    pub fn toggle_favorite(&mut self, id: Uuid, now: DateTime<Utc>) -> bool {
        let Some(idx) = self.records.iter().position(|r| r.id == id) else {
            return false;
        };
        self.records[idx].is_favorite = !self.records[idx].is_favorite;
        // Un-favoriting immediately re-applies retention policy!
        let retained = self
            .settings
            .retention_policy()
            .apply(std::mem::take(&mut self.records), now);
        self.records = retained;
        self.refresh_filtered_records(Some(id));
        self.mark_dirty();
        true
    }

    pub fn delete_record(&mut self, id: Uuid) -> bool {
        let Some(idx) = self.records.iter().position(|r| r.id == id) else {
            return false;
        };
        self.records.remove(idx);
        self.refresh_filtered_records(None);
        self.mark_dirty();
        true
    }

    pub fn clear_history(&mut self, include_favorites: bool) -> usize {
        let before = self.records.len();
        if include_favorites {
            self.records.clear();
        } else {
            self.records.retain(|r| r.is_favorite);
        }
        let removed = before - self.records.len();
        if removed > 0 {
            self.refresh_filtered_records(None);
            self.mark_dirty();
        }
        removed
    }

    // --- Filtering ---

    pub fn set_search_text(&mut self, text: String) {
        self.search_text = text;
        let query = SearchQuery::new(&self.search_text);
        if query == self.search_query {
            return;
        }
        self.search_query = query;
        self.refresh_filtered_records(None);
    }

    pub fn set_history_scope(&mut self, scope: HistoryScope) {
        if self.history_scope == scope {
            return;
        }
        self.history_scope = scope;
        self.refresh_filtered_records(None);
    }

    pub fn set_kind_filter(&mut self, kind: Option<ClipboardKind>) {
        if self.kind_filter == kind {
            return;
        }
        self.kind_filter = kind;
        self.refresh_filtered_records(None);
    }

    // --- Settings Mutations ---

    pub fn set_retention_policy(
        &mut self,
        maximum_record_count: usize,
        maximum_age_days: u32,
        now: DateTime<Utc>,
    ) {
        if self.settings.maximum_record_count == maximum_record_count
            && self.settings.maximum_age_days == maximum_age_days
        {
            return;
        }
        self.settings.maximum_record_count = maximum_record_count;
        self.settings.maximum_age_days = maximum_age_days;
        self.apply_retention_policy(now);
    }

    pub fn set_paste_to_active_application(&mut self, enabled: bool) {
        self.settings.paste_to_active_application = enabled;
        if !enabled {
            self.direct_paste_guard.cancel();
        }
    }

    pub fn set_launch_at_login(&mut self, enabled: bool) {
        self.settings.launch_at_login = enabled;
    }

    pub fn set_capture_paused(&mut self, paused: bool, current_clipboard_seq: u32) {
        if self.settings.is_capture_paused == paused {
            return;
        }
        self.settings.is_capture_paused = paused;
        self.reset_capture_boundary(current_clipboard_seq);
    }

    pub fn exclude_application(
        &mut self,
        application: ExcludedApplication,
        current_clipboard_seq: u32,
    ) -> bool {
        let normalized = application.normalized_identifier();
        if normalized.is_empty()
            || self
                .settings
                .excluded_applications
                .iter()
                .any(|existing| existing.normalized_identifier() == normalized)
        {
            return false;
        }
        self.settings.excluded_applications.push(application);
        self.settings
            .excluded_applications
            .sort_by_key(|a| a.name.to_lowercase());
        self.reset_capture_boundary(current_clipboard_seq);
        true
    }

    pub fn remove_excluded_application(
        &mut self,
        identifier: &str,
        current_clipboard_seq: u32,
    ) -> bool {
        let target = identifier.trim().to_ascii_lowercase();
        let before = self.settings.excluded_applications.len();
        self.settings
            .excluded_applications
            .retain(|app| app.normalized_identifier() != target);
        if self.settings.excluded_applications.len() != before {
            self.reset_capture_boundary(current_clipboard_seq);
            true
        } else {
            false
        }
    }

    pub fn update_hot_key(
        &mut self,
        new_hot_key: HotKey,
        backend: &dyn HotKeyBackend,
    ) -> Result<(), String> {
        if !new_hot_key.is_valid() {
            let msg = "快捷键必须包含至少一个修饰键（Ctrl / Alt / Shift / Win）和一个主键。".to_string();
            self.hot_key_error_message = Some(msg.clone());
            return Err(msg);
        }

        if backend.register(&new_hot_key).is_err() {
            let msg = "该快捷键已被其他应用占用，请换一个组合。".to_string();
            self.hot_key_error_message = Some(msg.clone());
            let _ = backend.register(&self.settings.hot_key);
            return Err(msg);
        }

        self.settings.hot_key = new_hot_key;
        self.hot_key_error_message = None;
        Ok(())
    }

    pub fn reset_hot_key(&mut self, backend: &dyn HotKeyBackend) -> Result<(), String> {
        self.update_hot_key(HotKey::default(), backend)
    }

    // --- DTO Builders ---

    pub fn to_history_state_dto(&self) -> HistoryStateDto {
        let records = self
            .filtered_ids
            .iter()
            .filter_map(|id| {
                let record = self.records.iter().find(|r| r.id == *id)?;
                Some(ClipboardRecordDto::from_record(
                    record,
                    self.quick_paste_number(record.id),
                ))
            })
            .collect();

        HistoryStateDto {
            records,
            total_count: self.records.len(),
            favorite_count: self.favorite_count(),
            ordinary_count: self.ordinary_record_count(),
            selected_record_id: self.selected_record_id.map(|id| id.to_string()),
            history_scope: self.history_scope,
            kind_filter: self.kind_filter,
            search_text: self.search_text.clone(),
            is_capture_paused: self.settings.is_capture_paused,
            paste_to_active_application: self.settings.paste_to_active_application,
            action_error_message: self.action_error_message.clone(),
        }
    }

    pub fn to_settings_dto(&self, launch_at_login: bool, app_version: &str) -> SettingsDto {
        SettingsDto {
            launch_at_login,
            paste_to_active_application: self.settings.paste_to_active_application,
            hot_key: HotKeyDto::from(&self.settings.hot_key),
            hot_key_error_message: self.hot_key_error_message.clone(),
            maximum_record_count: self.settings.maximum_record_count,
            maximum_age_days: self.settings.maximum_age_days,
            is_capture_paused: self.settings.is_capture_paused,
            excluded_applications: self
                .settings
                .excluded_applications
                .iter()
                .map(ExcludedApplicationDto::from)
                .collect(),
            total_count: self.records.len(),
            favorite_count: self.favorite_count(),
            ordinary_count: self.ordinary_record_count(),
            app_version: app_version.to_string(),
        }
    }

    // --- Internal Helpers ---

    fn apply_retention_policy(&mut self, now: DateTime<Utc>) {
        let before = self.records.len();
        let retained = self
            .settings
            .retention_policy()
            .apply(std::mem::take(&mut self.records), now);
        self.records = retained;
        if self.records.len() != before {
            self.refresh_filtered_records(None);
            self.mark_dirty();
        }
    }

    fn refresh_filtered_records(&mut self, preferred_selection: Option<Uuid>) {
        let previous_selection = self.selected_record_id;
        let preferred = preferred_selection.or(previous_selection);

        let filtered: Vec<Uuid> = HistorySearch::filter_with_scope(
            &self.records,
            self.history_scope,
            self.kind_filter,
            &self.search_query,
        )
        .into_iter()
        .map(|r| r.id)
        .collect();

        self.filtered_ids = filtered;
        self.rebuild_quick_paste_map();
        self.update_selection(preferred, previous_selection);
    }

    fn rebuild_quick_paste_map(&mut self) {
        self.quick_paste_index_by_id.clear();
        for (idx, id) in self.filtered_ids.iter().take(9).enumerate() {
            self.quick_paste_index_by_id.insert(*id, (idx + 1) as u8);
        }
    }

    fn update_selection(&mut self, preferred: Option<Uuid>, fallback: Option<Uuid>) {
        if let Some(pref) = preferred {
            if self.filtered_ids.contains(&pref) {
                self.selected_record_id = Some(pref);
                return;
            }
        }
        if let Some(fb) = fallback {
            if self.filtered_ids.contains(&fb) {
                self.selected_record_id = Some(fb);
                return;
            }
        }
        self.selected_record_id = self.filtered_ids.first().copied();
    }

    fn mark_dirty(&mut self) {
        self.save_revision = self.save_revision.wrapping_add(1);
    }
}
