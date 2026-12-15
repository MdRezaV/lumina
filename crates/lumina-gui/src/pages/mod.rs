//! The pages of the interface.

use gpui::{App, Div, Entity, Window};

use crate::app::nav::NavTab;
use crate::app::store::Store;
use crate::theme::Theme;

pub mod connections;
pub mod home;
pub mod logs;
pub mod monitoring;
pub mod profiles;
pub mod proxies;
pub mod routing;
pub mod settings;
pub mod setups;
pub mod setups_inspector;

/// Draws the page that is open.
pub fn render(store: &Entity<Store>, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let tab = store.read(cx).tab;
    match tab {
        NavTab::Home => home::render(store, theme, window, cx),
        NavTab::Proxies => proxies::render(store, theme, window, cx),
        NavTab::Setups => setups::render(store, theme, window, cx),
        NavTab::Profiles => profiles::render(store, theme, window, cx),
        NavTab::Connections => connections::render(store, theme, window, cx),
        NavTab::Monitoring => monitoring::render(store, theme, window, cx),
        NavTab::Routing => routing::render(store, theme, window, cx),
        NavTab::Logs => logs::render(store, theme, window, cx),
        NavTab::Settings => settings::render(store, theme, window, cx),
    }
}
