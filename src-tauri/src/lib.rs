use lumina_core::models::{AppAutostartStatus, ServiceStatus};
use lumina_core::service;
use lumina_core::storage::Storage;
use serde::Deserialize;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TraySetupEntry {
    id: String,
    name: String,
    connected: bool,
    is_default: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TraySnapshot {
    connected: bool,
    reachable: bool,
    active_label: String,
    setups: Vec<TraySetupEntry>,
}

fn truncate_tray_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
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
    if let Some(item) = menu.state_item.lock().ok().and_then(|item| item.clone()) {
        let _ = item.set_text(if connected { "Connected" } else { "Disconnected" });
    }
}

#[tauri::command]
fn update_tray_menu(app: AppHandle, snapshot: TraySnapshot) -> Result<(), String> {
    let connected = snapshot.connected && snapshot.reachable;
    let icon = if connected {
        TRAY_ACTIVE.clone()
    } else {
        TRAY_INACTIVE.clone()
    };
    let tooltip = if !snapshot.reachable {
        "Lumina — service offline".to_string()
    } else if connected {
        let lbl = truncate_tray_text(&snapshot.active_label, 40);
        if lbl.is_empty() {
            "Lumina — connected".to_string()
        } else {
            format!("Lumina — {lbl}")
        }
    } else {
        "Lumina — disconnected".to_string()
    };

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(icon));
        let _ = tray.set_tooltip(Some(tooltip));

        let status_text = if !snapshot.reachable {
            "Service offline".to_string()
        } else if connected {
            let lbl = truncate_tray_text(&snapshot.active_label, 34);
            if lbl.is_empty() {
                "Connected".to_string()
            } else {
                format!("Connected — {lbl}")
            }
        } else {
            "Disconnected".to_string()
        };

        let state_item = MenuItem::with_id(&app, "state", status_text, false, None::<&str>)
            .map_err(|e| e.to_string())?;
        let toggle_item = MenuItem::with_id(
            &app,
            "toggle-connect",
            if connected { "Disconnect" } else { "Connect" },
            snapshot.reachable,
            None::<&str>,
        )
        .map_err(|e| e.to_string())?;
        let sep1 = PredefinedMenuItem::separator(&app).map_err(|e| e.to_string())?;
        let sep2 = PredefinedMenuItem::separator(&app).map_err(|e| e.to_string())?;
        let show_item = MenuItem::with_id(&app, "show", "Show Lumina", true, None::<&str>)
            .map_err(|e| e.to_string())?;
        let quit_item = MenuItem::with_id(&app, "quit", "Quit Lumina UI", true, None::<&str>)
            .map_err(|e| e.to_string())?;

        let mut setup_items: Vec<MenuItem<tauri::Wry>> = Vec::new();
        for s in snapshot.setups.iter().take(10) {
            let state_tag = if s.connected { "[On]" } else { "[Off]" };
            let default_tag = if s.is_default { " (default)" } else { "" };
            let name = truncate_tray_text(&s.name, 26);
            let label = format!("{state_tag} {name}{default_tag}");
            let item = MenuItem::with_id(
                &app,
                format!("setup:{}", s.id),
                label,
                snapshot.reachable,
                None::<&str>,
            )
            .map_err(|e| e.to_string())?;
            setup_items.push(item);
        }

        let mut refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
            vec![&state_item, &toggle_item, &sep1];
        for item in &setup_items {
            refs.push(item);
        }
        if !setup_items.is_empty() {
            refs.push(&sep2);
        }
        refs.push(&show_item);
        refs.push(&quit_item);

        let menu = Menu::with_items(&app, &refs).map_err(|e| e.to_string())?;
        tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;

        let tray_state = app.state::<TrayMenu>();
        if let Ok(mut guard) = tray_state.state_item.lock() {
            *guard = Some(state_item);
        };
    }

    Ok(())
}

fn should_minimize_to_tray() -> bool {
    Storage::new(service::default_data_dir())
        .map(|s| s.load_settings().minimize_to_tray)
        .unwrap_or(true)
}

fn should_disable_hardware_acceleration() -> bool {
    Storage::new(service::default_data_dir())
        .map(|s| s.load_settings().disable_hardware_acceleration)
        .unwrap_or(false)
}

fn apply_hardware_acceleration_setting() {
    if !should_disable_hardware_acceleration() {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        }
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    #[cfg(target_os = "windows")]
    {
        let existing = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
        if !existing.contains("--disable-gpu") {
            let next = if existing.trim().is_empty() {
                "--disable-gpu --disable-gpu-compositing".to_string()
            } else {
                format!("{existing} --disable-gpu --disable-gpu-compositing")
            };
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", next);
        }
    }
}

#[tauri::command]
fn restart_app(app: AppHandle) {
    app.restart();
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

fn extract_deep_link(args: &[String]) -> Option<String> {
    args.iter()
        .find(|a| a.starts_with("lumina://") || a.starts_with("sing-box://"))
        .cloned()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    apply_hardware_acceleration_setting();
    tauri::Builder::default()
        // Keep a single client: a second launch hands over to the running one
        // and brings its window forward instead of opening a new one.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let start_hidden = argv.iter().any(|arg| arg == "--minimized");
            if let Some(uri) = extract_deep_link(&argv) {
                let _ = app.emit("lumina-deep-link", serde_json::json!({ "uri": uri }));
            }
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
            let args: Vec<String> = std::env::args().collect();
            let start_hidden = args.iter().any(|arg| arg == "--minimized");
            if let Some(uri) = extract_deep_link(&args) {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    let _ = app_handle.emit("lumina-deep-link", serde_json::json!({ "uri": uri }));
                });
            }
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
                .on_menu_event(|app_handle, event| {
                    let id = event.id.as_ref();
                    if id == "show" {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    } else if id == "quit" {
                        app_handle.exit(0);
                    } else if id == "toggle-connect" {
                        let _ = app_handle.emit(
                            "lumina-tray-action",
                            serde_json::json!({ "action": "toggleConnect" }),
                        );
                    } else if let Some(setup_id) = id.strip_prefix("setup:") {
                        let _ = app_handle.emit(
                            "lumina-tray-action",
                            serde_json::json!({
                                "action": "toggleSetup",
                                "setupId": setup_id,
                            }),
                        );
                    }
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
            update_tray_menu,
            restart_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while building Lumina UI");
}
