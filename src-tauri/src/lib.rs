mod commands;
mod config_gen;
mod core_manager;
mod latency;
mod models;
mod parser;
mod storage;
mod system_proxy;
mod warp;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, RunEvent, WindowEvent};
use tokio::sync::Mutex;

use commands::{
    add_profile_from_content, add_profile_from_url, cancel_speed_test, clear_logs, connect,
    connect_internal, delete_profile, disconnect, download_core, export_active_singbox_config,
    get_active_auto_node, get_bootstrap_state, get_core_info, register_warp_account,
    save_route_rules, save_settings, select_proxy_node, set_active_profile, start_speed_test,
    test_all_latencies, test_node_latency, test_node_speed, update_profile_meta,
    update_profile_subscription, AppState,
};
use core_manager::{stop_core, CoreState};
use models::ConnectionStatus;
use storage::Storage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to resolve app_data_dir");
            let storage = Arc::new(Storage::new(app_data_dir).expect("Failed to init storage"));

            let mut profiles = storage.load_profiles();
            for p in &mut profiles {
                for n in &mut p.nodes {
                    if n.country_code.is_none() {
                        n.country_code = parser::detect_country_code(&n.name);
                    }
                }
            }
            let mut persisted_state = storage.load_state();
            if persisted_state.active_profile_id.is_none() {
                persisted_state.active_profile_id = profiles.first().map(|p| p.id.clone());
            }
            let settings = storage.load_settings();
            let rules = storage.load_rules();

            let app_state = AppState {
                storage,
                core: Arc::new(Mutex::new(CoreState::default())),
                profiles: Arc::new(Mutex::new(profiles)),
                active_profile_id: Arc::new(Mutex::new(persisted_state.active_profile_id)),
                settings: Arc::new(Mutex::new(settings)),
                rules: Arc::new(Mutex::new(rules)),
                speed_test_cancel: Arc::new(AtomicBool::new(false)),
                speed_test_running: Arc::new(AtomicBool::new(false)),
            };
            app.manage(app_state);

            // System tray setup
            let show_item = MenuItem::with_id(app, "show", "Show Lumina", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "toggle", "Connect / Disconnect", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Lumina", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &toggle_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Lumina")
                .on_menu_event(|app_handle, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "toggle" => {
                        let handle = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<AppState>();
                            let is_connected = {
                                let guard = state.core.lock().await;
                                guard.connection.status == ConnectionStatus::Connected
                            };
                            if is_connected {
                                let _ = stop_core(&state.core, &handle, true).await;
                            } else {
                                let _ = connect_internal(&state, &handle).await;
                            }
                        });
                    }
                    "quit" => {
                        let handle = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<AppState>();
                            let _ = stop_core(&state.core, &handle, true).await;
                            handle.exit(0);
                        });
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
                let state = window.state::<AppState>();
                let minimize = tauri::async_runtime::block_on(async {
                    state.settings.lock().await.minimize_to_tray
                });
                if minimize {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_state,
            add_profile_from_content,
            add_profile_from_url,
            update_profile_subscription,
            update_profile_meta,
            delete_profile,
            set_active_profile,
            select_proxy_node,
            test_node_latency,
            test_all_latencies,
            test_node_speed,
            start_speed_test,
            cancel_speed_test,
            get_active_auto_node,
            connect,
            disconnect,
            save_settings,
            save_route_rules,
            clear_logs,
            get_core_info,
            download_core,
            export_active_singbox_config,
            register_warp_account,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Lumina application");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            tauri::async_runtime::block_on(async {
                let _ = stop_core(&state.core, app_handle, true).await;
            });
        }
    });
}
