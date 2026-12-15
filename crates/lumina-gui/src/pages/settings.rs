//! The page that holds the settings of the service.
//!
//! The web interface of the same page is src/pages/SettingsPage.tsx: the same
//! sections in the same order, with the same words.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use gpui::div;
use gpui::prelude::*;
use gpui::{px, App, ClickEvent, ClipboardItem, Div, Entity, FocusHandle, Window};
use lumina_core::models::{
    AppAutostartStatus, AppSettings, CoreInfo, CoreLogLevel, CoreType, CoreUpdateInfo, Ipv6Mode,
    KillSwitchStatus, MuxProtocol, NetworkRule, ProxySortBy, ServiceStatus, SpeedTestDirection,
    ThemeMode, TunStack,
};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde_json::{json, Value};
use sha2::Sha256;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::app::store::{Store, ToastKind};
use crate::theme::{Theme, ThemeKind, FONT_MONO, RADIUS_MD};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    self, BadgeVariant, ButtonSize, ButtonVariant, SelectOption, TextFieldOptions,
};

/// The sections of the page, in the order they are shown.
const SECTIONS: [(&str, &str); 8] = [
    ("general", "General"),
    ("performance", "Performance & hardware"),
    ("inbound", "Inbound & listener"),
    ("connection", "Connection & routing"),
    ("dns", "DNS & TLS"),
    ("core", "Core engine"),
    ("service", "Service & boot"),
    ("security", "Security & login"),
];

/// The themes the user can pick, with the words the product uses.
const THEME_TILES: [(&str, ThemeKind); 4] = [
    ("System", ThemeKind::System),
    ("Graphite", ThemeKind::Dark),
    ("Black", ThemeKind::Black),
    ("Light", ThemeKind::Light),
];

/// The orders the Proxies list can start with.
const SORTS: [(&str, &str); 4] = [
    ("default", "Default"),
    ("latency", "Latency"),
    ("speed", "Speed"),
    ("name", "Name"),
];

/// The stacks the TUN interface can run on.
const TUN_STACKS: [(&str, &str); 3] = [
    ("system", "System"),
    ("gvisor", "gVisor"),
    ("mixed", "Mixed"),
];

/// The ways the resolver can treat IPv6 addresses.
const IPV6_MODES: [(&str, &str); 4] = [
    ("disable", "Disable (IPv4 only)"),
    ("preferIpv4", "Prefer IPv4"),
    ("preferIpv6", "Prefer IPv6"),
    ("ipv6Only", "IPv6 only"),
];

/// The ways the resolver of one domain can treat IPv6 addresses.
const DNS_STRATEGIES: [(&str, &str); 4] = [
    ("disable", "IPv4 only"),
    ("preferIpv4", "Prefer IPv4"),
    ("preferIpv6", "Prefer IPv6"),
    ("ipv6Only", "IPv6 only"),
];

/// The directions a speed test can run in.
const SPEED_DIRECTIONS: [(&str, &str); 3] = [
    ("download", "Download"),
    ("upload", "Upload"),
    ("both", "Both"),
];

/// The protocols a multiplexed connection can carry.
const MUX_PROTOCOLS: [(&str, &str); 3] = [("h2mux", "h2mux"), ("smux", "smux"), ("yamux", "yamux")];

/// The ways the ClientHello can be split.
const TLS_PACKETS: [(&str, &str); 5] = [
    ("tlshello", "tlshello"),
    ("1-1", "1-1"),
    ("1-2", "1-2"),
    ("1-3", "1-3"),
    ("1-5", "1-5"),
];

/// How loud the core logs are.
const CORE_LOG_LEVELS: [(&str, &str); 5] = [
    ("trace", "trace"),
    ("debug", "debug"),
    ("info", "info"),
    ("warn", "warn"),
    ("error", "error"),
];

/// The cores the product can run on.
const CORES: [(&str, &str, &str); 3] = [
    ("singBox", "sing-box", "All protocols and the Clash API"),
    ("xray", "Xray-core", "XTLS, Reality and XHTTP"),
    ("pattCore", "PattCore", "The patterniha Xray fork"),
];

/// The addresses a connection test can use.
const TEST_URLS: [(&str, &str); 3] = [
    ("gstatic", "http://www.gstatic.com/generate_204"),
    ("cloudflare", "https://cp.cloudflare.com/generate_204"),
    ("firefox", "http://detectportal.firefox.com/success.txt"),
];

/// The names a subscription can be fetched with.
const USER_AGENTS: [(&str, &str); 3] = [
    ("Lumina", "Lumina/0.1.0"),
    ("Hiddify", "HiddifyNext/2.0.5"),
    ("v2rayNG", "v2rayNG/1.8.5"),
];

/// The values the page keeps for itself.
#[derive(Clone, Default)]
struct Local {
    /// The section that is open.
    section: String,
    /// The fields the user is typing in.
    drafts: HashMap<String, String>,
    /// What the service holds of the background service.
    service: Option<ServiceStatus>,
    /// What the machine holds of the client itself.
    autostart: Option<AppAutostartStatus>,
    /// What the service holds of the firewall kill switch.
    kill_switch: Option<KillSwitchStatus>,
    /// What the service knows of the updates of the core.
    core_update: Option<CoreUpdateInfo>,
    /// The configuration the core runs with.
    config: Option<String>,
    /// The name of the user of the login protection.
    auth_username: String,
    /// The new password.
    new_password: String,
    /// The new password, once more.
    confirm_password: String,
    /// The password that is in use now.
    current_password: String,
    /// The password that turns the login protection off.
    disable_password: String,
    /// Optional password for .lumina backup encryption/decryption.
    backup_password: String,
    /// Cached current Wi-Fi SSID.
    current_ssid: Option<String>,
    /// Draft Wi-Fi SSID pattern.
    wifi_ssid: String,
    /// Draft Wi-Fi rule action ("connect", "disconnect", "switchSetup").
    wifi_action: String,
    /// Draft Wi-Fi target setup ID when action == "switchSetup".
    wifi_setup_id: Option<String>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// The places the user types into on this page.
#[derive(Default)]
struct PageFocus {
    handles: HashMap<String, FocusHandle>,
}

thread_local! {
    static FOCUS: RefCell<Option<PageFocus>> = const { RefCell::new(None) };
}

/// The focus handle of one field, made once and kept.
fn focus_for(cx: &App, key: &str) -> FocusHandle {
    FOCUS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let handles = slot.get_or_insert_with(PageFocus::default);
        handles
            .handles
            .entry(key.to_string())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    })
}

/// The section that is open.
fn current_section() -> String {
    LOCAL.with(|slot| {
        let section = slot.borrow().section.clone();
        if section.is_empty() {
            SECTIONS[0].0.to_string()
        } else {
            section
        }
    })
}

/// The word of a theme, as the service writes it.
fn theme_mode_of(kind: ThemeKind) -> ThemeMode {
    match kind {
        ThemeKind::System => ThemeMode::System,
        ThemeKind::Dark => ThemeMode::Dark,
        ThemeKind::Black => ThemeMode::Black,
        ThemeKind::Light => ThemeMode::Light,
    }
}

/// The order the Proxies list starts with, as the service writes it.
fn sort_name(value: ProxySortBy) -> &'static str {
    match value {
        ProxySortBy::Latency => "latency",
        ProxySortBy::Speed => "speed",
        ProxySortBy::Name => "name",
        ProxySortBy::Default => "default",
    }
}

/// The order the Proxies list starts with, as the service writes it.
fn sort_of(value: &str) -> ProxySortBy {
    match value {
        "latency" => ProxySortBy::Latency,
        "speed" => ProxySortBy::Speed,
        "name" => ProxySortBy::Name,
        _ => ProxySortBy::Default,
    }
}

/// The stack the TUN interface runs on, as the service writes it.
fn tun_stack_of(value: &str) -> TunStack {
    match value {
        "gvisor" => TunStack::Gvisor,
        "mixed" => TunStack::Mixed,
        _ => TunStack::System,
    }
}

/// The way the resolver treats IPv6 addresses, as the service writes it.
fn ipv6_of(value: &str) -> Ipv6Mode {
    match value {
        "disable" => Ipv6Mode::Disable,
        "preferIpv6" => Ipv6Mode::PreferIpv6,
        "ipv6Only" => Ipv6Mode::Ipv6Only,
        _ => Ipv6Mode::PreferIpv4,
    }
}

/// The direction a speed test runs in, as the service writes it.
fn direction_of(value: &str) -> SpeedTestDirection {
    match value {
        "upload" => SpeedTestDirection::Upload,
        "both" => SpeedTestDirection::Both,
        _ => SpeedTestDirection::Download,
    }
}

/// The protocol a multiplexed connection carries, as the service writes it.
fn mux_of(value: &str) -> MuxProtocol {
    match value {
        "smux" => MuxProtocol::Smux,
        "yamux" => MuxProtocol::Yamux,
        _ => MuxProtocol::H2mux,
    }
}

/// How loud the core logs are, as the service writes it.
fn log_level_of(value: &str) -> CoreLogLevel {
    match value {
        "trace" => CoreLogLevel::Trace,
        "debug" => CoreLogLevel::Debug,
        "warn" => CoreLogLevel::Warn,
        "error" => CoreLogLevel::Error,
        _ => CoreLogLevel::Info,
    }
}

/// The core the traffic runs on, as the service writes it.
fn core_of(value: &str) -> CoreType {
    match value {
        "xray" => CoreType::Xray,
        "pattCore" => CoreType::PattCore,
        _ => CoreType::SingBox,
    }
}

/// The word of a core, as the product writes it.
fn core_label(core: CoreType) -> &'static str {
    match core {
        CoreType::Xray => "xray",
        CoreType::PattCore => "pattcore",
        CoreType::SingBox => "sing-box",
    }
}

/// The label of the choice that carries a value.
fn label_of(value: &str, options: &[(&str, &str)]) -> String {
    options
        .iter()
        .find(|(key, _)| *key == value)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| value.to_string())
}

/// The choices of a field, ready for the picker.
fn options_of(options: &[(&str, &str)]) -> Vec<SelectOption> {
    options
        .iter()
        .map(|(value, label)| SelectOption::new(*value, *label))
        .collect()
}

/// A field the user types into, drawn like the one of the kit but able to
/// fill the width of its column.
fn input(
    theme: &Theme,
    value: &str,
    placeholder: &str,
    focus: &FocusHandle,
    on_change: impl Fn(String, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    kit::text_field(theme, value, placeholder, focus, on_change)
}

/// Masked password field delegating to shared kit text field.
fn masked_input(
    theme: &Theme,
    value: &str,
    placeholder: &str,
    focus: &FocusHandle,
    on_change: impl Fn(String, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    kit::text_field_opts(
        theme,
        value,
        placeholder,
        focus,
        TextFieldOptions {
            masked: true,
            monospace: false,
            multiline: false,
        },
        on_change,
    )
}

/// A field that picks one of a few values, drawn like the one of the kit but
/// able to fill the width of its column.
fn picker(
    theme: &Theme,
    label: &str,
    options: &[SelectOption],
    open: bool,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_pick: impl Fn(String, &mut Window, &mut App) + 'static,
) -> Div {
    let trigger = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .h(px(36.0))
        .px_3()
        .rounded(px(RADIUS_MD))
        .bg(theme.background)
        .border_1()
        .border_color(theme.input)
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.0))
                .text_color(theme.foreground)
                .child(label.to_string()),
        )
        .child(kit::icon(Icon::ChevronDown, 16.0, theme.muted_foreground))
        .id(kit::next_id())
        .on_click(on_toggle);

    let on_pick = std::sync::Arc::new(on_pick);
    let mut column = div().flex().flex_col().w_full().child(trigger);

    if open {
        let mut panel = div()
            .flex()
            .flex_col()
            .mt(px(4.0))
            .rounded(px(RADIUS_MD))
            .bg(theme.elevated)
            .border_1()
            .border_color(theme.hairline)
            .overflow_hidden();

        for option in options {
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .h(px(32.0))
                    .px_3()
                    .text_size(px(13.0))
                    .text_color(theme.foreground)
                    .hover(|style| style.bg(theme.accent))
                    .cursor_pointer()
                    .child(option.label.clone())
                    .id(kit::next_id())
                    .on_click({
                        let value = option.value.clone();
                        let on_pick = on_pick.clone();
                        move |_event, window, cx| on_pick(value.clone(), window, cx)
                    }),
            );
        }
        column = column.child(panel);
    }

    column
}

/// A field that picks one of a few values, with the menu of the page.
fn picker_box(
    store: &Entity<Store>,
    theme: &Theme,
    cx: &App,
    key: &str,
    label: &str,
    options: &[SelectOption],
    on_pick: impl Fn(String, &mut Window, &mut App) + 'static,
) -> Div {
    let open = store.read(cx).page.open_menu.as_deref() == Some(key);
    let target = store.clone();
    let owned = key.to_string();

    let toggle_target = target.clone();
    div().w_full().child(picker(
        theme,
        label,
        options,
        open,
        move |_event, _window, cx| {
            toggle_target.update(cx, |store, cx| {
                let is_open = store.page.open_menu.as_deref() == Some(owned.as_str());
                store.page.open_menu = if is_open { None } else { Some(owned.clone()) };
                cx.notify();
            });
        },
        move |value, window, cx| {
            target.update(cx, |store, cx| {
                store.page.open_menu = None;
                cx.notify();
            });
            on_pick(value, window, cx);
        },
    ))
}

/// A row of a card: the name and the explanation on the left, the control on
/// the right.
fn row(theme: &Theme, title: &str, description: Option<&str>, control: impl IntoElement) -> Div {
    let mut text = div()
        .text_size(px(13.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(title.to_string());
    if let Some(description) = description {
        text = div().flex().flex_col().gap(px(2.0)).child(text).child(
            div()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .child(description.to_string()),
        );
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(24.0))
        .py_3()
        .child(div().flex_1().min_w_0().child(text))
        .child(div().flex_none().child(control))
}

/// A group of rows, separated by a hairline.
fn group(theme: &Theme, rows: Vec<Div>) -> Div {
    let mut column = div().flex().flex_col();
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            column = column.child(kit::separator(theme));
        }
        column = column.child(row);
    }
    column
}

/// A switch that writes one setting of the service.
fn toggle_setting(
    store: &Entity<Store>,
    theme: &Theme,
    checked: bool,
    apply: fn(&mut AppSettings, bool),
) -> impl IntoElement {
    let target = store.clone();
    kit::switch(theme, checked, move |_event, _window, cx| {
        target.update(cx, |store, cx| {
            let mut next = store.settings().cloned().unwrap_or_default();
            apply(&mut next, !checked);
            store.save_settings(next, cx);
        });
    })
}

/// A field of the service that holds a number.
fn number_field(
    store: &Entity<Store>,
    theme: &Theme,
    cx: &App,
    key: &str,
    value: u32,
    apply: fn(&mut AppSettings, u32),
) -> Div {
    let draft = LOCAL.with(|slot| slot.borrow().drafts.get(key).cloned());
    let shown = draft.unwrap_or_else(|| value.to_string());
    let target = store.clone();
    let owned = key.to_string();
    let focus = focus_for(cx, key);

    div().w(px(112.0)).flex_none().child(input(
        theme,
        &shown,
        "0",
        &focus,
        move |next, _window, cx| {
            LOCAL.with(|slot| {
                slot.borrow_mut().drafts.insert(owned.clone(), next.clone());
            });
            let parsed = next.trim().parse::<u32>().ok();
            target.update(cx, |store, cx| {
                if let Some(parsed) = parsed {
                    let mut settings = store.settings().cloned().unwrap_or_default();
                    apply(&mut settings, parsed);
                    store.save_settings(settings, cx);
                } else {
                    cx.notify();
                }
            });
        },
    ))
}

/// A field of the service that holds text.
fn text_setting(
    store: &Entity<Store>,
    theme: &Theme,
    cx: &App,
    key: &str,
    value: &str,
    placeholder: &str,
    apply: fn(&mut AppSettings, String),
) -> Div {
    let draft = LOCAL.with(|slot| slot.borrow().drafts.get(key).cloned());
    let shown = draft.unwrap_or_else(|| value.to_string());
    let target = store.clone();
    let owned = key.to_string();
    let focus = focus_for(cx, key);

    div().w_full().child(input(
        theme,
        &shown,
        placeholder,
        &focus,
        move |next, _window, cx| {
            LOCAL.with(|slot| {
                slot.borrow_mut().drafts.insert(owned.clone(), next.clone());
            });
            target.update(cx, |store, cx| {
                let mut settings = store.settings().cloned().unwrap_or_default();
                apply(&mut settings, next.clone());
                store.save_settings(settings, cx);
            });
        },
    ))
}

/// A field of the service that picks one of a few values.
fn select_setting(
    store: &Entity<Store>,
    theme: &Theme,
    cx: &App,
    key: &str,
    value: &str,
    options: &[(&str, &str)],
    apply: fn(&mut AppSettings, String),
) -> Div {
    let target = store.clone();
    let choices = options_of(options);

    div().w(px(176.0)).flex_none().child(picker_box(
        store,
        theme,
        cx,
        key,
        &label_of(value, options),
        &choices,
        move |value, _window, cx| {
            target.update(cx, |store, cx| {
                let mut settings = store.settings().cloned().unwrap_or_default();
                apply(&mut settings, value.clone());
                store.save_settings(settings, cx);
            });
        },
    ))
}

/// The card that holds one section.
fn section_card(theme: &Theme, title: &str, description: &str, mark: Option<Div>) -> Div {
    let mut heading = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(16.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.card_foreground)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .child(description.to_string()),
        );

    if let Some(mark) = mark {
        heading = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(12.0))
            .child(div().flex_1().min_w_0().child(heading))
            .child(mark);
    }

    kit::card(theme).gap(px(20.0)).child(heading)
}

/// The tiles that pick the theme of the interface.
fn theme_tiles(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let kind = store.read(cx).theme_kind;
    let mut tiles = div().flex().gap(px(8.0));

    for (label, theme_kind) in THEME_TILES {
        let preview = match theme_kind {
            ThemeKind::System | ThemeKind::Light => Theme::light(),
            ThemeKind::Dark => Theme::dark(),
            ThemeKind::Black => Theme::black(),
        };
        let active = kind == theme_kind;

        let tile = div()
            .flex_1()
            .flex_col()
            .gap(px(6.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if active {
                theme.primary
            } else {
                theme.hairline
            })
            .bg(if active {
                theme.primary.opacity(0.05)
            } else {
                theme.card
            })
            .p_2()
            .cursor_pointer()
            .child(
                div()
                    .flex()
                    .w_full()
                    .h(px(28.0))
                    .items_center()
                    .justify_between()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(preview.hairline)
                    .bg(preview.background)
                    .px(px(6.0))
                    .child(
                        div()
                            .size(px(14.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(preview.hairline)
                            .bg(preview.card),
                    )
                    .child(div().size(px(6.0)).rounded_full().bg(preview.primary)),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(label.to_string()),
            );

        let target = store.clone();
        let mode = theme_mode_of(theme_kind);
        tiles = tiles.child(
            tile.id(kit::next_id())
                .on_click(move |_event, _window, cx| {
                    target.update(cx, |store, cx| {
                        let mut next = store.settings().cloned().unwrap_or_default();
                        next.theme = mode.clone();
                        store.save_settings(next, cx);
                    });
                }),
        );
    }

    tiles
}

/// The section that holds the way the interface looks and starts.
fn general_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let settings = store.read(cx).settings().cloned().unwrap_or_default();

    let mut card = section_card(
        theme,
        "General",
        "How Lumina looks and how it behaves at startup.",
        None,
    );

    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Theme"),
            )
            .child(theme_tiles(store, theme, cx)),
    );

    let rows = vec![
        row(
            theme,
            "Minimize to the system tray",
            Some("Keep the interface running in the tray when the window closes."),
            toggle_setting(store, theme, settings.minimize_to_tray, |s, v| {
                s.minimize_to_tray = v
            }),
        ),
        row(
            theme,
            "Auto-connect on service startup",
            Some(
                "Start the active tunnel as soon as luminad boots. A connection that was left open is restored either way.",
            ),
            toggle_setting(store, theme, settings.auto_connect, |s, v| {
                s.auto_connect = v
            }),
        ),
        row(
            theme,
            "Default server sort",
            Some("The order the Proxies list starts with."),
            select_setting(
                store,
                theme,
                cx,
                "settings.sort",
                sort_name(settings.proxy_sort_by),
                &SORTS,
                |s, v| s.proxy_sort_by = sort_of(&v),
            ),
        ),
    ];

    card.child(group(theme, rows))
}

/// The section that holds the way the machine is used.
fn performance_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let settings = store.read(cx).settings().cloned().unwrap_or_default();

    // The client comes back on its own: the new one starts once this one
    // has let go of the port.
    let restart = kit::button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Small,
        Some(Icon::RotateCw),
        "Restart UI",
        move |_event, _window, cx| {
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(600));
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            });
            cx.quit();
        },
    );

    let card = section_card(
        theme,
        "Performance & hardware",
        "Tune GPU rendering, UI animations, polling cadence, and core resource limits.",
        Some(div().child(restart)),
    );

    let rows = vec![
        row(
            theme,
            "Disable hardware acceleration",
            Some(
                "Use software rendering instead of GPU compositing. Helpful for graphics driver glitches or lowering GPU memory usage. Requires restarting Lumina UI.",
            ),
            toggle_setting(store, theme, settings.disable_hardware_acceleration, |s, v| {
                s.disable_hardware_acceleration = v
            }),
        ),
        row(
            theme,
            "Disable animations",
            Some(
                "Turn off UI transitions, spinners, smooth scrolling, and live graph edge animations across the app.",
            ),
            toggle_setting(store, theme, settings.disable_animations, |s, v| {
                s.disable_animations = v
            }),
        ),
        row(
            theme,
            "Reduce transparency & blur",
            Some(
                "Disable backdrop blur effects on headers and modal overlays to lower compositor and GPU load.",
            ),
            toggle_setting(store, theme, settings.reduce_transparency, |s, v| {
                s.reduce_transparency = v
            }),
        ),
        row(
            theme,
            "Live throughput chart",
            Some(
                "Render the real-time traffic sparkline on the Home dashboard. Disable to avoid periodic SVG redraws.",
            ),
            toggle_setting(store, theme, settings.enable_throughput_chart, |s, v| {
                s.enable_throughput_chart = v
            }),
        ),
        row(
            theme,
            "Low-power UI mode",
            Some(
                "Throttle background polling for groups, auto-selected nodes, and active connections to reduce CPU wakeups.",
            ),
            toggle_setting(store, theme, settings.low_power_mode, |s, v| {
                s.low_power_mode = v
            }),
        ),
        row(
            theme,
            "Minimal system tray updates",
            Some(
                "Update only the tray status icon instead of rebuilding the full setup menu on state changes.",
            ),
            toggle_setting(store, theme, settings.minimal_tray_updates, |s, v| {
                s.minimal_tray_updates = v
            }),
        ),
        row(
            theme,
            "Traffic stats interval (ms)",
            Some(
                "How often the core emits traffic counters (250-10,000 ms). Higher values reduce background CPU usage.",
            ),
            number_field(
                store,
                theme,
                cx,
                "settings.stats_poll_interval_ms",
                settings.stats_poll_interval_ms,
                |s, v| s.stats_poll_interval_ms = v,
            ),
        ),
        row(
            theme,
            "Live log buffer size",
            Some(
                "Maximum log lines retained in UI memory (100-2,000). Lower values reduce memory footprint.",
            ),
            number_field(
                store,
                theme,
                cx,
                "settings.log_buffer_size",
                settings.log_buffer_size,
                |s, v| s.log_buffer_size = v,
            ),
        ),
        row(
            theme,
            "Core memory limit (MiB)",
            Some(
                "Soft Go runtime memory limit (GOMEMLIMIT) for sing-box / Xray. Set to 0 for unlimited. Applies on next connect.",
            ),
            number_field(
                store,
                theme,
                cx,
                "settings.core_memory_limit_mb",
                settings.core_memory_limit_mb,
                |s, v| s.core_memory_limit_mb = v,
            ),
        ),
        row(
            theme,
            "Core max CPU threads",
            Some(
                "Maximum OS threads (GOMAXPROCS) the proxy core may use. Set to 0 to use all available cores.",
            ),
            number_field(
                store,
                theme,
                cx,
                "settings.core_max_threads",
                settings.core_max_threads,
                |s, v| s.core_max_threads = v,
            ),
        ),
        row(
            theme,
            "Core GC target (%)",
            Some(
                "Go garbage collector target percentage (20-400, default 100). Lower values save RAM; higher values reduce GC pauses.",
            ),
            number_field(
                store,
                theme,
                cx,
                "settings.core_gc_percent",
                settings.core_gc_percent,
                |s, v| s.core_gc_percent = v,
            ),
        ),
    ];

    card.child(group(theme, rows))
}

/// The section that holds the ports the proxy listens on.
fn inbound_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let settings = store.read(cx).settings().cloned().unwrap_or_default();
    let kill_switch = LOCAL.with(|slot| slot.borrow().kill_switch.clone());

    let mut card = section_card(
        theme,
        "Inbound & listener",
        "The local ports other applications connect to. Every setup has its own ports, so they are edited on the Setups page.",
        None,
    );

    let mut rows = vec![row(
        theme,
        "Listen on the host (LAN)",
        Some(
            "Off by default, so only this machine can reach the proxy ports. Turn it on to share them with the network.",
        ),
        toggle_setting(store, theme, settings.allow_lan, |s, v| s.allow_lan = v),
    )];

    if settings.allow_lan {
        rows.push(row(
            theme,
            "Listen host address",
            Some("The address the proxy ports listen on."),
            text_setting(
                store,
                theme,
                cx,
                "settings.proxy_listen_host",
                &settings.proxy_listen_host,
                "0.0.0.0",
                |s, v| s.proxy_listen_host = v,
            ),
        ));
    }

    let switch = {
        let target = store.clone();
        let enabled = kill_switch
            .as_ref()
            .map(|status| status.enabled)
            .unwrap_or(false);
        kit::switch(theme, enabled, move |_event, _window, cx| {
            target.update(cx, |store, cx| {
                let enabled = LOCAL
                    .with(|slot| slot.borrow().kill_switch.clone())
                    .map(|status| !status.enabled)
                    .unwrap_or(true);
                store.fetch::<KillSwitchStatus, _>(
                    "set_kill_switch",
                    json!({ "enabled": enabled }),
                    |_store, answer| {
                        LOCAL.with(|slot| slot.borrow_mut().kill_switch = Some(answer));
                    },
                    cx,
                );
            });
        })
    };

    let detail = kill_switch
        .as_ref()
        .map(|status| status.detail.clone())
        .unwrap_or_else(|| {
            "Block non-tunnel outbound traffic if the proxy core stops unexpectedly.".to_string()
        });

    rows.push(row(
        theme,
        "Firewall kill switch",
        Some(detail.as_str()),
        div().flex().items_center().gap(px(8.0)).child(switch).when(
            kill_switch.is_some(),
            |control| {
                control.child(kit::badge(
                    theme,
                    if kill_switch
                        .as_ref()
                        .map(|status| status.active)
                        .unwrap_or(false)
                    {
                        BadgeVariant::Primary
                    } else {
                        BadgeVariant::Neutral
                    },
                    if kill_switch
                        .as_ref()
                        .map(|status| status.active)
                        .unwrap_or(false)
                    {
                        "Active".to_string()
                    } else {
                        kill_switch
                            .as_ref()
                            .map(|status| status.backend.clone())
                            .unwrap_or_default()
                    },
                ))
            },
        ),
    ));

    card = card.child(group(theme, rows));

    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .border_t_1()
            .border_color(theme.hairline)
            .pt(px(20.0))
            .child(
                div()
                    .flex()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex_1()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.foreground)
                                    .child("TUN stack"),
                            )
                            .child(select_setting(
                                store,
                                theme,
                                cx,
                                "settings.tun_stack",
                                match settings.tun_stack {
                                    TunStack::Gvisor => "gvisor",
                                    TunStack::Mixed => "mixed",
                                    TunStack::System => "system",
                                },
                                &TUN_STACKS,
                                |s, v| s.tun_stack = tun_stack_of(&v),
                            )),
                    )
                    .child(
                        div()
                            .w(px(112.0))
                            .flex_none()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.foreground)
                                    .child("TUN MTU"),
                            )
                            .child(number_field(
                                store,
                                theme,
                                cx,
                                "settings.tun_mtu",
                                settings.tun_mtu,
                                |s, v| s.tun_mtu = v,
                            )),
                    ),
            )
            .child(row(
                theme,
                "Strict route",
                Some("Prevent traffic from leaking outside the TUN interface."),
                toggle_setting(store, theme, settings.strict_route, |s, v| {
                    s.strict_route = v
                }),
            )),
    );

    card
}

/// The section that holds how the servers are measured and picked.
fn connection_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let settings = store.read(cx).settings().cloned().unwrap_or_default();

    let mut card = section_card(
        theme,
        "Connection & routing",
        "How Lumina measures servers and picks the one that carries your traffic.",
        None,
    );

    // The address a connection is measured with.
    let mut presets = div().flex().flex_wrap().gap(px(8.0));
    for (label, url) in TEST_URLS {
        let target = store.clone();
        let url = url.to_string();
        presets = presets.child(
            div()
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.hairline)
                .px(px(10.0))
                .py(px(4.0))
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .hover(|style| style.text_color(theme.foreground))
                .cursor_pointer()
                .child(label.to_string())
                .id(kit::next_id())
                .on_click(move |_event, _window, cx| {
                    target.update(cx, |store, cx| {
                        let mut next = store.settings().cloned().unwrap_or_default();
                        next.connection_test_url = url.clone();
                        store.save_settings(next, cx);
                        LOCAL.with(|slot| {
                            slot.borrow_mut()
                                .drafts
                                .insert("settings.connection_test_url".to_string(), url.clone());
                        });
                    });
                }),
        );
    }

    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Connection test address"),
                    )
                    .child(presets),
            )
            .child(text_setting(
                store,
                theme,
                cx,
                "settings.connection_test_url",
                &settings.connection_test_url,
                "http://www.gstatic.com/generate_204",
                |s, v| s.connection_test_url = v,
            )),
    );

    card = card.child(
        div()
            .flex()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Ping timeout (ms)"),
                    )
                    .child(number_field(
                        store,
                        theme,
                        cx,
                        "settings.latency_test_timeout_ms",
                        settings.latency_test_timeout_ms,
                        |s, v| s.latency_test_timeout_ms = v,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Concurrent ping tests"),
                    )
                    .child(number_field(
                        store,
                        theme,
                        cx,
                        "settings.latency_test_concurrency",
                        settings.latency_test_concurrency,
                        |s, v| s.latency_test_concurrency = v,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Ping retries"),
                    )
                    .child(number_field(
                        store,
                        theme,
                        cx,
                        "settings.latency_test_retries",
                        settings.latency_test_retries,
                        |s, v| s.latency_test_retries = v,
                    )),
            ),
    );

    let rows = vec![
        row(
            theme,
            "Prefer TCP ping",
            Some(
                "Measure the raw TCP handshake even when the tunnel is open, instead of the HTTP delay.",
            ),
            toggle_setting(store, theme, settings.prefer_tcp_ping, |s, v| {
                s.prefer_tcp_ping = v
            }),
        ),
        row(
            theme,
            "Auto-select the fastest server",
            Some("Let Lumina pick the lowest-latency server in the auto group."),
            toggle_setting(store, theme, settings.auto_select, |s, v| {
                s.auto_select = v
            }),
        ),
        row(
            theme,
            "Bypass LAN and private addresses",
            Some("Send local network traffic straight out, without the proxy."),
            toggle_setting(store, theme, settings.bypass_lan, |s, v| {
                s.bypass_lan = v
            }),
        ),
        row(
            theme,
            "Resolve the destination",
            Some(
                "Turn domain names into addresses before the routing rules are matched.",
            ),
            toggle_setting(store, theme, settings.resolve_destination, |s, v| {
                s.resolve_destination = v
            }),
        ),
    ];
    card = card.child(group(theme, rows));

    card = card.child(
        div()
            .flex()
            .flex_wrap()
            .gap(px(16.0))
            .child(
                div()
                    .w(px(112.0))
                    .flex_none()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("URL-test interval (s)"),
                    )
                    .child(number_field(
                        store,
                        theme,
                        cx,
                        "settings.url_test_interval_secs",
                        settings.url_test_interval_secs,
                        |s, v| s.url_test_interval_secs = v,
                    )),
            )
            .child(
                div()
                    .w(px(112.0))
                    .flex_none()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("URL-test tolerance (ms)"),
                    )
                    .child(number_field(
                        store,
                        theme,
                        cx,
                        "settings.url_test_tolerance_ms",
                        settings.url_test_tolerance_ms,
                        |s, v| s.url_test_tolerance_ms = v,
                    )),
            )
            .child(
                div()
                    .w(px(112.0))
                    .flex_none()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Max active servers (0 = all)"),
                    )
                    .child(number_field(
                        store,
                        theme,
                        cx,
                        "settings.max_active_servers",
                        settings.max_active_servers,
                        |s, v| s.max_active_servers = v,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.0))
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Preferred country code (optional)"),
                    )
                    .child(text_setting(
                        store,
                        theme,
                        cx,
                        "settings.preferred_country",
                        settings.preferred_country.as_deref().unwrap_or(""),
                        "DE, NL, US",
                        |s, v| {
                            let value = v.trim().to_uppercase();
                            s.preferred_country = if value.is_empty() { None } else { Some(value) };
                        },
                    )),
            ),
    );

    // The name a subscription is fetched with.
    let mut agents = div().flex().flex_wrap().gap(px(8.0));
    for (label, agent) in USER_AGENTS {
        let target = store.clone();
        let agent = agent.to_string();
        agents = agents.child(
            div()
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.hairline)
                .px(px(10.0))
                .py(px(4.0))
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .hover(|style| style.text_color(theme.foreground))
                .cursor_pointer()
                .child(label.to_string())
                .id(kit::next_id())
                .on_click(move |_event, _window, cx| {
                    target.update(cx, |store, cx| {
                        let mut next = store.settings().cloned().unwrap_or_default();
                        next.subscription_user_agent = agent.clone();
                        store.save_settings(next, cx);
                        LOCAL.with(|slot| {
                            slot.borrow_mut().drafts.insert(
                                "settings.subscription_user_agent".to_string(),
                                agent.clone(),
                            );
                        });
                    });
                }),
        );
    }

    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Subscription User-Agent"),
                    )
                    .child(agents),
            )
            .child(text_setting(
                store,
                theme,
                cx,
                "settings.subscription_user_agent",
                &settings.subscription_user_agent,
                "Lumina/0.1.0",
                |s, v| s.subscription_user_agent = v,
            )),
    );

    // The way a new speed test starts.
    let speed = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .border_t_1()
        .border_color(theme.hairline)
        .pt(px(20.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child("Speed test defaults"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.muted_foreground)
                        .child("How a new speed test starts."),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(176.0))
                        .flex_none()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Direction"),
                        )
                        .child(select_setting(
                            store,
                            theme,
                            cx,
                            "settings.speed_direction",
                            match settings.speed_test_direction {
                                SpeedTestDirection::Upload => "upload",
                                SpeedTestDirection::Both => "both",
                                SpeedTestDirection::Download => "download",
                            },
                            &SPEED_DIRECTIONS,
                            |s, v| s.speed_test_direction = direction_of(&v),
                        )),
                )
                .child(
                    div()
                        .w(px(112.0))
                        .flex_none()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Payload (MB)"),
                        )
                        .child(number_field(
                            store,
                            theme,
                            cx,
                            "settings.speed_size_mb",
                            settings.speed_test_size_mb,
                            |s, v| s.speed_test_size_mb = v,
                        )),
                )
                .child(
                    div()
                        .w(px(112.0))
                        .flex_none()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Max servers (0 = all)"),
                        )
                        .child(number_field(
                            store,
                            theme,
                            cx,
                            "settings.speed_limit",
                            settings.speed_test_limit,
                            |s, v| s.speed_test_limit = v,
                        )),
                )
                .child(
                    div()
                        .w(px(112.0))
                        .flex_none()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Timeout (s)"),
                        )
                        .child(number_field(
                            store,
                            theme,
                            cx,
                            "settings.speed_timeout",
                            settings.speed_test_timeout_secs,
                            |s, v| s.speed_test_timeout_secs = v,
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Download test address ({bytes} placeholder)"),
                )
                .child(text_setting(
                    store,
                    theme,
                    cx,
                    "settings.speed_download_url",
                    &settings.speed_test_download_url,
                    "https://speed.cloudflare.com/__down?bytes={bytes}",
                    |s, v| s.speed_test_download_url = v,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Upload test address"),
                )
                .child(text_setting(
                    store,
                    theme,
                    cx,
                    "settings.speed_upload_url",
                    &settings.speed_test_upload_url,
                    "https://speed.cloudflare.com/__up",
                    |s, v| s.speed_test_upload_url = v,
                )),
        )
        .child(row(
            theme,
            "IPv6 mode",
            Some("How DNS and the TUN interface handle IPv6 addresses."),
            select_setting(
                store,
                theme,
                cx,
                "settings.ipv6_mode",
                match settings.ipv6_mode {
                    Ipv6Mode::Disable => "disable",
                    Ipv6Mode::PreferIpv6 => "preferIpv6",
                    Ipv6Mode::Ipv6Only => "ipv6Only",
                    Ipv6Mode::PreferIpv4 => "preferIpv4",
                },
                &IPV6_MODES,
                |s, v| s.ipv6_mode = ipv6_of(&v),
            ),
        ));

    card.child(speed)
}

/// The section that holds the name resolution and the small TLS tricks.
fn dns_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let settings = store.read(cx).settings().cloned().unwrap_or_default();

    let mut card = section_card(
        theme,
        "DNS & TLS tricks",
        "Name resolution and the small tricks that keep a connection alive.",
        None,
    );

    let strategy = |value: Ipv6Mode| -> &'static str {
        match value {
            Ipv6Mode::Disable => "disable",
            Ipv6Mode::PreferIpv6 => "preferIpv6",
            Ipv6Mode::Ipv6Only => "ipv6Only",
            Ipv6Mode::PreferIpv4 => "preferIpv4",
        }
    };

    card = card.child(
        div()
            .flex()
            .flex_wrap()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.0))
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Remote DNS"),
                    )
                    .child(text_setting(
                        store,
                        theme,
                        cx,
                        "settings.remote_dns",
                        &settings.remote_dns,
                        "1.1.1.1",
                        |s, v| s.remote_dns = v,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.0))
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Direct DNS"),
                    )
                    .child(text_setting(
                        store,
                        theme,
                        cx,
                        "settings.direct_dns",
                        &settings.direct_dns,
                        "1.1.1.1",
                        |s, v| s.direct_dns = v,
                    )),
            )
            .child(
                div()
                    .w(px(176.0))
                    .flex_none()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Remote DNS strategy"),
                    )
                    .child(select_setting(
                        store,
                        theme,
                        cx,
                        "settings.remote_dns_strategy",
                        strategy(settings.remote_dns_domain_strategy),
                        &DNS_STRATEGIES,
                        |s, v| s.remote_dns_domain_strategy = ipv6_of(&v),
                    )),
            )
            .child(
                div()
                    .w(px(176.0))
                    .flex_none()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Direct DNS strategy"),
                    )
                    .child(select_setting(
                        store,
                        theme,
                        cx,
                        "settings.direct_dns_strategy",
                        strategy(settings.direct_dns_domain_strategy),
                        &DNS_STRATEGIES,
                        |s, v| s.direct_dns_domain_strategy = ipv6_of(&v),
                    )),
            ),
    );

    let rows = vec![
        row(
            theme,
            "Independent DNS cache",
            Some("Keep a separate cache for every DNS server."),
            toggle_setting(store, theme, settings.independent_dns_cache, |s, v| {
                s.independent_dns_cache = v
            }),
        ),
        row(
            theme,
            "Allow insecure certificates",
            Some("Skip certificate verification on proxy servers."),
            toggle_setting(store, theme, settings.allow_insecure, |s, v| {
                s.allow_insecure = v
            }),
        ),
        row(
            theme,
            "TLS fragmentation",
            Some("Split the ClientHello to get past SNI inspection."),
            toggle_setting(store, theme, settings.tls_fragment, |s, v| {
                s.tls_fragment = v
            }),
        ),
        row(
            theme,
            "Multiplexing (Mux)",
            Some("Carry several streams over one proxy connection."),
            toggle_setting(store, theme, settings.enable_mux, |s, v| s.enable_mux = v),
        ),
    ];
    card = card.child(group(theme, rows));

    if settings.tls_fragment {
        card = card.child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(16.0))
                .border_l_2()
                .border_color(theme.hairline)
                .pl_4()
                .child(
                    div()
                        .w(px(176.0))
                        .flex_none()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Packets"),
                        )
                        .child(select_setting(
                            store,
                            theme,
                            cx,
                            "settings.tls_packets",
                            &settings.tls_fragment_packets,
                            &TLS_PACKETS,
                            |s, v| s.tls_fragment_packets = v,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.0))
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Fragment size"),
                        )
                        .child(text_setting(
                            store,
                            theme,
                            cx,
                            "settings.tls_length",
                            &settings.tls_fragment_length,
                            "10-30",
                            |s, v| s.tls_fragment_length = v,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.0))
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Fragment sleep"),
                        )
                        .child(text_setting(
                            store,
                            theme,
                            cx,
                            "settings.tls_interval",
                            &settings.tls_fragment_interval,
                            "10-20ms",
                            |s, v| s.tls_fragment_interval = v,
                        )),
                ),
        );
    }

    if settings.enable_mux {
        card = card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .border_l_2()
                .border_color(theme.hairline)
                .pl_4()
                .child(
                    div()
                        .flex()
                        .gap(px(16.0))
                        .child(
                            div()
                                .w(px(176.0))
                                .flex_none()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .child("Mux protocol"),
                                )
                                .child(select_setting(
                                    store,
                                    theme,
                                    cx,
                                    "settings.mux_protocol",
                                    match settings.mux_protocol {
                                        MuxProtocol::Smux => "smux",
                                        MuxProtocol::Yamux => "yamux",
                                        MuxProtocol::H2mux => "h2mux",
                                    },
                                    &MUX_PROTOCOLS,
                                    |s, v| s.mux_protocol = mux_of(&v),
                                )),
                        )
                        .child(
                            div()
                                .w(px(112.0))
                                .flex_none()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .child("Max connections / concurrency"),
                                )
                                .child(number_field(
                                    store,
                                    theme,
                                    cx,
                                    "settings.mux_max_connections",
                                    settings.mux_max_connections,
                                    |s, v| s.mux_max_connections = v,
                                )),
                        ),
                )
                .child(row(
                    theme,
                    "Mux padding",
                    Some("Add random padding to multiplexed frames (sing-box)."),
                    toggle_setting(store, theme, settings.mux_padding, |s, v| s.mux_padding = v),
                )),
        );
    }

    card
}

/// The section that holds the core that carries the traffic.
fn core_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let state = store.read(cx);
    let settings = state.settings().cloned().unwrap_or_default();
    let core_info = state.bootstrap.as_ref().map(|b| b.core_info.clone());

    let core = settings.core_type.clone();
    let label = core_label(core.clone());

    let mut card = section_card(
        theme,
        "Core engine",
        "The proxy binary that carries your traffic.",
        None,
    );

    // The cores the user can pick.
    let mut tiles = div().flex().gap(px(8.0));
    for (id, name, description) in CORES {
        let active = core_of(id) == core;
        let tile = div()
            .flex_1()
            .flex_col()
            .gap(px(2.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if active {
                theme.primary
            } else {
                theme.hairline
            })
            .bg(if active {
                theme.primary.opacity(0.05)
            } else {
                theme.card
            })
            .p_3()
            .cursor_pointer()
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(name.to_string()),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.muted_foreground)
                    .child(description.to_string()),
            );

        let target = store.clone();
        let chosen = id.to_string();
        tiles = tiles.child(
            tile.id(kit::next_id())
                .on_click(move |_event, _window, cx| {
                    target.update(cx, |store, cx| {
                        let mut next = store.settings().cloned().unwrap_or_default();
                        next.core_type = core_of(&chosen);
                        store.save_settings(next, cx);
                    });
                }),
        );
    }

    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Active proxy core"),
            )
            .child(tiles),
    );

    // What the machine holds of every core.
    let mut cores = div().flex().gap(px(12.0));
    #[allow(clippy::type_complexity)]
    let entries: [(&str, &str, bool, Option<String>, Option<String>); 3] = [
        (
            "sing-box",
            "singBox",
            core_info
                .as_ref()
                .map(|info| info.singbox.installed)
                .unwrap_or(false),
            core_info
                .as_ref()
                .and_then(|info| info.singbox.version.clone()),
            core_info
                .as_ref()
                .and_then(|info| info.singbox.path.clone()),
        ),
        (
            "xray",
            "xray",
            core_info
                .as_ref()
                .map(|info| info.xray.installed)
                .unwrap_or(false),
            core_info
                .as_ref()
                .and_then(|info| info.xray.version.clone()),
            core_info.as_ref().and_then(|info| info.xray.path.clone()),
        ),
        (
            "pattcore",
            "pattCore",
            core_info
                .as_ref()
                .map(|info| info.pattcore.installed)
                .unwrap_or(false),
            core_info
                .as_ref()
                .and_then(|info| info.pattcore.version.clone()),
            core_info
                .as_ref()
                .and_then(|info| info.pattcore.path.clone()),
        ),
    ];

    for (name, id, installed, version, path) in entries {
        let target = store.clone();
        let core_type = id.to_string();
        let mut entry = div()
            .flex_1()
            .min_w(px(180.0))
            .flex_col()
            .gap(px(8.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.field)
            .p_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(name.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if installed {
                                theme.success
                            } else {
                                theme.warning
                            })
                            .child(if installed {
                                version.clone().unwrap_or_else(|| "installed".to_string())
                            } else {
                                "not installed".to_string()
                            }),
                    ),
            );

        if let Some(path) = path {
            entry = entry.child(
                div()
                    .truncate()
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child(path),
            );
        }

        entry = entry.child(kit::button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Small,
            Some(Icon::Download),
            if installed {
                format!("Update {}", name)
            } else {
                format!("Download {}", name)
            },
            move |_event, _window, cx| {
                target.update(cx, |store, cx| {
                    store.command::<CoreInfo>(
                        "download_core",
                        json!({ "coreType": core_type }),
                        cx,
                    );
                });
            },
        ));

        cores = cores.child(entry);
    }

    card = card.child(cores);

    // The updates of the core that is in use.
    let update = LOCAL.with(|slot| slot.borrow().core_update.clone());
    let mut update_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.panel)
        .px_4()
        .py_3()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child(format!("Core updates ({})", label))
                        .when(update.is_some(), |line| {
                            line.child(kit::badge(
                                theme,
                                if update
                                    .as_ref()
                                    .map(|info| info.update_available)
                                    .unwrap_or(false)
                                {
                                    BadgeVariant::Primary
                                } else {
                                    BadgeVariant::Neutral
                                },
                                if update
                                    .as_ref()
                                    .map(|info| info.update_available)
                                    .unwrap_or(false)
                                {
                                    format!(
                                        "Update {}",
                                        update
                                            .as_ref()
                                            .and_then(|info| info.latest_version.clone())
                                            .unwrap_or_default()
                                    )
                                } else {
                                    "Up to date".to_string()
                                },
                            ))
                        }),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child(match &update {
                            Some(info) => format!(
                                "Installed: {} · Latest: {}",
                                info.installed_version.clone().unwrap_or_else(|| "none".to_string()),
                                info.latest_version.clone().unwrap_or_else(|| "unknown".to_string()),
                            ),
                            None => "Check GitHub releases and upgrade with automatic rollback on failure.".to_string(),
                        }),
                ),
        );

    let check_target = store.clone();
    let check_type = match core {
        CoreType::Xray => "xray",
        CoreType::PattCore => "pattCore",
        CoreType::SingBox => "singBox",
    }
    .to_string();
    let check_fetch = check_type.clone();
    update_row = update_row.child(
        div()
            .flex()
            .gap(px(8.0))
            .child(kit::button_with_icon(
                theme,
                ButtonVariant::Outline,
                ButtonSize::Small,
                Some(Icon::RotateCw),
                "Check updates",
                move |_event, _window, cx| {
                    check_target.update(cx, |store, cx| {
                        store.fetch::<CoreUpdateInfo, _>(
                            "check_core_update",
                            json!({ "coreType": check_fetch }),
                            |_store, answer| {
                                LOCAL.with(|slot| slot.borrow_mut().core_update = Some(answer));
                            },
                            cx,
                        );
                    });
                },
            ))
            .child({
                let target = store.clone();
                let core_type = check_type.clone();
                kit::button_with_icon(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
                    Some(Icon::Download),
                    "Upgrade with rollback",
                    move |_event, _window, cx| {
                        target.update(cx, |store, cx| {
                            store.command::<CoreInfo>(
                                "upgrade_core",
                                json!({ "coreType": core_type }),
                                cx,
                            );
                        });
                    },
                )
            }),
    );

    let target_xray = store.clone();
    if core == CoreType::Xray {
        update_row = update_row.child(kit::button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Small,
            Some(Icon::Download),
            "Install v26.6.27",
            move |_event, _window, cx| {
                target_xray.update(cx, |store, cx| {
                    store.command::<CoreInfo>(
                        "download_core",
                        json!({ "coreType": "xray", "tag": "v26.6.27" }),
                        cx,
                    );
                });
            },
        ));
    }

    card = card.child(update_row);

    // The path of the binary, when it is not the one of the service.
    let path_value = match core {
        CoreType::Xray => settings.custom_xray_path.clone(),
        CoreType::PattCore => settings.custom_pattcore_path.clone(),
        CoreType::SingBox => settings.custom_core_path.clone(),
    }
    .unwrap_or_default();

    let path_hint = match core {
        CoreType::Xray => "/usr/bin/xray",
        CoreType::PattCore => "/usr/bin/pattcore",
        CoreType::SingBox => "/usr/bin/sing-box",
    };

    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(format!("Custom {} binary path (optional)", label)),
            )
            .child(text_setting(
                store,
                theme,
                cx,
                "settings.custom_core_path",
                &path_value,
                path_hint,
                move |s, v| {
                    let value = if v.trim().is_empty() {
                        None
                    } else {
                        Some(v.clone())
                    };
                    match s.core_type {
                        CoreType::Xray => s.custom_xray_path = value,
                        CoreType::PattCore => s.custom_pattcore_path = value,
                        CoreType::SingBox => s.custom_core_path = value,
                    }
                },
            )),
    );

    card = card.child(row(
        theme,
        "Core log level",
        Some(format!("How verbose the {} logs are.", label).as_str()),
        select_setting(
            store,
            theme,
            cx,
            "settings.core_log_level",
            match settings.core_log_level {
                CoreLogLevel::Trace => "trace",
                CoreLogLevel::Debug => "debug",
                CoreLogLevel::Warn => "warn",
                CoreLogLevel::Error => "error",
                CoreLogLevel::Info => "info",
            },
            &CORE_LOG_LEVELS,
            |s, v| s.core_log_level = log_level_of(&v),
        ),
    ));

    // The configuration the core runs with.
    let mut buttons = div().flex().gap(px(8.0));
    let copy_target = store.clone();
    buttons = buttons.child(kit::button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        Some(Icon::Copy),
        "Copy JSON",
        move |_event, _window, cx| {
            let client = copy_target.read(cx).client.clone();
            let this = copy_target.clone();
            cx.spawn(async move |cx| {
                let answer = cx
                    .background_executor()
                    .spawn(async move {
                        client.command::<String>("export_active_singbox_config", json!({}))
                    })
                    .await;
                match answer {
                    Ok(text) => {
                        let holder = this.clone();
                        cx.read_entity(&holder, |_store, app| {
                            app.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        });
                        this.update(cx, |store, cx| {
                            store.toast(
                                "Active JSON copied to the clipboard".to_string(),
                                ToastKind::Success,
                            );
                            cx.notify();
                        });
                    }
                    Err(error) => {
                        this.update(cx, |store, cx| {
                            store.toast(error.message, ToastKind::Error);
                            cx.notify();
                        });
                    }
                }
            })
            .detach();
        },
    ));
    let preview_target = store.clone();
    buttons = buttons.child(kit::button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        Some(Icon::Eye),
        "Preview JSON",
        move |_event, _window, cx| {
            preview_target.update(cx, |store, cx| {
                store.fetch::<String, _>(
                    "export_active_singbox_config",
                    json!({}),
                    |_store, answer| {
                        LOCAL.with(|slot| slot.borrow_mut().config = Some(answer.clone()));
                    },
                    cx,
                );
            });
        },
    ));
    card = card.child(buttons);

    let config = LOCAL.with(|slot| slot.borrow().config.clone());
    if let Some(config) = config {
        card = card.child(
            div()
                .max_h(px(320.0))
                .id(kit::next_id())
                .overflow_y_scroll()
                .rounded(px(8.0))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.field)
                .p_4()
                .font_family(FONT_MONO)
                .text_size(px(11.0))
                .text_color(theme.foreground)
                .child(config),
        );
    }

    card
}

/// The section that holds the background service and how it starts.
fn service_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let service = LOCAL.with(|slot| slot.borrow().service.clone());
    let url = store.read(cx).server_url.clone();

    let mark = service.as_ref().map(|status| {
        kit::badge(
            theme,
            if status.active {
                BadgeVariant::Success
            } else {
                BadgeVariant::Neutral
            },
            if status.active { "Running" } else { "Stopped" },
        )
    });

    let mut card = section_card(
        theme,
        "Service & boot",
        "The luminad background service and how it starts.",
        mark,
    );

    let enabled = service
        .as_ref()
        .map(|status| status.enabled)
        .unwrap_or(false);
    let switch = {
        let target = store.clone();
        kit::switch(theme, enabled, move |_event, _window, cx| {
            target.update(cx, |store, cx| {
                let enabled = LOCAL
                    .with(|slot| slot.borrow().service.clone())
                    .map(|status| !status.enabled)
                    .unwrap_or(true);
                store.fetch::<ServiceStatus, _>(
                    "set_start_on_boot",
                    json!({ "enabled": enabled }),
                    |_store, answer| {
                        LOCAL.with(|slot| slot.borrow_mut().service = Some(answer));
                    },
                    cx,
                );
            });
        })
    };

    card = card.child(group(
        theme,
        vec![row(
            theme,
            "Start the service on boot",
            Some(
                "Runs luminad.service in the background at login, without launching the interface.",
            ),
            switch,
        )],
    ));

    // The service of the machine, and the client itself. These are calls on
    // this machine, not on the service of another one.
    let mut controls = div().flex().flex_wrap().gap(px(8.0));

    {
        let target = store.clone();
        controls = controls.child(kit::button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Default,
            Some(Icon::Play),
            "Start service",
            move |_event, _window, cx| {
                target.update(cx, |store, cx| {
                    store.local(
                        crate::app::service::start,
                        |_store, answer| {
                            if let Ok(status) = answer {
                                LOCAL.with(|slot| slot.borrow_mut().service = Some(status));
                            }
                        },
                        cx,
                    );
                });
            },
        ));
    }

    {
        let target = store.clone();
        controls = controls.child(kit::button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Default,
            Some(Icon::RotateCw),
            "Restart",
            move |_event, _window, cx| {
                target.update(cx, |store, cx| {
                    store.local(
                        crate::app::service::restart,
                        |_store, answer| {
                            if let Ok(status) = answer {
                                LOCAL.with(|slot| slot.borrow_mut().service = Some(status));
                            }
                        },
                        cx,
                    );
                });
            },
        ));
    }

    {
        let target = store.clone();
        controls = controls.child(kit::button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Default,
            Some(Icon::Ban),
            "Stop service",
            move |_event, _window, cx| {
                target.update(cx, |store, cx| {
                    store.local(
                        crate::app::service::stop,
                        |_store, answer| {
                            if let Ok(status) = answer {
                                LOCAL.with(|slot| slot.borrow_mut().service = Some(status));
                            }
                        },
                        cx,
                    );
                });
            },
        ));
    }

    let autostart = LOCAL.with(|slot| slot.borrow().autostart.clone());
    let autostart_enabled = autostart
        .as_ref()
        .map(|status| status.enabled)
        .unwrap_or(false);
    let autostart_switch = {
        let target = store.clone();
        kit::switch(theme, autostart_enabled, move |_event, _window, cx| {
            target.update(cx, |store, cx| {
                let enabled = LOCAL
                    .with(|slot| slot.borrow().autostart.clone())
                    .map(|status| !status.enabled)
                    .unwrap_or(true);
                store.local(
                    move || crate::app::service::set_autostart_enabled(enabled),
                    |_store, answer| {
                        if let Ok(status) = answer {
                            LOCAL.with(|slot| slot.borrow_mut().autostart = Some(status));
                        }
                    },
                    cx,
                );
            });
        })
    };

    card = card.child(group(
        theme,
        vec![row(
            theme,
            "Start the app on boot",
            Some("Launches Lumina in the tray when you log in."),
            autostart_switch,
        )],
    ));

    card = card.child(controls);

    // The address of the service.
    let draft = LOCAL.with(|slot| slot.borrow().drafts.get("settings.server_url").cloned());
    let shown = draft.unwrap_or_else(|| url.clone());
    let endpoint = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child("Service endpoint address"),
        )
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child({
                    let target = store.clone();
                    let focus = focus_for(cx, "settings.server_url");
                    div().flex_1().child(input(
                        theme,
                        &shown,
                        "http://127.0.0.1:17420",
                        &focus,
                        move |next, _window, cx| {
                            LOCAL.with(|slot| {
                                slot.borrow_mut()
                                    .drafts
                                    .insert("settings.server_url".to_string(), next.clone());
                            });
                            target.update(cx, |_store, cx| cx.notify());
                        },
                    ))
                })
                .child({
                    let target = store.clone();
                    kit::button(
                        theme,
                        ButtonVariant::Outline,
                        ButtonSize::Default,
                        "Reconnect",
                        move |_event, _window, cx| {
                            let address = LOCAL
                                .with(|slot| {
                                    slot.borrow().drafts.get("settings.server_url").cloned()
                                })
                                .unwrap_or_default();
                            target.update(cx, |store, cx| {
                                store.set_server_url(&address, cx);
                            });
                        },
                    )
                }),
        );

    card.child(endpoint)
}

/// The section that holds the login protection.
fn security_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let auth = store.read(cx).auth.clone();
    let local = LOCAL.with(|slot| slot.borrow().clone());

    let mut card = section_card(
        theme,
        "Security & login",
        "Protect remote or server deployments with a password.",
        None,
    );

    let enabled = auth.as_ref().map(|status| status.enabled).unwrap_or(false);

    if !enabled {
        card = card.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .child(
                    "Lumina protects its API with a password, stored with PBKDF2-SHA256 and a brute-force lockout.",
                ),
        );

        let username = if local.auth_username.is_empty() {
            "admin".to_string()
        } else {
            local.auth_username.clone()
        };

        card = card.child(
            div()
                .flex()
                .gap(px(12.0))
                .child({
                    let target = store.clone();
                    let focus = focus_for(cx, "settings.auth_username");
                    div()
                        .flex_1()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Username"),
                        )
                        .child(input(
                            theme,
                            &username,
                            "admin",
                            &focus,
                            move |next, _window, cx| {
                                LOCAL.with(|slot| slot.borrow_mut().auth_username = next);
                                target.update(cx, |_store, cx| cx.notify());
                            },
                        ))
                })
                .child({
                    let target = store.clone();
                    let focus = focus_for(cx, "settings.new_password");
                    div()
                        .flex_1()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("New password"),
                        )
                        .child(masked_input(
                            theme,
                            &local.new_password,
                            "At least 6 characters",
                            &focus,
                            move |next, _window, cx| {
                                LOCAL.with(|slot| slot.borrow_mut().new_password = next);
                                target.update(cx, |_store, cx| cx.notify());
                            },
                        ))
                })
                .child({
                    let target = store.clone();
                    let focus = focus_for(cx, "settings.confirm_password");
                    div()
                        .flex_1()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Confirm password"),
                        )
                        .child(masked_input(
                            theme,
                            &local.confirm_password,
                            "Repeat the password",
                            &focus,
                            move |next, _window, cx| {
                                LOCAL.with(|slot| slot.borrow_mut().confirm_password = next);
                                target.update(cx, |_store, cx| cx.notify());
                            },
                        ))
                }),
        );

        let target = store.clone();
        card = card.child(div().flex().child(kit::button_with_icon(
            theme,
            ButtonVariant::Default,
            ButtonSize::Default,
            Some(Icon::Key),
            "Enable login protection",
            move |_event, _window, cx| {
                let username = LOCAL
                    .with(|slot| slot.borrow().auth_username.clone())
                    .trim()
                    .to_string();
                let password = LOCAL.with(|slot| slot.borrow().new_password.clone());
                let confirm = LOCAL.with(|slot| slot.borrow().confirm_password.clone());
                if password.len() < 6 {
                    target.update(cx, |store, _cx| {
                        store.toast(
                            "Password must be at least 6 characters".to_string(),
                            ToastKind::Error,
                        );
                    });
                    return;
                }
                if password != confirm {
                    target.update(cx, |store, _cx| {
                        store.toast("Passwords do not match".to_string(), ToastKind::Error);
                    });
                    return;
                }
                let username = if username.is_empty() {
                    "admin".to_string()
                } else {
                    username
                };
                auth_request(
                    &target,
                    "/api/auth/set-password",
                    json!({ "username": username, "password": password }),
                    cx,
                );
                target.update(cx, |_store, cx| {
                    LOCAL.with(|slot| {
                        let mut slot = slot.borrow_mut();
                        slot.new_password.clear();
                        slot.confirm_password.clear();
                    });
                    cx.notify();
                });
            },
        )));

        return card;
    }

    let username = auth
        .as_ref()
        .and_then(|status| status.username.clone())
        .unwrap_or_else(|| "admin".to_string());

    let s_logout = store.clone();
    card = card.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "Signed in as {}. Login protection is active.",
                        username
                    )),
            )
            .child(kit::button_with_icon(
                theme,
                ButtonVariant::Outline,
                ButtonSize::ExtraSmall,
                Some(Icon::Power),
                "Sign out",
                move |_, _, cx| {
                    s_logout.update(cx, |s, cx| s.logout(cx));
                },
            )),
    );

    // The password that is in use.
    let fields = div()
        .flex()
        .gap(px(12.0))
        .child({
            let target = store.clone();
            let focus = focus_for(cx, "settings.current_password");
            div()
                .flex_1()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Current password"),
                )
                .child(masked_input(
                    theme,
                    &local.current_password,
                    "",
                    &focus,
                    move |next, _window, cx| {
                        LOCAL.with(|slot| slot.borrow_mut().current_password = next);
                        target.update(cx, |_store, cx| cx.notify());
                    },
                ))
        })
        .child({
            let target = store.clone();
            let focus = focus_for(cx, "settings.new_password");
            div()
                .flex_1()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("New password"),
                )
                .child(masked_input(
                    theme,
                    &local.new_password,
                    "",
                    &focus,
                    move |next, _window, cx| {
                        LOCAL.with(|slot| slot.borrow_mut().new_password = next);
                        target.update(cx, |_store, cx| cx.notify());
                    },
                ))
        })
        .child({
            let target = store.clone();
            let focus = focus_for(cx, "settings.confirm_password");
            div()
                .flex_1()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Confirm new password"),
                )
                .child(masked_input(
                    theme,
                    &local.confirm_password,
                    "",
                    &focus,
                    move |next, _window, cx| {
                        LOCAL.with(|slot| slot.borrow_mut().confirm_password = next);
                        target.update(cx, |_store, cx| cx.notify());
                    },
                ))
        });

    let target = store.clone();
    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .border_t_1()
            .border_color(theme.hairline)
            .pt(px(20.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child("Change the password"),
            )
            .child(fields)
            .child(div().flex().child(kit::button_with_icon(
                theme,
                ButtonVariant::Outline,
                ButtonSize::Default,
                Some(Icon::Key),
                "Update the password",
                move |_event, _window, cx| {
                    let current = LOCAL.with(|slot| slot.borrow().current_password.clone());
                    let password = LOCAL.with(|slot| slot.borrow().new_password.clone());
                    let confirm = LOCAL.with(|slot| slot.borrow().confirm_password.clone());
                    if password.len() < 6 {
                        target.update(cx, |store, _cx| {
                            store.toast(
                                "New password must be at least 6 characters".to_string(),
                                ToastKind::Error,
                            );
                        });
                        return;
                    }
                    if password != confirm {
                        target.update(cx, |store, _cx| {
                            store.toast("New passwords do not match".to_string(), ToastKind::Error);
                        });
                        return;
                    }
                    auth_request(
                        &target,
                        "/api/auth/change-password",
                        json!({ "currentPassword": current, "newPassword": password }),
                        cx,
                    );
                    target.update(cx, |_store, cx| {
                        LOCAL.with(|slot| {
                            let mut slot = slot.borrow_mut();
                            slot.current_password.clear();
                            slot.new_password.clear();
                            slot.confirm_password.clear();
                        });
                        cx.notify();
                    });
                },
            ))),
    );

    // The protection that is turned off.
    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .border_t_1()
            .border_color(theme.hairline)
            .pt(px(20.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child("Disable login protection"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child({
                        let target = store.clone();
                        let focus = focus_for(cx, "settings.disable_password");
                        div().flex_1().child(masked_input(
                            theme,
                            &local.disable_password,
                            "Enter the current password to disable it",
                            &focus,
                            move |next, _window, cx| {
                                LOCAL.with(|slot| slot.borrow_mut().disable_password = next);
                                target.update(cx, |_store, cx| cx.notify());
                            },
                        ))
                    })
                    .child({
                        let target = store.clone();
                        kit::button_with_icon(
                            theme,
                            ButtonVariant::Outline,
                            ButtonSize::Default,
                            Some(Icon::Power),
                            "Disable",
                            move |_event, _window, cx| {
                                let password =
                                    LOCAL.with(|slot| slot.borrow().disable_password.clone());
                                if password.is_empty() {
                                    return;
                                }
                                auth_request(
                                    &target,
                                    "/api/auth/disable",
                                    json!({ "currentPassword": password }),
                                    cx,
                                );
                            },
                        )
                    }),
            ),
    );

    card
}

/// Sends one request to the login protection of the service.
fn auth_request(store: &Entity<Store>, path: &str, body: serde_json::Value, cx: &mut App) {
    let path = path.to_string();
    let base = store.read(cx).server_url.clone();
    let token = store.read(cx).client.token().map(|token| token.to_string());
    let this = store.clone();

    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move {
                let client = reqwest::blocking::Client::new();
                let mut request = client
                    .post(format!("{}{}", base.trim_end_matches('/'), path))
                    .json(&body);
                if let Some(token) = token {
                    request = request.bearer_auth(token);
                }
                request
                    .send()
                    .map(|response| response.status().as_u16())
                    .map_err(|error| error.to_string())
            })
            .await;

        this.update(cx, |store, cx| {
            match result {
                Ok(status) if status < 400 => {
                    store.toast(
                        "The login protection was updated".to_string(),
                        ToastKind::Success,
                    );
                }
                Ok(status) => store.toast(
                    format!("The service refused the request ({})", status),
                    ToastKind::Error,
                ),
                Err(error) => store.toast(error, ToastKind::Error),
            }
            cx.notify();
        });
    })
    .detach();
}

/// Wi-Fi auto-switch rules section.
fn wifi_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let mut card = section_card(
        theme,
        "Wi-Fi auto-switch rules",
        "Automatically connect, disconnect, or switch Setup when joining a Wi-Fi SSID.",
        Some(kit::badge(theme, BadgeVariant::Neutral, "SSID")),
    );

    let state = store.read(cx);
    let settings = state.settings().cloned().unwrap_or_default();
    let setups = state
        .bootstrap
        .as_ref()
        .map(|b| b.setups.clone())
        .unwrap_or_default();
    let open_menu = state.page.open_menu.clone();
    let local = LOCAL.with(|slot| slot.borrow().clone());
    let draft_action = if local.wifi_action.is_empty() {
        "connect".to_string()
    } else {
        local.wifi_action.clone()
    };

    let s_probe = store.clone();
    card = card.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.background)
            .px_3()
            .py_2()
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.foreground)
                    .child(format!(
                        "Current Wi-Fi: {}",
                        local
                            .current_ssid
                            .clone()
                            .unwrap_or_else(|| "Unknown (click Detect)".to_string())
                    )),
            )
            .child(kit::button_with_icon(
                theme,
                ButtonVariant::Outline,
                ButtonSize::ExtraSmall,
                Some(Icon::Wifi),
                "Detect SSID",
                move |_, _, cx| {
                    s_probe.update(cx, |s, cx| {
                        s.fetch::<Value, _>(
                            "get_current_network",
                            json!({}),
                            |_, val| {
                                let ssid = val
                                    .get("ssid")
                                    .and_then(Value::as_str)
                                    .map(String::from);
                                LOCAL.with(|slot| {
                                    let mut st = slot.borrow_mut();
                                    st.current_ssid = ssid.clone();
                                    if st.wifi_ssid.is_empty() {
                                        if let Some(s) = ssid {
                                            st.wifi_ssid = s;
                                        }
                                    }
                                });
                            },
                            cx,
                        );
                    });
                },
            )),
    );

    // Add rule form
    let ssid_focus = focus_for(cx, "settings.wifi_ssid");
    let s_ssid = store.clone();
    let s_act_t = store.clone();
    let s_act_p = store.clone();
    let action_opts = vec![
        SelectOption::new("connect", "Connect"),
        SelectOption::new("disconnect", "Disconnect"),
        SelectOption::new("switchSetup", "Switch setup"),
    ];
    let action_lbl = match draft_action.as_str() {
        "disconnect" => "Disconnect",
        "switchSetup" => "Switch setup",
        _ => "Connect",
    };

    let mut form = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(div().flex_1().min_w(px(160.0)).child(input(
            theme,
            &local.wifi_ssid,
            "Wi-Fi SSID or pattern (*)",
            &ssid_focus,
            move |val, _, cx| {
                LOCAL.with(|slot| slot.borrow_mut().wifi_ssid = val);
                s_ssid.update(cx, |_, cx| cx.notify());
            },
        )))
        .child(div().w(px(150.0)).child(kit::select_field(
            theme,
            action_lbl,
            &action_opts,
            open_menu.as_deref() == Some("wifi_action"),
            move |_, _, cx| {
                s_act_t.update(cx, |s, cx| {
                    s.page.open_menu = if s.page.open_menu.as_deref() == Some("wifi_action") {
                        None
                    } else {
                        Some("wifi_action".to_string())
                    };
                    cx.notify();
                });
            },
            move |val, _, cx| {
                LOCAL.with(|slot| slot.borrow_mut().wifi_action = val);
                s_act_p.update(cx, |s, cx| {
                    s.page.open_menu = None;
                    cx.notify();
                });
            },
        )));

    if draft_action == "switchSetup" && !setups.is_empty() {
        let setup_opts: Vec<SelectOption> = setups
            .iter()
            .map(|s| SelectOption::new(&s.setup.id, &s.setup.name))
            .collect();
        let chosen_id = local
            .wifi_setup_id
            .clone()
            .unwrap_or_else(|| setups[0].setup.id.clone());
        let chosen_lbl = setups
            .iter()
            .find(|s| s.setup.id == chosen_id)
            .map(|s| s.setup.name.clone())
            .unwrap_or_else(|| "Select setup".to_string());
        let s_st = store.clone();
        let s_sp = store.clone();
        form = form.child(div().w(px(160.0)).child(kit::select_field(
            theme,
            &chosen_lbl,
            &setup_opts,
            open_menu.as_deref() == Some("wifi_setup"),
            move |_, _, cx| {
                s_st.update(cx, |s, cx| {
                    s.page.open_menu = if s.page.open_menu.as_deref() == Some("wifi_setup") {
                        None
                    } else {
                        Some("wifi_setup".to_string())
                    };
                    cx.notify();
                });
            },
            move |val, _, cx| {
                LOCAL.with(|slot| slot.borrow_mut().wifi_setup_id = Some(val));
                s_sp.update(cx, |s, cx| {
                    s.page.open_menu = None;
                    cx.notify();
                });
            },
        )));
    }

    let s_add_rule = store.clone();
    form = form.child(kit::button_with_icon(
        theme,
        ButtonVariant::Default,
        ButtonSize::Small,
        Some(Icon::Plus),
        "Add rule",
        move |_, _, cx| {
            let (ssid, action, sid) = LOCAL.with(|slot| {
                let st = slot.borrow();
                (
                    st.wifi_ssid.trim().to_string(),
                    if st.wifi_action.is_empty() {
                        "connect".to_string()
                    } else {
                        st.wifi_action.clone()
                    },
                    st.wifi_setup_id.clone(),
                )
            });
            if ssid.is_empty() {
                return;
            }
            s_add_rule.update(cx, |s, cx| {
                if let Some(mut next) = s.settings().cloned() {
                    let setup_id = if action == "switchSetup" {
                        sid.or_else(|| {
                            s.bootstrap
                                .as_ref()
                                .and_then(|b| b.setups.first().map(|sv| sv.setup.id.clone()))
                        })
                    } else {
                        None
                    };
                    next.network_rules.push(NetworkRule {
                        id: format!("wifi-{}", next.network_rules.len() + 1),
                        enabled: true,
                        ssid_pattern: ssid,
                        action,
                        setup_id,
                    });
                    LOCAL.with(|slot| slot.borrow_mut().wifi_ssid.clear());
                    s.save_settings(next, cx);
                }
            });
        },
    ));
    card = card.child(form);

    if settings.network_rules.is_empty() {
        card = card.child(
            div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("No Wi-Fi rules configured."),
        );
    } else {
        let mut rows_col = div().flex().flex_col().gap_2();
        for (idx, rule) in settings.network_rules.iter().enumerate() {
            let s_tog = store.clone();
            let s_del = store.clone();
            let desc = match rule.action.as_str() {
                "disconnect" => "Disconnect tunnel".to_string(),
                "switchSetup" => format!(
                    "Switch to {}",
                    rule.setup_id
                        .as_deref()
                        .and_then(|id| setups.iter().find(|sv| sv.setup.id == id))
                        .map(|sv| sv.setup.name.as_str())
                        .unwrap_or("setup")
                ),
                _ => "Connect tunnel".to_string(),
            };
            rows_col = rows_col.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(theme.hairline)
                    .bg(theme.background)
                    .px_3()
                    .py_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_family(FONT_MONO)
                                    .text_size(px(12.5))
                                    .text_color(theme.foreground)
                                    .child(rule.ssid_pattern.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme.muted_foreground)
                                    .child(desc),
                            ),
                    )
                    .child(kit::switch(theme, rule.enabled, move |_, _, cx| {
                        s_tog.update(cx, |s, cx| {
                            if let Some(mut next) = s.settings().cloned() {
                                if let Some(r) = next.network_rules.get_mut(idx) {
                                    r.enabled = !r.enabled;
                                }
                                s.save_settings(next, cx);
                            }
                        });
                    }))
                    .child(kit::icon_button(
                        theme,
                        ButtonVariant::Ghost,
                        ButtonSize::IconSmall,
                        Icon::Trash2,
                        move |_, _, cx| {
                            s_del.update(cx, |s, cx| {
                                if let Some(mut next) = s.settings().cloned() {
                                    if idx < next.network_rules.len() {
                                        next.network_rules.remove(idx);
                                        s.save_settings(next, cx);
                                    }
                                }
                            });
                        },
                    )),
            );
        }
        card = card.child(rows_col);
    }

    card
}

/// Encrypted or plain `.lumina` full backup export & restore section.
fn backup_section(store: &Entity<Store>, theme: &Theme, cx: &App) -> Div {
    let mut card = section_card(
        theme,
        "Backup & restore",
        "Export or restore profiles, setups, routing rules, groups, and settings as a .lumina archive.",
        Some(kit::badge(theme, BadgeVariant::Neutral, ".lumina")),
    );

    let pass = LOCAL.with(|slot| slot.borrow().backup_password.clone());
    let pass_focus = focus_for(cx, "settings.backup_password");
    let s_pass = store.clone();

    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Backup passphrase (optional)"),
            )
            .child(masked_input(
                theme,
                &pass,
                "Leave blank for unencrypted JSON, or enter a password for AES-256-GCM",
                &pass_focus,
                move |val, _, cx| {
                    LOCAL.with(|slot| slot.borrow_mut().backup_password = val);
                    s_pass.update(cx, |_, cx| cx.notify());
                },
            )),
    );

    let s_exp = store.clone();
    let s_imp = store.clone();

    card = card.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(kit::button_with_icon(
                theme,
                ButtonVariant::Default,
                ButtonSize::Small,
                Some(Icon::Download),
                "Export backup...",
                move |_, _, cx| {
                    let client = s_exp.read(cx).client.clone();
                    let password = LOCAL.with(|slot| slot.borrow().backup_password.clone());
                    let dir = dirs::download_dir()
                        .or_else(dirs::home_dir)
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    let rx = cx.prompt_for_new_path(&dir, Some("lumina-backup.lumina"));
                    let this = s_exp.clone();
                    cx.spawn(async move |cx| {
                        let Ok(Ok(Some(path))) = rx.await else { return };
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                let bundle = client
                                    .command::<Value>("export_backup", json!({}))
                                    .map_err(|e| e.message)?;
                                let envelope = encode_backup_envelope(&bundle, &password)?;
                                std::fs::write(&path, envelope).map_err(|e| e.to_string())?;
                                Ok::<(), String>(())
                            })
                            .await;
                        let _ = this.update(cx, |s, cx| match res {
                            Ok(()) => {
                                s.toast_auto("Backup exported".to_string(), ToastKind::Success, cx)
                            }
                            Err(e) => s.toast_auto(e, ToastKind::Error, cx),
                        });
                    })
                    .detach();
                },
            ))
            .child(kit::button_with_icon(
                theme,
                ButtonVariant::Outline,
                ButtonSize::Small,
                Some(Icon::Upload),
                "Restore backup...",
                move |_, _, cx| {
                    let client = s_imp.read(cx).client.clone();
                    let password = LOCAL.with(|slot| slot.borrow().backup_password.clone());
                    let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                        files: true,
                        directories: false,
                        multiple: false,
                        prompt: Some("Select .lumina backup file".into()),
                    });
                    let this = s_imp.clone();
                    cx.spawn(async move |cx| {
                        let Ok(Ok(Some(mut paths))) = rx.await else { return };
                        let Some(path) = paths.pop() else { return };
                        let res = cx
                            .background_executor()
                            .spawn(async move {
                                let text =
                                    std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                                let bundle = decode_backup_envelope(&text, &password)?;
                                client
                                    .command::<Value>("import_backup", json!({ "bundle": bundle }))
                                    .map_err(|e| e.message)?;
                                Ok::<(), String>(())
                            })
                            .await;
                        let _ = this.update(cx, |s, cx| match res {
                            Ok(()) => {
                                s.refresh(cx);
                                s.toast_auto(
                                    "Backup restored successfully".to_string(),
                                    ToastKind::Success,
                                    cx,
                                );
                            }
                            Err(e) => s.toast_auto(e, ToastKind::Error, cx),
                        });
                    })
                    .detach();
                },
            )),
    );

    card
}

fn encode_backup_envelope(bundle: &Value, password: &str) -> Result<String, String> {
    let trimmed = password.trim();
    if trimmed.is_empty() {
        let plain = json!({
            "format": "lumina-backup-v1",
            "encrypted": false,
            "bundle": bundle,
        });
        return serde_json::to_string_pretty(&plain).map_err(|e| e.to_string());
    }
    let mut salt = [0u8; 16];
    let mut iv = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut iv);
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(trimmed.as_bytes(), &salt, 600_000, &mut key);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let plaintext = serde_json::to_vec(bundle).map_err(|e| e.to_string())?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&iv), plaintext.as_ref())
        .map_err(|e| format!("Encryption failed: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD;
    let env = json!({
        "format": "lumina-backup-v1",
        "encrypted": true,
        "salt": b64.encode(salt),
        "iv": b64.encode(iv),
        "ciphertext": b64.encode(ciphertext),
    });
    serde_json::to_string_pretty(&env).map_err(|e| e.to_string())
}

fn decode_backup_envelope(raw: &str, password: &str) -> Result<Value, String> {
    let val: Value = serde_json::from_str(raw).map_err(|e| format!("Invalid backup file: {e}"))?;
    if val.get("format").and_then(Value::as_str) != Some("lumina-backup-v1") {
        // Support direct un-enveloped BackupBundle JSON if provided
        if val.get("profiles").is_some() && val.get("setups").is_some() {
            return Ok(val);
        }
        return Err("Unsupported backup format.".to_string());
    }
    if val.get("encrypted").and_then(Value::as_bool) != Some(true) {
        return val
            .get("bundle")
            .cloned()
            .ok_or_else(|| "Backup envelope missing bundle.".to_string());
    }
    let trimmed = password.trim();
    if trimmed.is_empty() {
        return Err("This backup is encrypted. Enter the passphrase first.".to_string());
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let salt = b64
        .decode(val.get("salt").and_then(Value::as_str).unwrap_or_default())
        .map_err(|_| "Corrupt salt in backup.".to_string())?;
    let iv = b64
        .decode(val.get("iv").and_then(Value::as_str).unwrap_or_default())
        .map_err(|_| "Corrupt IV in backup.".to_string())?;
    let ciphertext = b64
        .decode(
            val.get("ciphertext")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        )
        .map_err(|_| "Corrupt ciphertext in backup.".to_string())?;
    if iv.len() != 12 {
        return Err("Invalid AES-GCM IV length.".to_string());
    }
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(trimmed.as_bytes(), &salt, 600_000, &mut key);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let plain = cipher
        .decrypt(Nonce::from_slice(&iv), ciphertext.as_ref())
        .map_err(|_| "Wrong passphrase or corrupted backup.".to_string())?;
    serde_json::from_slice(&plain).map_err(|e| format!("Corrupt decrypted bundle: {e}"))
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let section = current_section();
    let narrow = window.viewport_size().width < px(1080.0);

    // The index of the sections, on the left (or wrapped bar on narrow windows).
    let mut index = if narrow {
        div().flex().flex_wrap().gap(px(4.0)).w_full()
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .w(px(180.0))
            .flex_none()
    };
    for (id, label) in SECTIONS {
        let active = section == id;
        let mut button = div()
            .rounded(px(6.0))
            .px(px(10.0))
            .py(px(6.0))
            .text_size(px(13.0))
            .font_weight(if active {
                gpui::FontWeight::MEDIUM
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(if active {
                theme.accent_foreground
            } else {
                theme.muted_foreground
            })
            .bg(if active { theme.accent } else { theme.canvas })
            .hover(|style| style.text_color(theme.foreground))
            .cursor_pointer()
            .child(label.to_string());
        if !narrow {
            button = button.w_full();
        }

        let target = store.clone();
        let owned = id.to_string();
        index = index.child(
            button
                .id(kit::next_id())
                .on_click(move |_event, _window, cx| {
                    LOCAL.with(|slot| slot.borrow_mut().section = owned.clone());
                    target.update(cx, |store, cx| {
                        // The sections that show what the service holds read it when
                        // they are opened.
                        match owned.as_str() {
                            "service" => {
                                store.fetch::<ServiceStatus, _>(
                                    "get_service_status",
                                    json!({}),
                                    |_store, answer| {
                                        LOCAL.with(|slot| slot.borrow_mut().service = Some(answer));
                                    },
                                    cx,
                                );
                            }
                            "inbound" => {
                                store.fetch::<KillSwitchStatus, _>(
                                    "get_kill_switch_status",
                                    json!({}),
                                    |_store, answer| {
                                        LOCAL.with(|slot| {
                                            slot.borrow_mut().kill_switch = Some(answer)
                                        });
                                    },
                                    cx,
                                );
                            }
                            "wifi" => {
                                store.fetch::<Value, _>(
                                    "get_current_network",
                                    json!({}),
                                    |_store, val| {
                                        let ssid = val
                                            .get("ssid")
                                            .and_then(Value::as_str)
                                            .map(String::from);
                                        LOCAL.with(|slot| slot.borrow_mut().current_ssid = ssid);
                                    },
                                    cx,
                                );
                            }
                            _ => {}
                        }
                        cx.notify();
                    });
                }),
        );
    }

    // Stack sections starting from the selected one so scrolling reaches everything cleanly.
    const ORDER: [&str; 10] = [
        "general",
        "performance",
        "inbound",
        "connection",
        "dns",
        "core",
        "service",
        "security",
        "backup",
        "wifi",
    ];
    let start_idx = ORDER.iter().position(|&k| k == section.as_str()).unwrap_or(0);
    let mut content = div().flex().flex_col().gap_6();
    for key in &ORDER[start_idx..] {
        let card = match *key {
            "performance" => performance_section(store, theme, cx),
            "inbound" => inbound_section(store, theme, cx),
            "connection" => connection_section(store, theme, cx),
            "dns" => dns_section(store, theme, cx),
            "core" => core_section(store, theme, cx),
            "service" => service_section(store, theme, cx),
            "security" => security_section(store, theme, cx),
            "backup" => backup_section(store, theme, cx),
            "wifi" => wifi_section(store, theme, cx),
            _ => general_section(store, theme, cx),
        };
        content = content.child(card);
    }

    let actions = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .text_size(px(13.0))
        .text_color(theme.muted_foreground)
        .child(kit::icon(Icon::Check, 14.0, theme.muted_foreground))
        .child("All saved");

    let header = kit::page_header(
        theme,
        "Settings",
        Some("Appearance, DNS, TLS tricks and the proxy core.".to_string()),
        Some(actions),
    );

    let layout = if narrow {
        div().flex().flex_col().gap(px(16.0))
    } else {
        div().flex().gap(px(24.0))
    };

    let body = div()
        .flex_1()
        .p_4()
        .id(kit::next_id())
        .overflow_y_scroll()
        .child(
            layout
                .mx_auto()
                .w_full()
                .max_w(px(1152.0))
                .child(index)
                .child(div().flex_1().min_w_0().child(content)),
        );

    div().flex().flex_col().h_full().child(header).child(body)
}
