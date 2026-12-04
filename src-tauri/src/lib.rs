use lumina_core::models::{AppAutostartStatus, ServiceStatus};
use lumina_core::service;
use lumina_core::storage::Storage;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};

fn should_minimize_to_tray() -> bool {
    Storage::new(service::default_data_dir())
        .map(|s| s.load_settings().minimize_to_tray)
        .unwrap_or(true)
}

#[tauri::command]
fn get_local_service_status() -> ServiceStatus {
    service::service_status()
}

#[tauri::command]
fn start_local_service() -> Result<ServiceStatus, String> {
    service::start_service()?;
    Ok(service::service_status())
}

#[tauri::command]
fn stop_local_service() -> Result<ServiceStatus, String> {
    service::stop_service()?;
    Ok(service::service_status())
}

#[tauri::command]
fn restart_local_service() -> Result<ServiceStatus, String> {
    service::restart_service()?;
    Ok(service::service_status())
}

#[tauri::command]
fn set_local_boot_enabled(enabled: bool) -> Result<ServiceStatus, String> {
    if enabled {
        service::enable_on_boot()?;
    } else {
        service::disable_on_boot()?;
    }
    Ok(service::service_status())
}

#[tauri::command]
fn get_app_autostart_status() -> AppAutostartStatus {
    service::app_autostart_status()
}

#[tauri::command]
fn set_app_autostart_enabled(enabled: bool) -> Result<AppAutostartStatus, String> {
    if enabled {
        service::enable_app_autostart()?;
    } else {
        service::disable_app_autostart()?;
    }
    Ok(service::app_autostart_status())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Keep a single client: a second launch hands over to the running one
        // and brings its window forward instead of opening a new one.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let start_hidden = argv.iter().any(|arg| arg == "--minimized");
            if start_hidden {
                return;
            }
            eprintln!("lumina: another instance is already running, showing this window");
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // The window starts hidden so a session autostart never flashes it
            // on screen; a normal launch brings it up right away.
            let start_hidden = std::env::args().any(|arg| arg == "--minimized");
            if let Some(win) = app.get_webview_window("main") {
                if !start_hidden {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }

            let show_item = MenuItem::with_id(app, "show", "Show Lumina", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Lumina UI", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Lumina")
                .on_menu_event(|app_handle, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                    "quit" => {
                        app_handle.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app_handle = tray.app_handle();
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            let _ = tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if should_minimize_to_tray() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_local_service_status,
            start_local_service,
            stop_local_service,
            restart_local_service,
            set_local_boot_enabled,
            get_app_autostart_status,
            set_app_autostart_enabled,
        ])
        .run(tauri::generate_context!())
        .expect("error while building Lumina UI");
}
