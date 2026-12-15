//! The pages of the interface and the order they sit in.

use crate::ui::icons::Icon;

/// One page of the interface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NavTab {
    Home,
    Proxies,
    Setups,
    Profiles,
    Connections,
    Monitoring,
    Routing,
    Logs,
    Settings,
}

impl NavTab {
    pub fn label(self) -> &'static str {
        match self {
            NavTab::Home => "Home",
            NavTab::Proxies => "Proxies",
            NavTab::Setups => "Setups",
            NavTab::Profiles => "Profiles",
            NavTab::Connections => "Connections",
            NavTab::Monitoring => "Monitoring",
            NavTab::Routing => "Routing",
            NavTab::Logs => "Logs",
            NavTab::Settings => "Settings",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            NavTab::Home => Icon::Gauge,
            NavTab::Proxies => Icon::Server,
            NavTab::Setups => Icon::Workflow,
            NavTab::Profiles => Icon::FolderSync,
            NavTab::Connections => Icon::Activity,
            NavTab::Monitoring => Icon::ChartNoAxesCombined,
            NavTab::Routing => Icon::Route,
            NavTab::Logs => Icon::ScrollText,
            NavTab::Settings => Icon::Settings2,
        }
    }

    /// The groups of the rail, in the order they are shown.
    pub fn groups() -> Vec<(&'static str, Vec<NavTab>)> {
        vec![
            (
                "Connect",
                vec![NavTab::Home, NavTab::Proxies, NavTab::Setups],
            ),
            ("Library", vec![NavTab::Profiles]),
            (
                "System",
                vec![
                    NavTab::Connections,
                    NavTab::Monitoring,
                    NavTab::Routing,
                    NavTab::Logs,
                    NavTab::Settings,
                ],
            ),
        ]
    }
}
