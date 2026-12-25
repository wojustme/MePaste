//! System tray icon & dynamic menu matching macOS `MePasteApp.swift`.

use std::sync::Arc;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

use crate::state::AppController;

pub const MENU_SHOW_HISTORY: &str = "tray_show_history";
pub const MENU_RECORD_COUNT: &str = "tray_record_count";
pub const MENU_TOGGLE_PAUSE: &str = "tray_toggle_pause";
pub const MENU_LAUNCH_AT_LOGIN: &str = "tray_launch_at_login";
pub const MENU_OPEN_SETTINGS: &str = "tray_open_settings";
pub const MENU_VERSION: &str = "tray_version";
pub const MENU_QUIT: &str = "tray_quit";

pub struct TrayHandles {
    tray_icon: TrayIcon<Wry>,
    show_history_item: MenuItem<Wry>,
    record_count_item: MenuItem<Wry>,
    pause_item: MenuItem<Wry>,
    launch_at_login_item: CheckMenuItem<Wry>,
}

impl TrayHandles {
    pub fn update(
        &self,
        hot_key_display: &str,
        total_count: usize,
        favorite_count: usize,
        is_capture_paused: bool,
        launch_at_login: bool,
    ) {
        let _ = self
            .show_history_item
            .set_text(format!("显示剪贴板历史  {hot_key_display}"));
        let _ = self
            .record_count_item
            .set_text(format!("已保存 {total_count} 条记录 · {favorite_count} 条收藏"));
        let _ = self.pause_item.set_text(if is_capture_paused {
            "恢复记录剪贴板"
        } else {
            "暂停记录剪贴板"
        });
        let _ = self.launch_at_login_item.set_checked(launch_at_login);
        let _ = self.tray_icon.set_tooltip(Some(if is_capture_paused {
            "MePaste · 已暂停记录"
        } else {
            "MePaste"
        }));
    }
}

pub fn install_tray(
    app: &AppHandle<Wry>,
    controller: Arc<AppController>,
) -> tauri::Result<TrayHandles> {
    let settings = controller.get_settings();

    let show_history_item = MenuItem::with_id(
        app,
        MENU_SHOW_HISTORY,
        format!("显示剪贴板历史  {}", settings.hot_key.display_name),
        true,
        None::<&str>,
    )?;
    let record_count_item = MenuItem::with_id(
        app,
        MENU_RECORD_COUNT,
        format!(
            "已保存 {} 条记录 · {} 条收藏",
            settings.total_count, settings.favorite_count
        ),
        false,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let pause_item = MenuItem::with_id(
        app,
        MENU_TOGGLE_PAUSE,
        if settings.is_capture_paused {
            "恢复记录剪贴板"
        } else {
            "暂停记录剪贴板"
        },
        true,
        None::<&str>,
    )?;
    let launch_at_login_item = CheckMenuItem::with_id(
        app,
        MENU_LAUNCH_AT_LOGIN,
        "登录时自动启动",
        true,
        settings.launch_at_login,
        None::<&str>,
    )?;
    let settings_item = MenuItem::with_id(app, MENU_OPEN_SETTINGS, "设置…", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let version_item = MenuItem::with_id(
        app,
        MENU_VERSION,
        format!("版本 {}", settings.app_version),
        false,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "退出 MePaste", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_history_item,
            &record_count_item,
            &sep1,
            &pause_item,
            &launch_at_login_item,
            &settings_item,
            &sep2,
            &version_item,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("mepaste-tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(if settings.is_capture_paused {
            "MePaste · 已暂停记录"
        } else {
            "MePaste"
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    let menu_controller = Arc::clone(&controller);
    let click_controller = Arc::clone(&controller);

    let tray_icon = builder
        .on_menu_event(move |app_handle, event| match event.id.as_ref() {
            MENU_SHOW_HISTORY => {
                menu_controller.toggle_history_panel(app_handle);
            }
            MENU_TOGGLE_PAUSE => {
                let paused = !menu_controller.get_settings().is_capture_paused;
                let _ = menu_controller.set_capture_paused(app_handle, paused);
            }
            MENU_LAUNCH_AT_LOGIN => {
                let next = !menu_controller.get_settings().launch_at_login;
                let _ = menu_controller.set_launch_at_login(app_handle, next);
            }
            MENU_OPEN_SETTINGS => {
                let _ = menu_controller.open_settings_window(app_handle);
            }
            MENU_QUIT => {
                menu_controller.shutdown_and_flush();
                app_handle.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                click_controller.toggle_history_panel(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(TrayHandles {
        tray_icon,
        show_history_item,
        record_count_item,
        pause_item,
        launch_at_login_item,
    })
}
