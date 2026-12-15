//! Renders the interface to PNG files, so a change can be compared with
//! the previous one.
//!
//! Usage: cargo run -p lumina-gui --features screenshots --bin lumina-shots -- [folder]

use gpui::{px, size, AppContext, HeadlessAppContext};
use lumina_core::models::BootstrapState;
use lumina_gui::app::api::ApiClient;
use lumina_gui::app::nav::NavTab;
use lumina_gui::LuminaApp;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

fn main() -> anyhow::Result<()> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/lumina-shots".to_string());
    std::fs::create_dir_all(&folder)?;

    let text_system = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("Inter"));
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();

    // The service is read directly, so the drawing does not depend on the
    // tasks of the interface.
    let client = ApiClient::new("http://127.0.0.1:17420");
    let bootstrap = match client.command::<BootstrapState>("get_bootstrap_state", json!({})) {
        Ok(state) => Some(state),
        Err(error) => {
            eprintln!("the service could not be read: {}", error.message);
            None
        }
    };

    let store_cell: Rc<RefCell<Option<gpui::Entity<lumina_gui::app::store::Store>>>> =
        Rc::new(RefCell::new(None));
    let holder = store_cell.clone();

    let width: f32 = std::env::var("LUMINA_SHOTS_WIDTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1280.0);
    let height: f32 = std::env::var("LUMINA_SHOTS_HEIGHT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(757.0);
    let window = cx.open_window(size(px(width), px(height)), move |_window, cx| {
        let app = cx.new(LuminaApp::empty);
        *holder.borrow_mut() = Some(app.read(cx).store.clone());
        app
    })?;

    let store = store_cell
        .borrow()
        .clone()
        .expect("the interface did not open");

    store.update(&mut cx, |store, _cx| {
        if let Some(bootstrap) = bootstrap.clone() {
            store.reachable = true;
            store.loading = false;
            store.apply_bootstrap(bootstrap);
        }
    });

    // The live connections are not part of the state the service hands out,
    // so they are asked for on their own.
    let connections = client
        .command::<lumina_core::models::ActiveConnectionsSnapshot>("get_connections", json!({}));
    if let Ok(connections) = connections {
        store.update(&mut cx, |store, _cx| {
            store.connections = Some(connections);
        });
    }
    cx.update_window(window.clone().into(), |_, window, _| window.refresh())
        .ok();
    cx.run_until_parked();

    let pages = [
        ("home", NavTab::Home),
        ("proxies", NavTab::Proxies),
        ("setups", NavTab::Setups),
        ("profiles", NavTab::Profiles),
        ("connections", NavTab::Connections),
        ("monitoring", NavTab::Monitoring),
        ("routing", NavTab::Routing),
        ("logs", NavTab::Logs),
        ("settings", NavTab::Settings),
    ];

    for (name, tab) in pages {
        store.update(&mut cx, |store, cx| store.set_tab(tab, cx));
        cx.update_window(window.clone().into(), |_, window, _| window.refresh())
            .ok();
        cx.run_until_parked();
        let image = cx.capture_screenshot(window.clone().into())?;
        let path = format!("{}/{}.png", folder, name);
        image.save(&path)?;
        println!("wrote {}", path);
    }

    // Extra Setups visual states: zoomed out 60%, each inspector type, and auto-layout
    store.update(&mut cx, |store, cx| store.set_tab(NavTab::Setups, cx));
    let capture = |cx: &mut HeadlessAppContext, filename: &str| -> anyhow::Result<()> {
        cx.update_window(window.clone().into(), |_, window, _| window.refresh())
            .ok();
        cx.run_until_parked();
        let image = cx.capture_screenshot(window.clone().into())?;
        let path = format!("{}/{}.png", folder, filename);
        image.save(&path)?;
        println!("wrote {}", path);
        Ok(())
    };

    lumina_gui::pages::setups::set_zoom_for_test(0.60);
    capture(&mut cx, "setups-zoom60")?;

    lumina_gui::pages::setups::set_zoom_for_test(1.0);
    let node_picks: Vec<(String, String)> = store
        .read_with(&cx, |s, _| {
            let mut out = Vec::new();
            if let Some(bs) = &s.bootstrap {
                for (tag, pred) in [
                    (
                        "setups-node-setup",
                        (|d: &lumina_core::graph::GraphNodeData| {
                            matches!(d, lumina_core::graph::GraphNodeData::Setup { .. })
                        }) as fn(&lumina_core::graph::GraphNodeData) -> bool,
                    ),
                    ("setups-node-router", |d| {
                        matches!(d, lumina_core::graph::GraphNodeData::Router { .. })
                    }),
                    ("setups-node-group", |d| {
                        matches!(d, lumina_core::graph::GraphNodeData::Group { .. })
                    }),
                    ("setups-node-profile", |d| {
                        matches!(d, lumina_core::graph::GraphNodeData::Subscription { .. })
                    }),
                ] {
                    if let Some(n) = bs.graph.nodes.iter().find(|n| pred(&n.data)) {
                        out.push((tag.to_string(), n.id.clone()));
                    }
                }
            }
            out
        });

    for (tag, nid) in node_picks {
        lumina_gui::pages::setups::select_node_for_test(Some(nid));
        capture(&mut cx, &tag)?;
    }

    lumina_gui::pages::setups::select_node_for_test(None);
    store.update(&mut cx, |s, cx| {
        if let Some(bs) = &mut s.bootstrap {
            bs.graph = lumina_gui::pages::setups::run_auto_layout(&bs.graph);
        }
        cx.notify();
    });
    capture(&mut cx, "setups-autolayout")?;

    Ok(())
}
