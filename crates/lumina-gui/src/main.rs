//! Lumina, the native client of the luminad proxy service.

use gpui::prelude::*;
use gpui::{px, size, App, Bounds, WindowBounds, WindowOptions};
use gpui_platform::application;

use lumina_gui::app::desktop::{link_from_args, SingleInstance};
use lumina_gui::LuminaApp;

fn main() {
    lumina_gui::app::logging::init();

    let args: Vec<String> = std::env::args().skip(1).collect();

    // One client at a time: a second launch hands its message over to the
    // client that is already running, instead of opening a second window.
    if let Some(link) = link_from_args(&args) {
        if SingleInstance::handover(&format!("link:{link}")) {
            return;
        }
    } else if SingleInstance::handover("show") {
        return;
    }

    application().run(|cx: &mut App| {
        log::info!("the client draws on {}", cx.compositor_name());

        let bounds = Bounds::centered(None, size(px(1040.), px(720.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // The name of the desktop entry of Lumina. Without it the
                // window cannot be brought forward, and the machine shows a
                // mark of its own for it.
                app_id: Some("lumina".to_string()),
                ..Default::default()
            },
            |window, cx| {
                // Closing the window leaves the client in the tray of the
                // machine, where the mark of Lumina waits.
                window.on_window_should_close(cx, |window, _cx| {
                    window.minimize_window();
                    false
                });
                cx.new(LuminaApp::new)
            },
        );

        // The window is opened by the framework, so its failure is only known
        // once the work has run.
        cx.spawn(async move |_cx| match window.await {
            Ok(_) => log::info!("the window is open"),
            Err(error) => log::error!("the window did not open: {error:#}"),
        })
        .detach();

        cx.activate(true);
    });
}
