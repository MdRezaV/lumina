//! The page that lists the live connections of the core.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::div;
use gpui::prelude::*;
use gpui::{App, Div, Entity, Window, px};
use lumina_core::models::{
    ActiveConnection, ActiveConnectionsSnapshot, ConnectionStatus, CoreType, SetupView,
};
use serde_json::json;

use crate::app::format::format_bytes;
use crate::app::store::Store;
use crate::theme::{Theme, FONT_MONO};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    button_with_icon, card, icon, page_header, select_field, status_chip, ButtonSize, ButtonVariant,
    SelectOption,
};

/// How often the page asks the service for new connections.
const POLL: Duration = Duration::from_millis(1500);

/// The state the page keeps between the frames.
#[derive(Default)]
struct Local {
    /// The menu that is open.
    open: Option<String>,
    /// The setup the page is about.
    setup_id: Option<String>,
    /// Whether the page stopped asking for new connections.
    paused: bool,
    /// The view the page shows: "live" or "breakdown".
    view: String,
    /// The order of the live list.
    sort: String,
    /// When the page last asked the service.
    asked_at: Option<Instant>,
    /// The answer of the last direct ask, the setup it belongs to and
    /// when it came.
    drawn: Option<(Instant, String, Option<ActiveConnectionsSnapshot>)>,
    /// The setup the answer in the store belongs to.
    store_setup: Option<String>,
    /// When the last direct ask failed.
    failed_at: Option<Instant>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, _window: &mut Window, cx: &mut App) -> Div {
    let (setups, stored, search, focus, status) = {
        let state = store.read(cx);
        (
            state
                .bootstrap
                .as_ref()
                .map(|state| state.setups.clone())
                .unwrap_or_default(),
            state.connections.clone(),
            state.page.connection_search.clone(),
            state.focus.connection_search.clone(),
            state.status().to_string(),
        )
    };

    // The setup the page is about.
    let setup_id = pick_setup(&setups);

    // The snapshot the page shows: the one the store keeps, when it belongs
    // to this setup, or a fresh ask.
    let kept = LOCAL.with(|local| local.borrow().store_setup.clone()) == Some(setup_id.clone());
    let snapshot = match stored {
        Some(snapshot) if kept => Some(snapshot),
        _ => ask_snapshot(store, &setup_id, cx),
    };
    // Keep the answer of the service fresh.
    refresh(store, &setup_id, cx);

    let setup = setups.iter().find(|setup| setup.setup.id == setup_id);
    let setup_name = setup.map(|setup| setup.setup.name.clone());
    let connected = setup
        .map(|setup| setup.status == ConnectionStatus::Connected)
        .unwrap_or(false);

    // The actions of the header.
    let mut actions = div().flex().items_center().gap_2();
    actions = actions.child(status_chip(theme, &status));

    let options: Vec<SelectOption> = setups
        .iter()
        .map(|setup| SelectOption::new(setup.setup.id.clone(), setup_label(setup)))
        .collect();
    let selected_label = setup
        .map(setup_label)
        .unwrap_or_else(|| "No setup".to_string());
    let open = LOCAL.with(|local| local.borrow().open.clone()) == Some("setup".to_string());

    let picker_store = store.clone();
    let pick_store = store.clone();
    let picker = select_field(
        theme,
        &selected_label,
        &options,
        open,
        move |_event, _window, cx| {
            picker_store.update(cx, |store, cx| {
                let open = store.page.open_menu.as_deref() == Some("setup");
                store.page.open_menu = if open {
                    None
                } else {
                    Some("setup".to_string())
                };
                cx.notify();
            });
        },
        move |value, _window, cx| {
            LOCAL.with(|local| local.borrow_mut().setup_id = Some(value));
            pick_store.update(cx, |_store, cx| cx.notify());
        },
    );
    actions = actions.child(picker);

    let paused = LOCAL.with(|local| local.borrow().paused);
    let pause_store = store.clone();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Small,
        Some(if paused { Icon::Play } else { Icon::Pause }),
        if paused { "Resume" } else { "Pause" },
        move |_event, _window, cx| {
            LOCAL.with(|local| local.borrow_mut().paused = !paused);
            pause_store.update(cx, |_store, cx| cx.notify());
        },
    ));

    let refresh_store = store.clone();
    let refresh_setup = setup_id.clone();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Small,
        Some(Icon::RefreshCw),
        "Refresh",
        move |_event, _window, cx| {
            let refresh_id = refresh_setup.clone();
            refresh_store.update(cx, move |store, cx| {
                let id = refresh_id.clone();
                store.fetch::<ActiveConnectionsSnapshot, _>(
                    "get_connections",
                    json!({ "setupId": id.clone() }),
                    move |store, answer| {
                        store.connections = Some(answer);
                        LOCAL.with(|local| local.borrow_mut().store_setup = Some(id.clone()));
                    },
                    cx,
                );
            });
        },
    ));

    let close_store = store.clone();
    let close_setup = setup_id.clone();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Destructive,
        ButtonSize::Small,
        Some(Icon::Trash2),
        "Close all",
        move |_event, _window, cx| {
            close_store.update(cx, |store, cx| {
                store.command::<()>(
                    "close_all_connections",
                    json!({ "setupId": close_setup.clone() }),
                    cx,
                );
            });
        },
    ));

    let header = page_header(
        theme,
        "Connections",
        Some("Inspect live flows, matched rules, and per-host traffic.".to_string()),
        Some(actions),
    );

    // The four numbers of the tunnel.
    let flows = snapshot
        .as_ref()
        .map(|snapshot| snapshot.connections.len())
        .unwrap_or(0);
    let download = snapshot
        .as_ref()
        .map(|snapshot| snapshot.download_total)
        .unwrap_or(0);
    let upload = snapshot
        .as_ref()
        .map(|snapshot| snapshot.upload_total)
        .unwrap_or(0);
    let memory = snapshot.as_ref().and_then(|snapshot| snapshot.memory);

    let mut numbers = div().flex().gap(px(12.0)).w_full();
    numbers = numbers
        .child(number_card(
            theme,
            None,
            "Active flows",
            flows.to_string(),
        ))
        .child(number_card(
            theme,
            Some((Icon::ArrowDown, theme.success)),
            "Download total",
            format_bytes(download as f64),
        ))
        .child(number_card(
            theme,
            Some((Icon::ArrowUp, theme.muted_foreground)),
            "Upload total",
            format_bytes(upload as f64),
        ))
        .child(number_card(
            theme,
            None,
            "Core memory",
            match memory {
                Some(memory) => format_bytes(memory as f64),
                None => "-".to_string(),
            },
        ));

    // The card that holds the live flows.
    let mut body = div().flex().flex_col().gap(px(20.0)).w_full();
    body = body.child(numbers);

    let mut table_card = card(theme);
    match &snapshot {
        Some(snapshot) if !snapshot.supported => {
            table_card = table_card.child(empty_block(
                theme,
                Icon::Activity,
                &format!("Not supported on {}", core_label(&snapshot.core_type)),
                "Live socket inspection uses sing-box's Clash API. Switch to sing-box in Settings to inspect and close individual connections.",
            ));
        }
        _ if !connected => {
            table_card = table_card.child(empty_block(
                theme,
                Icon::Activity,
                "Setup is disconnected",
                &format!(
                    "Connect {} to stream active connections and traffic breakdown.",
                    setup_name.clone().unwrap_or_else(|| "this setup".to_string())
                ),
            ));
        }
        _ => {
            let connections = snapshot
                .as_ref()
                .map(|snapshot| snapshot.connections.clone())
                .unwrap_or_default();
            let filtered = filter_connections(&connections, &search);
            let view = LOCAL.with(|local| local.borrow().view.clone());
            let view = if view == "breakdown" {
                "breakdown".to_string()
            } else {
                "live".to_string()
            };

            // The two views of the card.
            let mut tabs = div().flex().items_center().gap(px(8.0));
            let live_store = store.clone();
            let breakdown_store = store.clone();
            tabs = tabs
                .child(chip(
                    theme,
                    format!("Live ({})", filtered.len()),
                    view == "live",
                    move |_event, _window, cx| {
                        LOCAL.with(|local| local.borrow_mut().view = "live".to_string());
                        live_store.update(cx, |_store, cx| cx.notify());
                    },
                ))
                .child(chip(
                    theme,
                    format!("Breakdown ({})", hosts(&connections).len()),
                    view == "breakdown",
                    move |_event, _window, cx| {
                        LOCAL.with(|local| local.borrow_mut().view = "breakdown".to_string());
                        breakdown_store.update(cx, |_store, cx| cx.notify());
                    },
                ));

            let mut head = div().flex().flex_wrap().items_center().justify_between().gap_3();
            head = head.child(tabs);
            if view == "live" {
                head = head.child(live_tools(theme, store, &focus, &search));
            }

            let mut content = div().flex().flex_col().gap(px(12.0)).mt_3();
            if view == "live" {
                content = content.child(live_table(theme, store, &filtered, &setup_id));
            } else {
                content = content.child(breakdown(theme, &connections));
            }
            table_card = table_card.child(head).child(content);
        }
    }
    body = body.child(table_card);

    div()
        .flex()
        .flex_col()
        .h_full()
        .child(header)
        .child(
            div()
                .id(crate::ui::kit::next_id())
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_4()
                .child(body),
        )
}

/// The label of a setup in the picker.
fn setup_label(setup: &SetupView) -> String {
    let name = setup.setup.name.clone();
    if setup.setup.default && !name.eq_ignore_ascii_case("default") {
        format!("{} (default)", name)
    } else {
        name
    }
}

/// The name of a core.
fn core_label(core: &CoreType) -> &'static str {
    match core {
        CoreType::SingBox => "sing-box",
        CoreType::Xray => "xray",
        CoreType::PattCore => "pattcore",
    }
}

/// The setup the page is about: the one it was told to show, or the
/// default one.
fn pick_setup(setups: &[SetupView]) -> String {
    let chosen = LOCAL.with(|local| local.borrow().setup_id.clone());
    if let Some(chosen) = chosen {
        if setups.iter().any(|setup| setup.setup.id == chosen) {
            return chosen;
        }
    }
    setups
        .iter()
        .find(|setup| setup.setup.default)
        .or_else(|| setups.first())
        .map(|setup| setup.setup.id.clone())
        .unwrap_or_default()
}

/// The connections that match the text of the search.
fn filter_connections(
    connections: &[ActiveConnection],
    search: &str,
) -> Vec<ActiveConnection> {
    let query = search.trim().to_lowercase();
    let mut filtered: Vec<ActiveConnection> = connections
        .iter()
        .filter(|connection| {
            if query.is_empty() {
                return true;
            }
            let haystack = [
                connection.host.clone(),
                connection.destination_ip.clone(),
                connection.destination_port.clone(),
                connection.process_path.clone(),
                connection.rule.clone(),
                connection.rule_payload.clone(),
                connection.chains.join(" "),
            ]
            .join(" ")
            .to_lowercase();
            haystack.contains(&query)
        })
        .cloned()
        .collect();

    let sort = LOCAL.with(|local| local.borrow().sort.clone());
    match sort.as_str() {
        "download" => filtered.sort_by(|left, right| right.download.cmp(&left.download)),
        "upload" => filtered.sort_by(|left, right| right.upload.cmp(&left.upload)),
        "host" => filtered.sort_by(|left, right| left.host.cmp(&right.host)),
        _ => filtered.sort_by(|left, right| right.start.cmp(&left.start)),
    }
    filtered
}

/// The traffic of every host.
fn hosts(connections: &[ActiveConnection]) -> Vec<(String, usize, u64, u64)> {
    let mut rows: Vec<(String, usize, u64, u64)> = Vec::new();
    for connection in connections {
        let key = if connection.host.is_empty() {
            if connection.destination_ip.is_empty() {
                "unknown".to_string()
            } else {
                connection.destination_ip.clone()
            }
        } else {
            connection.host.clone()
        };
        match rows.iter_mut().find(|row| row.0 == key) {
            Some(row) => {
                row.1 += 1;
                row.2 += connection.download;
                row.3 += connection.upload;
            }
            None => rows.push((key, 1, connection.download, connection.upload)),
        }
    }
    rows.sort_by(|left, right| {
        (right.2 + right.3)
            .cmp(&(left.2 + left.3))
    });
    rows
}

/// The traffic of every outbound chain.
fn chains(connections: &[ActiveConnection]) -> Vec<(String, usize, u64, u64)> {
    let mut rows: Vec<(String, usize, u64, u64)> = Vec::new();
    for connection in connections {
        let key = if connection.chains.is_empty() {
            "direct".to_string()
        } else {
            connection.chains.join(" -> ")
        };
        match rows.iter_mut().find(|row| row.0 == key) {
            Some(row) => {
                row.1 += 1;
                row.2 += connection.download;
                row.3 += connection.upload;
            }
            None => rows.push((key, 1, connection.download, connection.upload)),
        }
    }
    rows.sort_by(|left, right| {
        (right.2 + right.3)
            .cmp(&(left.2 + left.3))
    });
    rows
}

/// One of the four numbers of the tunnel.
fn number_card(
    theme: &Theme,
    mark: Option<(Icon, gpui::Rgba)>,
    label: &str,
    value: String,
) -> Div {
    let mut card = card(theme);
    let mut heading = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.muted_foreground);
    if let Some((mark, color)) = mark {
        heading = heading.child(icon(mark, 12.0, color));
    }
    heading = heading.child(label.to_string());
    card = card.child(heading);
    card = card.child(
        div()
            .mt(px(4.0))
            .font_family(FONT_MONO)
            .text_size(px(20.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(value),
    );
    card
}

/// The place where nothing is shown yet.
fn empty_block(theme: &Theme, mark: Icon, title: &str, description: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .py(px(48.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(40.0))
                .rounded_full()
                .bg(theme.muted)
                .child(icon(mark, 20.0, theme.muted_foreground)),
        )
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(title.to_string()),
        )
        .child(
            div()
                .max_w(px(480.0))
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .text_align(gpui::TextAlign::Center)
                .child(description.to_string()),
        )
}

/// A small choice, drawn as a chip.
fn chip(
    theme: &Theme,
    label: impl Into<String>,
    selected: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(crate::ui::kit::next_id())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(32.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(if selected { theme.primary } else { theme.border })
        .bg(if selected {
            theme.primary_soft
        } else {
            theme.background
        })
        .text_size(px(13.0))
        .font_weight(if selected {
            gpui::FontWeight::MEDIUM
        } else {
            gpui::FontWeight::NORMAL
        })
        .text_color(theme.foreground)
        .cursor_pointer()
        .child(label.into())
        .on_click(on_click)
}

/// The field the reader types into.
fn search_field(
    theme: &Theme,
    store: &Entity<Store>,
    search: &str,
    placeholder: &str,
    focus: &gpui::FocusHandle,
) -> impl IntoElement {
    let value = search.to_string();
    let current = value.clone();
    let field_store = store.clone();

    div()
        .flex()
        .flex_1()
        .min_w_0()
        .h(px(32.0))
        .rounded(px(8.0))
        .bg(theme.background)
        .border_1()
        .border_color(theme.input)
        .px_3()
        .flex()
        .items_center()
        .gap(px(8.0))
        .cursor_text()
        .track_focus(focus)
        .child(icon(Icon::Search, 14.0, theme.muted_foreground))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .child(if value.is_empty() {
                    div()
                        .text_color(theme.muted_foreground)
                        .child(placeholder.to_string())
                } else {
                    div().text_color(theme.foreground).child(value)
                }),
        )
        .id(crate::ui::kit::next_id())
        .on_key_down(move |event, _window, cx| {
            let key = event.keystroke.key.clone();
            if event.keystroke.modifiers.control || event.keystroke.modifiers.platform {
                return;
            }
            if key == "backspace" {
                let mut next = current.clone();
                next.pop();
                field_store.update(cx, |store, cx| {
                    store.page.connection_search = next;
                    cx.notify();
                });
                return;
            }
            if key == "enter" || key == "escape" || key == "tab" {
                return;
            }
            let typed = match event.keystroke.key_char.clone() {
                Some(text) => Some(text),
                None if key.chars().count() == 1 => Some(key.clone()),
                None => None,
            };
            if let Some(typed) = typed {
                let next = format!("{}{}", current, typed);
                field_store.update(cx, |store, cx| {
                    store.page.connection_search = next;
                    cx.notify();
                });
            }
        })
}

/// The search field and the order of the live list.
fn live_tools(
    theme: &Theme,
    store: &Entity<Store>,
    focus: &gpui::FocusHandle,
    search: &str,
) -> Div {
    let mut tools = div().flex().items_center().gap_2();

    let field = search_field(theme, store, search, "Filter host, rule, chain...", focus);
    tools = tools.child(div().w(px(220.0)).child(field));

    let options = vec![
        SelectOption::new("newest", "Newest"),
        SelectOption::new("download", "Most downloaded"),
        SelectOption::new("upload", "Most uploaded"),
        SelectOption::new("host", "Host A-Z"),
    ];
    let sort = LOCAL.with(|local| local.borrow().sort.clone());
    let sort = if sort.is_empty() {
        "newest".to_string()
    } else {
        sort
    };
    let label = options
        .iter()
        .find(|option| option.value == sort)
        .map(|option| option.label.clone())
        .unwrap_or_else(|| "Newest".to_string());
    let open = LOCAL.with(|local| local.borrow().open.clone()) == Some("sort".to_string());
    let sort_store = store.clone();
    let pick_store = store.clone();
    let picker = select_field(
        theme,
        &label,
        &options,
        open,
        move |_event, _window, cx| {
            sort_store.update(cx, |store, cx| {
                let open = store.page.open_menu.as_deref() == Some("sort");
                store.page.open_menu = if open {
                    None
                } else {
                    Some("sort".to_string())
                };
                cx.notify();
            });
        },
        move |value, _window, cx| {
            LOCAL.with(|local| local.borrow_mut().sort = value);
            pick_store.update(cx, |_store, cx| cx.notify());
        },
    );
    tools = tools.child(div().w(px(160.0)).child(picker));
    tools
}

/// The table of the live flows.
fn live_table(
    theme: &Theme,
    store: &Entity<Store>,
    connections: &[ActiveConnection],
    setup_id: &str,
) -> Div {
    let mut table = card(theme).gap(px(0.0)).p_0().overflow_hidden();

    let mut header = div()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(theme.hairline)
        .bg(theme.muted);
    header = header
        .child(head_cell(theme, "Destination", 0.0, true, false))
        .child(head_cell(theme, "Net", 64.0, false, false))
        .child(head_cell(theme, "Rule", 0.0, true, false))
        .child(head_cell(theme, "Chain", 0.0, true, false))
        .child(head_cell(theme, "Down", 84.0, false, true))
        .child(head_cell(theme, "Up", 84.0, false, true))
        .child(head_cell(theme, "Age", 72.0, false, true))
        .child(head_cell(theme, "", 40.0, false, false));
    table = table.child(header);

    if connections.is_empty() {
        table = table.child(
            div()
                .py(px(40.0))
                .w_full()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .text_align(gpui::TextAlign::Center)
                .child("No matching active connections."),
        );
        return table;
    }

    let mut rows = div().flex().flex_col();
    for connection in connections {
        let mut row = div()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(theme.hairline)
            .hover(|style| style.bg(theme.muted));

        let mut destination = div().flex().flex_col().gap(px(2.0)).min_w_0().flex_1();
        destination = destination.child(
            div()
                .truncate()
                .font_family(FONT_MONO)
                .text_size(px(12.0))
                .text_color(theme.foreground)
                .child(destination_label(connection)),
        );
        let process = process_name(&connection.process_path);
        if !process.is_empty() {
            destination = destination.child(
                div()
                    .truncate()
                    .text_size(px(11.0))
                    .text_color(theme.muted_foreground)
                    .child(process),
            );
        }
        row = row.child(div().px(px(8.0)).py(px(8.0)).flex_1().min_w_0().child(destination));

        row = row.child(
            div()
                .px(px(8.0))
                .py(px(8.0))
                .w(px(64.0))
                .flex_none()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(theme.muted_foreground)
                        .child(connection.network.to_uppercase()),
                ),
        );

        let mut rule = connection.rule.clone();
        if !connection.rule_payload.is_empty() {
            rule = format!("{} ({})", rule, connection.rule_payload);
        }
        row = row.child(
            div()
                .px(px(8.0))
                .py(px(8.0))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.0))
                        .text_color(theme.muted_foreground)
                        .child(rule),
                ),
        );

        let mut chain = div().flex().flex_wrap().gap(px(4.0));
        for name in &connection.chains {
            chain = chain.child(
                div()
                    .max_w(px(160.0))
                    .truncate()
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(theme.hairline)
                    .bg(theme.background)
                    .px(px(6.0))
                    .py(px(2.0))
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child(name.clone()),
            );
        }
        row = row.child(div().px(px(8.0)).py(px(8.0)).flex_1().min_w_0().child(chain));

        row = row.child(value_cell(theme, &format_bytes(connection.download as f64), 84.0));
        row = row.child(value_cell(theme, &format_bytes(connection.upload as f64), 84.0));
        row = row.child(
            div()
                .px(px(8.0))
                .py(px(8.0))
                .w(px(72.0))
                .flex_none()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .text_align(gpui::TextAlign::Right)
                        .child(format_age(&connection.start)),
                ),
        );

        let close_store = store.clone();
        let connection_id = connection.id.clone();
        let setup = setup_id.to_string();
        row = row.child(
            div()
                .id(crate::ui::kit::next_id())
                .px(px(8.0))
                .py(px(8.0))
                .w(px(40.0))
                .flex_none()
                .flex()
                .justify_end()
                .cursor_pointer()
                .child(icon(Icon::X, 14.0, theme.muted_foreground))
                .on_click(move |_event, _window, cx| {
                    close_store.update(cx, |store, cx| {
                        store.command::<()>(
                            "close_connection",
                            json!({ "connectionId": connection_id.clone(), "setupId": setup.clone() }),
                            cx,
                        );
                    });
                }),
        );

        rows = rows.child(row);
    }
    table = table.child(rows);
    table
}

/// The two tables of the breakdown.
fn breakdown(theme: &Theme, connections: &[ActiveConnection]) -> Div {
    let mut tables = div().flex().gap(px(16.0)).w_full();
    tables = tables
        .child(summary_card(theme, "Top hosts", &hosts(connections), true))
        .child(summary_card(theme, "By outbound chain", &chains(connections), false));
    tables
}

/// One of the tables of the breakdown.
fn summary_card(
    theme: &Theme,
    title: &str,
    rows: &[(String, usize, u64, u64)],
    mono_text: bool,
) -> Div {
    let mut card = card(theme).gap(px(0.0)).p_0().overflow_hidden().flex_1();
    card = card.child(
        div()
            .border_b_1()
            .border_color(theme.hairline)
            .px_4()
            .py_3()
            .text_size(px(13.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child(title.to_string()),
    );

    let mut header = div().flex().items_center().border_b_1().border_color(theme.hairline);
    header = header
        .child(head_cell(theme, if mono_text { "Host" } else { "Chain" }, 0.0, true, false))
        .child(head_cell(theme, "Flows", 72.0, false, true))
        .child(head_cell(theme, "Down", 84.0, false, true))
        .child(head_cell(theme, "Up", 84.0, false, true));
    card = card.child(header);

    if rows.is_empty() {
        card = card.child(
            div()
                .py(px(32.0))
                .w_full()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .text_align(gpui::TextAlign::Center)
                .child("No active traffic yet."),
        );
        return card;
    }

    let mut body = div().flex().flex_col();
    for (key, count, down, up) in rows.iter().take(30) {
        let mut row = div().flex().items_center().border_b_1().border_color(theme.hairline);
        row = row.child(
            div()
                .px(px(8.0))
                .py(px(8.0))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.0))
                        .text_color(theme.foreground)
                        .child(key.clone()),
                ),
        );
        row = row.child(value_cell(theme, &count.to_string(), 72.0));
        row = row.child(value_cell(theme, &format_bytes(*down as f64), 84.0));
        row = row.child(value_cell(theme, &format_bytes(*up as f64), 84.0));
        body = body.child(row);
    }
    card = card.child(body);
    card
}

/// The name of a cell of the table.
fn head_cell(theme: &Theme, label: &str, width: f32, grow: bool, right: bool) -> Div {
    let mut cell = div()
        .px(px(8.0))
        .py(px(8.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.muted_foreground);
    if grow {
        cell = cell.flex_1().min_w_0();
    } else {
        cell = cell.w(px(width)).flex_none();
    }
    if right {
        cell = cell.text_align(gpui::TextAlign::Right);
    }
    cell.child(label.to_string())
}

/// A number of the table.
fn value_cell(theme: &Theme, value: &str, width: f32) -> Div {
    div()
        .px(px(8.0))
        .py(px(8.0))
        .w(px(width))
        .flex_none()
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(12.0))
                .text_color(theme.foreground)
                .text_align(gpui::TextAlign::Right)
                .child(value.to_string()),
        )
}

/// The place a flow goes to.
fn destination_label(connection: &ActiveConnection) -> String {
    let host = if connection.host.is_empty() {
        connection.destination_ip.clone()
    } else {
        connection.host.clone()
    };
    if connection.destination_port.is_empty() {
        host
    } else {
        format!("{}:{}", host, connection.destination_port)
    }
}

/// The name of the program that opened a flow.
fn process_name(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    path.split(['\\', '/'])
        .next_back()
        .unwrap_or(path)
        .to_string()
}

/// How long a flow has been open.
fn format_age(start: &str) -> String {
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(start) else {
        return "-".to_string();
    };
    let seconds = (chrono::Utc::now() - parsed.with_timezone(&chrono::Utc))
        .num_seconds()
        .max(0);
    if seconds < 60 {
        return format!("{}s", seconds);
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{}m {}s", minutes, seconds % 60);
    }
    format!("{}h {}m", minutes / 60, minutes % 60)
}

/// Asks the service for the live connections, without waiting for the
/// interface to be idle.
fn ask_snapshot(
    store: &Entity<Store>,
    setup_id: &str,
    cx: &mut App,
) -> Option<ActiveConnectionsSnapshot> {
    let cached = LOCAL.with(|local| local.borrow().drawn.clone());
    if let Some((at, setup, snapshot)) = &cached {
        let fresh = at.elapsed() < POLL && setup == setup_id;
        let waiting = snapshot.is_none()
            && LOCAL.with(|local| {
                local
                    .borrow()
                    .failed_at
                    .map(|at| at.elapsed() < Duration::from_secs(10))
                    .unwrap_or(false)
            });
        if fresh || waiting {
            return snapshot.clone();
        }
    }

    let answer = ask::<ActiveConnectionsSnapshot>(
        store,
        "get_connections",
        json!({ "setupId": setup_id }),
        cx,
    );
    LOCAL.with(|local| {
        let mut local = local.borrow_mut();
        local.drawn = Some((Instant::now(), setup_id.to_string(), answer.clone()));
        if answer.is_none() {
            local.failed_at = Some(Instant::now());
        }
    });
    answer
}

/// Keeps the answer of the service fresh.
fn refresh(store: &Entity<Store>, setup_id: &str, cx: &mut App) {
    if LOCAL.with(|local| local.borrow().paused) {
        return;
    }
    let due = LOCAL.with(|local| {
        let mut local = local.borrow_mut();
        let due = local
            .asked_at
            .map(|at| at.elapsed() >= POLL)
            .unwrap_or(true);
        if due {
            local.asked_at = Some(Instant::now());
        }
        due
    });
    if !due {
        return;
    }

    let id = setup_id.to_string();
    store.update(cx, move |store, cx| {
        store.fetch::<ActiveConnectionsSnapshot, _>(
            "get_connections",
            json!({ "setupId": id.clone() }),
            move |store, answer| {
                store.connections = Some(answer);
                LOCAL.with(|local| local.borrow_mut().store_setup = Some(id.clone()));
            },
            cx,
        );
    });
}

/// Runs one command of the service and reads the answer.
fn ask<T: serde::de::DeserializeOwned>(
    store: &Entity<Store>,
    cmd: &str,
    args: serde_json::Value,
    cx: &mut App,
) -> Option<T> {
    let (url, token) = {
        let state = store.read(cx);
        (
            state.server_url.clone(),
            state.client.token().map(|token| token.to_string()),
        )
    };
    let body = json!({ "cmd": cmd, "args": args });
    let mut request = client()
        .post(format!("{}/api/command", url))
        .json(&body);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().ok()?;
    let payload: serde_json::Value = response.json().ok()?;
    if !payload
        .get("ok")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
    {
        return None;
    }
    let data = payload.get("data")?.clone();
    serde_json::from_value(data).ok()
}

/// The client the page asks the service with.
fn client() -> &'static reqwest::blocking::Client {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_default()
    })
}
