//! Tauri v2 IPC commands matching the `mepaste-core` and frontend contract.

use std::sync::Arc;

use mepaste_core::ipc::{
    HistoryStateDto, RunningApplicationDto, SelectRecordResultDto, SettingsDto,
};
use mepaste_core::{ClipboardKind, HistoryScope};
use tauri::{AppHandle, State, Wry};

use crate::state::AppController;

// --- History Commands ---

#[tauri::command]
pub fn get_history_state(controller: State<'_, Arc<AppController>>) -> HistoryStateDto {
    controller.get_history_state()
}

#[tauri::command]
pub fn get_record_thumbnail(
    controller: State<'_, Arc<AppController>>,
    id: String,
) -> Option<String> {
    controller.get_record_thumbnail(&id)
}

#[tauri::command]
pub fn set_search_text(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    text: String,
) -> HistoryStateDto {
    controller.set_search_text(&app, text)
}

#[tauri::command]
pub fn set_history_scope(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    scope: HistoryScope,
) -> HistoryStateDto {
    controller.set_history_scope(&app, scope)
}

#[tauri::command]
pub fn set_kind_filter(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    kind: Option<ClipboardKind>,
) -> HistoryStateDto {
    controller.set_kind_filter(&app, kind)
}

#[tauri::command]
pub fn set_selected_record(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    id: Option<String>,
) -> HistoryStateDto {
    controller.set_selected_record(&app, id)
}

#[tauri::command]
pub fn move_selection(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    offset: isize,
) -> HistoryStateDto {
    controller.move_selection(&app, offset)
}

#[tauri::command]
pub fn select_record(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    id: String,
    as_plain_text: bool,
    copy_only: bool,
) -> SelectRecordResultDto {
    controller.inner().select_record(&app, &id, as_plain_text, copy_only)
}

#[tauri::command]
pub fn select_current_record(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    as_plain_text: bool,
) -> SelectRecordResultDto {
    controller.inner().select_current_record(&app, as_plain_text)
}

#[tauri::command]
pub fn quick_paste(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    number: u8,
    as_plain_text: bool,
) -> SelectRecordResultDto {
    controller.inner().quick_paste(&app, number, as_plain_text)
}

#[tauri::command]
pub fn toggle_favorite(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    id: String,
) -> HistoryStateDto {
    controller.inner().toggle_favorite(&app, &id)
}

#[tauri::command]
pub fn delete_record(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    id: String,
) -> HistoryStateDto {
    controller.inner().delete_record(&app, &id)
}

#[tauri::command]
pub fn clear_history(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    include_favorites: bool,
) -> HistoryStateDto {
    controller.inner().clear_history(&app, include_favorites)
}

#[tauri::command]
pub fn hide_history_panel(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
) -> Result<(), String> {
    let _ = controller.dismiss_history_panel(&app, true);
    Ok(())
}

#[tauri::command]
pub fn open_settings_window(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
) -> Result<(), String> {
    controller.open_settings_window(&app)
}

// --- Settings Commands ---

#[tauri::command]
pub fn get_settings(controller: State<'_, Arc<AppController>>) -> SettingsDto {
    controller.get_settings()
}

#[tauri::command]
pub fn set_launch_at_login(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    enabled: bool,
) -> Result<SettingsDto, String> {
    controller.set_launch_at_login(&app, enabled)
}

#[tauri::command]
pub fn set_paste_to_active_application(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    enabled: bool,
) -> SettingsDto {
    controller.set_paste_to_active_application(&app, enabled)
}

#[tauri::command]
pub fn update_hot_key(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    key_code: u32,
    modifiers: u32,
    key: Option<String>,
) -> SettingsDto {
    controller.update_hot_key(&app, key_code, modifiers, key)
}

#[tauri::command]
pub fn reset_hot_key(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
) -> SettingsDto {
    controller.reset_hot_key(&app)
}

#[tauri::command]
pub fn set_retention_policy(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    maximum_record_count: usize,
    maximum_age_days: u32,
) -> SettingsDto {
    controller
        .inner()
        .set_retention_policy(&app, maximum_record_count, maximum_age_days)
}

#[tauri::command]
pub fn set_capture_paused(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    paused: bool,
) -> SettingsDto {
    controller.set_capture_paused(&app, paused)
}

#[tauri::command]
pub fn add_excluded_application(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    identifier: String,
    name: String,
) -> SettingsDto {
    controller.add_excluded_application(&app, identifier, name)
}

#[tauri::command]
pub fn remove_excluded_application(
    app: AppHandle<Wry>,
    controller: State<'_, Arc<AppController>>,
    identifier: String,
) -> SettingsDto {
    controller.remove_excluded_application(&app, &identifier)
}

#[tauri::command]
pub fn list_running_applications(
    controller: State<'_, Arc<AppController>>,
) -> Vec<RunningApplicationDto> {
    controller.list_running_applications()
}
