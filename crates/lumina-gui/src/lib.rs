//! Lumina, the native client of the luminad proxy service.

pub mod app;
pub mod pages;
pub mod theme;
pub mod ui;

use gpui::prelude::*;
use gpui::{Context, Entity, Render, Window};

use app::store::Store;

/// The root of the interface.
pub struct LuminaApp {
    pub store: Entity<Store>,
    /// Keeps the eye on the state. Without it the interface would stop
    /// following the service.
    _observer: gpui::Subscription,
}

impl LuminaApp {
    /// Builds the interface and reads the service.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = cx.new(Store::new);
        store.update(cx, |store, cx| {
            store.load(cx);
            store.start_events(cx);
            store.start_desktop(cx);
        });

        // The interface follows the state: every change of the service is
        // drawn again.
        let observer = cx.observe(&store, |_, store, cx| {
            crate::app::tray::follow(&store, cx);
            cx.notify();
        });

        // The tray speaks to the interface.
        if let Some(actions) = crate::app::tray::spawn() {
            let this = cx.entity();
            cx.spawn(async move |_this, cx| loop {
                while let Ok(action) = actions.try_recv() {
                    this.update(cx, |app, cx| {
                        crate::app::tray::answer(app, action, cx);
                    });
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
            })
            .detach();
        }

        Self {
            store,
            _observer: observer,
        }
    }

    /// Builds the interface without reading the service. The caller fills
    /// the state itself, which is what the screenshot tool does.
    pub fn empty(cx: &mut Context<Self>) -> Self {
        let store = cx.new(Store::new);
        let observer = cx.observe(&store, |_, store, cx| {
            crate::app::tray::follow(&store, cx);
            cx.notify();
        });
        Self {
            store,
            _observer: observer,
        }
    }
}

impl Render for LuminaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::kit::reset_ids();
        // Another launch of the client asks for the window to come forward.
        if self
            .store
            .read(cx)
            .show_requested
            .swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            window.activate_window();
        }
        app::shell::render(&self.store, window, cx)
    }
}
