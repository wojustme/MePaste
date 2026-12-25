pub mod commands;
pub mod platform;
pub mod state;
pub mod thumbnail_cache;
pub mod tray;

use std::sync::{Arc, OnceLock};

use mepaste_core::{AppVersion, HistoryStore, SettingsStore};
use tauri::{AppHandle, Manager, RunEvent, WindowEvent, Wry};

use crate::platform::{acquire_single_instance, PlatformEvent, PlatformServices};
use crate::state::{AppController, WINDOW_HISTORY, WINDOW_SETTINGS};

/// Returns the compile-time resolved display version (`vX.Y.Z` for official GitHub
/// Release builds, or `dev-<short-sha>` / `dev-unknown` for local builds).
pub fn current_app_version() -> String {
    let git_sha = option_env!("MEPASTE_GIT_SHA").unwrap_or("unknown");
    let release_version = option_env!("MEPASTE_RELEASE_VERSION");
    AppVersion::resolve(git_sha, release_version)
}

pub fn run() {
    // Prevent duplicate MePaste instances on Windows; re-launching signals the
    // running instance to show/focus its History Panel and exits cleanly.
    let _single_instance_guard: Option<crate::platform::SingleInstanceGuard> =
        match acquire_single_instance() {
            Ok(Some(guard)) => Some(guard),
            Ok(None) => return,
            Err(err) => {
                eprintln!("MePaste: single-instance check failed (continuing): {err}");
                None
            }
        };

    // Bridge between the background Win32 message-loop thread and Tauri's AppHandle + AppController.
    let app_slot: Arc<OnceLock<(AppHandle<Wry>, Arc<AppController>)>> = Arc::new(OnceLock::new());
    let callback_slot = Arc::clone(&app_slot);

    let platform = PlatformServices::start(Arc::new(move |event: PlatformEvent| {
        if let Some((app_handle, controller)) = callback_slot.get() {
            let app_clone = app_handle.clone();
            let ctrl_clone = Arc::clone(controller);
            let _ = app_handle.run_on_main_thread(move || {
                ctrl_clone.handle_platform_event(&app_clone, event);
            });
        }
    }))
    .expect("failed to initialize MePaste platform services");

    let controller = Arc::new(AppController::new(
        HistoryStore::with_default_directory(),
        SettingsStore::with_default_directory(),
        platform,
        current_app_version(),
    ));

    let setup_controller = Arc::clone(&controller);
    let setup_slot = Arc::clone(&app_slot);
    let window_event_controller = Arc::clone(&controller);
    let run_controller = Arc::clone(&controller);

    let app = tauri::Builder::default()
        .manage(Arc::clone(&controller))
        .invoke_handler(tauri::generate_handler![
            commands::get_history_state,
            commands::get_record_thumbnail,
            commands::set_search_text,
            commands::set_history_scope,
            commands::set_kind_filter,
            commands::set_selected_record,
            commands::move_selection,
            commands::select_record,
            commands::select_current_record,
            commands::quick_paste,
            commands::toggle_favorite,
            commands::delete_record,
            commands::clear_history,
            commands::hide_history_panel,
            commands::open_settings_window,
            commands::get_settings,
            commands::set_launch_at_login,
            commands::set_paste_to_active_application,
            commands::update_hot_key,
            commands::reset_hot_key,
            commands::set_retention_policy,
            commands::set_capture_paused,
            commands::add_excluded_application,
            commands::remove_excluded_application,
            commands::list_running_applications,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let _ = setup_slot.set((handle.clone(), Arc::clone(&setup_controller)));

            let tray_handles = tray::install_tray(&handle, Arc::clone(&setup_controller))?;
            setup_controller.attach_tray(tray_handles);
            Ok(())
        })
        .on_window_event(move |window, event| {
            let label = window.label();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    // Keep tray resident alive: hide windows instead of destroying/quitting.
                    api.prevent_close();
                    if label == WINDOW_HISTORY {
                        let _ = window_event_controller
                            .dismiss_history_panel(window.app_handle(), false);
                    } else if label == WINDOW_SETTINGS {
                        let _ = window.hide();
                    }
                }
                WindowEvent::Focused(false) if label == WINDOW_HISTORY => {
                    window_event_controller.handle_history_blur(window.app_handle());
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building MePaste Tauri application");

    app.run(move |_app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            // Only actually exit when explicitly requested via tray Quit (code.is_some());
            // closing/hiding windows must keep the tray app running in the background.
            if code.is_none() {
                api.prevent_exit();
            } else {
                run_controller.shutdown_and_flush();
            }
        }
        RunEvent::Exit => {
            run_controller.shutdown_and_flush();
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_current_app_version_format() {
        let ver = current_app_version();
        assert!(!ver.is_empty());
        if option_env!("MEPASTE_RELEASE_VERSION").is_none() {
            assert!(
                ver.starts_with("dev-"),
                "expected local build version to start with dev-, got {ver}"
            );
        }
    }

    #[test]
    fn test_ico_asset_is_valid_multi_resolution_icon() {
        let ico_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("icons")
            .join("icon.ico");
        let bytes = std::fs::read(&ico_path).expect("icons/icon.ico must exist");
        assert!(bytes.len() > 22, "icon.ico too small");
        let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
        let icon_type = u16::from_le_bytes([bytes[2], bytes[3]]);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]);
        assert_eq!(reserved, 0);
        assert_eq!(icon_type, 1);
        assert!(count >= 4, "expected multi-resolution ICO, found {count} entries");
    }
}
