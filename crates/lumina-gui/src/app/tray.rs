//! The tray of the client.
//!
//! The mark of Lumina sits in the tray of the desktop, and carries the
//! state of the tunnel: the mark in colour while the proxy is up, the grey
//! one while it is down. The menu holds the tunnel itself and the setups of
//! the machine.
//!
//! The toolkit the tray is drawn with wants a loop of its own, and the
//! interface has one already, so the tray lives on a thread of its own.

use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use lumina_core::models::ConnectionStatus;
use serde_json::json;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::TrayIconBuilder;

use crate::app::store::Store;
use crate::LuminaApp;

/// The mark of the product, in colour: the tunnel is up.
const ICON_ACTIVE: &[u8] = include_bytes!("../../assets/tray-active.png");
/// The same mark, turned grey: nothing is running.
const ICON_INACTIVE: &[u8] = include_bytes!("../../assets/tray-inactive.png");

/// What the tray tells the interface.
#[derive(Debug, Clone)]
pub enum TrayAction {
    /// Bring the window forward.
    Show,
    /// Close the client.
    Quit,
    /// Open or close the tunnel.
    ToggleConnect,
    /// Open or close one setup.
    ToggleSetup(String),
}

/// One setup of the machine, as the tray shows it.
#[derive(Debug, Clone)]
pub struct TraySetup {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub is_default: bool,
}

/// What the interface tells the tray.
enum TrayCommand {
    /// The state of the tunnel.
    State {
        connected: bool,
        reachable: bool,
        label: String,
    },
    /// The setups of the machine.
    Setups(Vec<TraySetup>),
}

/// The tray of the running client.
struct Tray {
    commands: async_channel::Sender<TrayCommand>,
    actions: std::sync::Mutex<async_channel::Receiver<TrayAction>>,
}

/// The tray of the client, made once.
static TRAY: OnceLock<Tray> = OnceLock::new();

/// Puts the tray on the desktop, and hands back the actions it gives.
///
/// None means the desktop has no tray for the mark of Lumina.
pub fn spawn() -> Option<async_channel::Receiver<TrayAction>> {
    let (command_sender, command_receiver) = async_channel::unbounded::<TrayCommand>();
    let (action_sender, action_receiver) = async_channel::unbounded::<TrayAction>();
    let actions = action_receiver.clone();
    // The tray tells whether it could be made at all.
    let (ready_sender, ready_receiver) = std::sync::mpsc::sync_channel::<bool>(1);

    std::thread::spawn(move || {
        // The toolkit of the tray wants its own loop.
        if gtk::init().is_err() {
            log::warn!("the toolkit of the tray would not start");
            let _ = ready_sender.send(false);
            return;
        }

        let Some(icon) = icon_from(ICON_INACTIVE) else {
            log::warn!("the mark of the tray could not be read");
            let _ = ready_sender.send(false);
            return;
        };

        let mut state = State {
            connected: false,
            reachable: false,
            label: String::new(),
            setups: Vec::new(),
            last_connected: false,
        };

        let Ok(tray) = TrayIconBuilder::new()
            .with_menu(Box::new(menu(&state)))
            .with_icon(icon)
            .with_tooltip("Lumina")
            .build()
        else {
            log::warn!("the tray of Lumina could not be made");
            let _ = ready_sender.send(false);
            return;
        };

        // The interface speaks to the tray through this channel, and the
        // tray speaks back through the other one.
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            while let Ok(command) = command_receiver.try_recv() {
                match command {
                    TrayCommand::State {
                        connected,
                        reachable,
                        label,
                    } => {
                        state.connected = connected;
                        state.reachable = reachable;
                        state.label = label;
                    }
                    TrayCommand::Setups(setups) => state.setups = setups,
                }
            }

            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if let Some(action) = action_for(&event.id.0) {
                    let _ = action_sender.send_blocking(action);
                }
            }

            if state.connected != state.last_connected {
                state.last_connected = state.connected;
                if let Some(icon) = icon_from(if state.connected {
                    ICON_ACTIVE
                } else {
                    ICON_INACTIVE
                }) {
                    let _ = tray.set_icon(Some(icon));
                }
                let _ = tray.set_tooltip(Some(tooltip(&state)));
            }

            tray.set_menu(Some(Box::new(menu(&state))));
            gtk::glib::ControlFlow::Continue
        });

        let _ = ready_sender.send(true);
        gtk::main();
    });

    // The tray answers as soon as it is there, or as soon as it is clear
    // that it cannot be.
    let ready = ready_receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap_or(false);
    if !ready {
        log::warn!("the desktop has no tray for the mark of Lumina");
        return None;
    }
    log::info!("the mark of Lumina sits in the tray");

    TRAY.set(Tray {
        commands: command_sender,
        actions: std::sync::Mutex::new(action_receiver),
    })
    .ok()?;

    Some(actions)
}

/// What the tray is showing right now.
struct State {
    connected: bool,
    reachable: bool,
    label: String,
    setups: Vec<TraySetup>,
    last_connected: bool,
}

/// The menu of the tray.
fn menu(state: &State) -> Menu {
    let mut items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
    for entry in entries(state) {
        match entry {
            Entry::Separator => items.push(Box::new(PredefinedMenuItem::separator())),
            Entry::Item { id, label, enabled } => {
                items.push(Box::new(MenuItem::with_id(id, label, enabled, None)))
            }
        }
    }

    let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
        items.iter().map(|item| item.as_ref()).collect();
    Menu::with_items(&refs).unwrap_or_default()
}

/// One line of the menu of the tray.
enum Entry {
    /// A line that keeps the others apart.
    Separator,
    /// A line the user can choose.
    Item {
        id: String,
        label: String,
        enabled: bool,
    },
}

/// The lines of the menu, in the order the tray shows them.
///
/// The menu is described apart from the toolkit, so the state of the tunnel
/// can be checked without a desktop.
fn entries(state: &State) -> Vec<Entry> {
    let connected = state.connected && state.reachable;

    let status = if !state.reachable {
        "Service offline".to_string()
    } else if connected {
        let label = truncate(&state.label, 34);
        if label.is_empty() {
            "Connected".to_string()
        } else {
            format!("Connected — {label}")
        }
    } else {
        "Disconnected".to_string()
    };

    let mut entries = vec![
        Entry::Item {
            id: "state".to_string(),
            label: status,
            enabled: false,
        },
        Entry::Item {
            id: "toggle-connect".to_string(),
            label: if connected {
                "Disconnect".to_string()
            } else {
                "Connect".to_string()
            },
            enabled: state.reachable,
        },
        Entry::Separator,
    ];

    for setup in state.setups.iter().take(10) {
        let tag = if setup.connected { "[On]" } else { "[Off]" };
        let default = if setup.is_default { " (default)" } else { "" };
        let name = truncate(&setup.name, 26);
        entries.push(Entry::Item {
            id: format!("setup:{}", setup.id),
            label: format!("{tag} {name}{default}"),
            enabled: state.reachable,
        });
    }

    if !state.setups.is_empty() {
        entries.push(Entry::Separator);
    }
    entries.push(Entry::Item {
        id: "show".to_string(),
        label: "Show Lumina".to_string(),
        enabled: true,
    });
    entries.push(Entry::Item {
        id: "quit".to_string(),
        label: "Quit Lumina UI".to_string(),
        enabled: true,
    });

    entries
}

/// What a click on the tray asks the interface to do.
fn action_for(id: &str) -> Option<TrayAction> {
    match id {
        "show" => Some(TrayAction::Show),
        "quit" => Some(TrayAction::Quit),
        "toggle-connect" => Some(TrayAction::ToggleConnect),
        other => other
            .strip_prefix("setup:")
            .map(|setup| TrayAction::ToggleSetup(setup.to_string())),
    }
}

/// The text the tray carries.
fn tooltip(state: &State) -> String {
    if !state.reachable {
        "Lumina — service offline".to_string()
    } else if state.connected {
        let label = truncate(&state.label, 40);
        if label.is_empty() {
            "Lumina — connected".to_string()
        } else {
            format!("Lumina — {label}")
        }
    } else {
        "Lumina — disconnected".to_string()
    }
}

/// Cuts a text down to what the tray can show.
fn truncate(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

/// Reads a mark of the product.
fn icon_from(bytes: &[u8]) -> Option<tray_icon::Icon> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.into_rgba8();
    let (width, height) = image.dimensions();
    tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()
}

/// Puts the tray in the state of the tunnel.
pub fn set_state(connected: bool, reachable: bool, label: &str) {
    let Some(tray) = TRAY.get() else {
        return;
    };
    let _ = tray.commands.send_blocking(TrayCommand::State {
        connected,
        reachable,
        label: label.to_string(),
    });
}

/// Puts the setups of the machine in the tray.
pub fn set_setups(setups: Vec<TraySetup>) {
    let Some(tray) = TRAY.get() else {
        return;
    };
    let _ = tray.commands.send_blocking(TrayCommand::Setups(setups));
}

/// The actions of the tray, if it is there.
pub fn actions() -> Option<async_channel::Receiver<TrayAction>> {
    TRAY.get()
        .and_then(|tray| tray.actions.lock().ok().map(|receiver| receiver.clone()))
}

/// Puts the tray in step with the state of the interface.
pub fn follow(store: &gpui::Entity<Store>, cx: &mut gpui::App) {
    let state = store.read(cx);
    let connected = state.status() == "connected";
    let reachable = state.reachable;
    let label = state
        .bootstrap
        .as_ref()
        .and_then(|bootstrap| bootstrap.connection.active_node_name.clone())
        .unwrap_or_default();
    set_state(connected, reachable, &label);

    let setups = state
        .bootstrap
        .as_ref()
        .map(|bootstrap| {
            bootstrap
                .setups
                .iter()
                .map(|setup| TraySetup {
                    id: setup.setup.id.clone(),
                    name: setup.setup.name.clone(),
                    connected: setup.status == ConnectionStatus::Connected,
                    is_default: setup.setup.default,
                })
                .collect()
        })
        .unwrap_or_default();
    set_setups(setups);
}

/// Does what the tray asked for.
pub fn answer(app: &mut LuminaApp, action: TrayAction, cx: &mut gpui::App) {
    match action {
        TrayAction::Show => {
            app.store.update(cx, |store, _cx| {
                store.show_requested.store(true, Ordering::Relaxed);
            });
        }
        TrayAction::Quit => cx.quit(),
        TrayAction::ToggleConnect => {
            app.store.update(cx, |store, cx| store.toggle_tunnel(cx));
        }
        TrayAction::ToggleSetup(id) => {
            let connected = app
                .store
                .read(cx)
                .bootstrap
                .as_ref()
                .and_then(|bootstrap| {
                    bootstrap
                        .setups
                        .iter()
                        .find(|setup| setup.setup.id == id)
                        .map(|setup| setup.status == ConnectionStatus::Connected)
                })
                .unwrap_or(false);
            app.store.update(cx, |store, cx| {
                let command = if connected {
                    "disconnect_setup"
                } else {
                    "connect_setup"
                };
                store.command::<()>(command, json!({ "setupId": id }), cx);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state of the tray, for the checks below.
    fn state(connected: bool, reachable: bool, setups: Vec<TraySetup>) -> State {
        State {
            connected,
            reachable,
            label: "SMART".to_string(),
            setups,
            last_connected: connected,
        }
    }

    /// The line with the given name.
    fn line<'a>(entries: &'a [Entry], id: &str) -> Option<&'a Entry> {
        entries.iter().find(|entry| match entry {
            Entry::Item { id: name, .. } => name == id,
            Entry::Separator => false,
        })
    }

    /// The words of the line with the given name.
    fn words(entries: &[Entry], id: &str) -> Option<(String, bool)> {
        match line(entries, id) {
            Some(Entry::Item { label, enabled, .. }) => Some((label.clone(), *enabled)),
            _ => None,
        }
    }

    #[test]
    fn the_menu_carries_the_state_and_the_way_out() {
        let entries = entries(&state(true, true, Vec::new()));
        assert_eq!(
            words(&entries, "state"),
            Some(("Connected — SMART".to_string(), false))
        );
        assert_eq!(
            words(&entries, "toggle-connect"),
            Some(("Disconnect".to_string(), true))
        );
        assert_eq!(
            words(&entries, "show"),
            Some(("Show Lumina".to_string(), true))
        );
        assert_eq!(
            words(&entries, "quit"),
            Some(("Quit Lumina UI".to_string(), true))
        );
    }

    #[test]
    fn an_offline_service_cannot_be_asked_to_connect() {
        let entries = entries(&state(false, false, Vec::new()));
        assert_eq!(
            words(&entries, "state"),
            Some(("Service offline".to_string(), false))
        );
        assert_eq!(
            words(&entries, "toggle-connect"),
            Some(("Connect".to_string(), false))
        );
    }

    #[test]
    fn the_menu_carries_the_setups_of_the_machine() {
        let entries = entries(&state(
            false,
            true,
            vec![
                TraySetup {
                    id: "one".to_string(),
                    name: "First".to_string(),
                    connected: true,
                    is_default: false,
                },
                TraySetup {
                    id: "two".to_string(),
                    name: "Second".to_string(),
                    connected: false,
                    is_default: true,
                },
            ],
        ));
        assert_eq!(
            words(&entries, "setup:one"),
            Some(("[On] First".to_string(), true))
        );
        assert_eq!(
            words(&entries, "setup:two"),
            Some(("[Off] Second (default)".to_string(), true))
        );
    }

    #[test]
    fn a_click_asks_the_interface_for_the_right_thing() {
        assert!(matches!(action_for("show"), Some(TrayAction::Show)));
        assert!(matches!(action_for("quit"), Some(TrayAction::Quit)));
        assert!(matches!(
            action_for("toggle-connect"),
            Some(TrayAction::ToggleConnect)
        ));
        assert!(matches!(
            action_for("setup:abc"),
            Some(TrayAction::ToggleSetup(id)) if id == "abc"
        ));
        assert!(action_for("nothing").is_none());
    }
}
