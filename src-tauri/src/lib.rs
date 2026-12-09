use lumina_core::models::{AppAutostartStatus, ServiceStatus};
use lumina_core::service;
use lumina_core::storage::Storage;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

/// The tray icon of the running app.
const TRAY_ID: &str = "lumina-tray";

/// The mark of Lumina, in full colour: the tunnel is up.
#[cfg(not(target_os = "macos"))]
static TRAY_ACTIVE: tauri::image::Image<'static> =
    tauri::include_image!("icons/tray-active-32.png");
/// The same mark, turned grey: nothing is running.
#[cfg(not(target_os = "macos"))]
static TRAY_INACTIVE: tauri::image::Image<'static> =
    tauri::include_image!("icons/tray-inactive-32.png");
/// The menu bar of a Mac is drawn twice as big, so the mark is kept larger
/// there.
#[cfg(target_os = "macos")]
static TRAY_ACTIVE: tauri::image::Image<'static> =
    tauri::include_image!("icons/tray-active-64.png");
#[cfg(target_os = "macos")]
static TRAY_INACTIVE: tauri::image::Image<'static> =
    tauri::include_image!("icons/tray-inactive-64.png");

/// The menu of the tray, kept so the state of the tunnel can be written
/// into it.
#[derive(Default)]
struct TrayMenu {
    state_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

/// Puts the tray icon in the state of the tunnel: the mark in colour while
/// the proxy is up, the grey one while it is down.
#[tauri::command]
fn set_tray_state(app: AppHandle, status: String, reachable: bool) {
    let connected = status == "connected" && reachable;
    let (icon, tooltip) = if connected {
        (TRAY_ACTIVE.clone(), "Lumina — connected")
    } else {
        (TRAY_INACTIVE.clone(), "Lumina — disconnected")
    };
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(icon));
        let _ = tray.set_tooltip(Some(tooltip));
    }
    let menu = app.state::<TrayMenu>();
    if let Some(item) = menu.state_item.lock().ok().and_then(|item| item.clone())
    {
        let _ = item.set_text(if connected { "Connected" } else { "Disconnected" });
    }
}

fn should_minimize_to_tray() -> bool {
    Storage::new(service::default_data_dir())
        .map(|s| s.load_settings().minimize_to_tray)
        .unwrap_or(true)
}

#[tauri::command]
async fn get_local_service_status() -> ServiceStatus {
    tauri::async_runtime::spawn_blocking(service::service_status)
        .await
        .unwrap_or_else(|_| service::service_status())
}

#[tauri::command]
async fn start_local_service() -> Result<ServiceStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        service::start_service()?;
        Ok(service::service_status())
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn stop_local_service() -> Result<ServiceStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        service::stop_service()?;
        Ok(service::service_status())
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn restart_local_service() -> Result<ServiceStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        service::restart_service()?;
        Ok(service::service_status())
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn set_local_boot_enabled(enabled: bool) -> Result<ServiceStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if enabled {
            service::enable_on_boot()?;
        } else {
            service::disable_on_boot()?;
        }
        Ok(service::service_status())
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn get_app_autostart_status() -> AppAutostartStatus {
    tauri::async_runtime::spawn_blocking(service::app_autostart_status)
        .await
        .unwrap_or_else(|_| service::app_autostart_status())
}

#[tauri::command]
async fn set_app_autostart_enabled(enabled: bool) -> Result<AppAutostartStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if enabled {
            service::enable_app_autostart()?;
        } else {
            service::disable_app_autostart()?;
        }
        Ok(service::app_autostart_status())
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))?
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
            // The line that says whether the tunnel is up. It is kept so it
            // can be written to when the state changes.
            let state_item =
                MenuItem::with_id(app, "state", "Disconnected", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Lumina UI", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&state_item, &show_item, &quit_item])?;
            app.manage(TrayMenu {
                state_item: Mutex::new(Some(state_item)),
            });

            let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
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

            // Until the interface says otherwise, the tunnel counts as down.
            if let Some(tray) = app.tray_by_id(TRAY_ID) {
                let _ = tray.set_icon(Some(TRAY_INACTIVE.clone()));
            }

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
            set_tray_state,
        ])
        .run(tauri::generate_context!())
        .expect("error while building Lumina UI");
}
