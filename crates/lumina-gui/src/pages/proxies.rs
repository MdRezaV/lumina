//! The page that lists the servers the traffic can go through.

use gpui::div;
use gpui::prelude::*;
use gpui::{App, Div, Entity, Window, px};
use lumina_core::models::{ActiveAutoNode, NodeReliability, ProxyNode, ProxySortBy};
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::app::format::display_name;
use crate::app::store::Store;
use crate::theme::{Theme, FONT_MONO, RADIUS_MD, RADIUS_XL};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    button_with_icon, empty_state, icon, page_header, protocol_badge, select_field, signal_bars,
    SelectOption,
};

/// How many server cards are drawn before the list has to be grown.
const PAGE_SIZE: usize = 60;

/// The width of the page: the body of the web interface is this wide.
const PAGE_WIDTH: f32 = 1152.0;

/// The values the page keeps for itself.
///
/// The filters live in the store, so they survive a trip to another page.
/// The rest is only known here: which filter the user touched, how many
/// servers are drawn, and what the service measured about the servers.
#[derive(Default, Clone)]
struct Local {
    /// True when the user chose a country.
    country: bool,
    /// True when the user chose a protocol.
    protocol: bool,
    /// True when the user chose the order of the servers.
    sort: bool,
    /// True when the user chose how many servers are kept.
    keep: bool,
    /// How many servers are kept when not all of them are.
    keep_top: String,
    /// How many server cards are drawn.
    visible: usize,
    /// The reliability of the servers, as the service measured it.
    reliability: HashMap<String, NodeReliability>,
    /// True once the reliability was read from the service.
    reliability_read: bool,
    /// The server the automatic selection carries the traffic through.
    auto_node: Option<ActiveAutoNode>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// The name of a country, from its code.
fn country_name(code: &str) -> &'static str {
    match code {
        "DE" => "Germany",
        "NL" => "Netherlands",
        "US" => "United States",
        "GB" => "United Kingdom",
        "FR" => "France",
        "FI" => "Finland",
        "TR" => "Turkey",
        "SG" => "Singapore",
        "JP" => "Japan",
        "CA" => "Canada",
        "SE" => "Sweden",
        "CH" => "Switzerland",
        "PL" => "Poland",
        "HK" => "Hong Kong",
        "KR" => "Korea",
        "AU" => "Australia",
        "IN" => "India",
        "AE" => "UAE",
        "AT" => "Austria",
        "IT" => "Italy",
        "ES" => "Spain",
        "NO" => "Norway",
        "IE" => "Ireland",
        "RO" => "Romania",
        "RU" => "Russia",
        "IR" => "Iran",
        _ => "",
    }
}

/// The name of the order the servers are shown in.
fn sort_name(sort: &ProxySortBy) -> &'static str {
    match sort {
        ProxySortBy::Default => "default",
        ProxySortBy::Latency => "latency",
        ProxySortBy::Speed => "speed",
        ProxySortBy::Name => "name",
    }
}

/// A line of numbers, in the mono face and in the quiet colour.
fn quiet_mono(theme: &Theme, text: impl Into<String>, size: f32) -> Div {
    div()
        .font_family(FONT_MONO)
        .text_size(px(size))
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// A field the user types into, with the mark of the search in front of it.
fn search_field(
    theme: &Theme,
    value: &str,
    placeholder: &str,
    focus: &gpui::FocusHandle,
    on_change: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let value = value.to_string();
    let current = value.clone();

    let field = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(36.0))
        .px_3()
        .rounded(px(RADIUS_MD))
        .bg(theme.background)
        .border_1()
        .border_color(theme.input)
        .cursor_text()
        .track_focus(focus)
        .child(icon(Icon::Search, 16.0, theme.muted_foreground))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(14.0))
                .child(if value.is_empty() {
                    div().text_color(theme.muted_foreground).child(placeholder.to_string())
                } else {
                    div().text_color(theme.foreground).child(value)
                }),
        );

    field
        .id(crate::ui::kit::next_id())
        .on_key_down(move |event, window, cx| {
            let key = event.keystroke.key.clone();
            if event.keystroke.modifiers.control || event.keystroke.modifiers.platform {
                return;
            }
            if key == "backspace" {
                let mut next = current.clone();
                next.pop();
                on_change(next, window, cx);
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
                on_change(format!("{}{}", current, typed), window, cx);
            }
        })
}

/// One server of the list, drawn as a card.
fn server_card(
    theme: &Theme,
    node: &ProxyNode,
    selected: bool,
    reliability: Option<&NodeReliability>,
    store: &Entity<Store>,
    profile_id: &str,
) -> Div {
    // The name of the server, and the marks that tell how it behaves.
    let mut marks = div().flex().flex_none().items_center().gap(px(6.0));
    if let Some(reliability) = reliability {
        if reliability.checks > 0 {
            let color = if reliability.reliability_score >= 80.0 {
                theme.success
            } else if reliability.reliability_score >= 50.0 {
                theme.warning
            } else {
                theme.danger
            };
            marks = marks.child(
                div()
                    .rounded(px(4.0))
                    .bg(theme.muted)
                    .px(px(6.0))
                    .py(px(2.0))
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(color)
                    .child(format!("{}%", reliability.reliability_score.round() as i64)),
            );
        }
    }
    if let Some(code) = &node.country_code {
        marks = marks.child(quiet_mono(theme, code.clone(), 11.0));
    }
    if selected {
        marks = marks.child(icon(Icon::Check, 14.0, theme.primary_strong));
    }

    let target = store.clone();
    let node_id = node.id.clone();
    let profile = profile_id.to_string();
    let title = div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .id(crate::ui::kit::next_id())
        .on_click(move |_event, _window, cx| {
            target.update(cx, |store, cx| {
                store.command::<serde_json::Value>(
                    "select_proxy_node",
                    json!({ "profileId": profile, "nodeId": node_id }),
                    cx,
                );
            });
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(display_name(&node.name)),
        )
        .child(marks);

    // The address of the server.
    let address = quiet_mono(theme, format!("{}:{}", node.server, node.port), 11.0).truncate();

    // The last failure of the server, when there was one.
    let failure = node.last_error.as_ref().map(|error| {
        let text = if error.starts_with("NOT Secure") {
            "NOT Secure".to_string()
        } else {
            error.clone()
        };
        div()
            .truncate()
            .text_size(px(11.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.danger)
            .child(text)
    });

    // The foot of the card: what the server is, and how it behaves.
    let transport = if node.tls.reality_public_key.is_some() {
        format!("{} · reality", node.transport.network)
    } else {
        node.transport.network.clone()
    };
    let mut left = div().flex().min_w_0().items_center().gap_2();
    left = left.child(protocol_badge(theme, node.protocol.as_str()));
    left = left.child(
        div()
            .truncate()
            .text_size(px(11.0))
            .text_color(theme.muted_foreground)
            .child(transport),
    );

    let mut right = div().flex().flex_none().items_center().gap_2();

    // The speed of the server.
    let speed_target = store.clone();
    let speed_profile = profile_id.to_string();
    let speed_node = node.id.clone();
    let mut speed = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .px(px(6.0))
        .rounded(px(RADIUS_MD))
        .cursor_pointer()
        .hover(|style| style.bg(theme.muted))
        .id(crate::ui::kit::next_id())
        .on_click(move |_event, _window, cx| {
            speed_target.update(cx, |store, cx| {
                store.command::<serde_json::Value>(
                    "test_node_speed",
                    json!({ "profileId": speed_profile, "nodeId": speed_node }),
                    cx,
                );
            });
        })
        .child(icon(Icon::Gauge, 14.0, theme.muted_foreground));
    if let Some(mbps) = node.speed_mbps {
        speed = speed.child(quiet_mono(theme, format!("\u{2193}{:.1}", mbps), 11.0));
    }
    if let Some(mbps) = node.upload_mbps {
        speed = speed.child(quiet_mono(theme, format!("\u{2191}{:.1}", mbps), 11.0));
    }
    right = right.child(speed);

    // The latency of the server.
    let (label, color) = match node.latency_ms {
        None => ("\u{2014}".to_string(), theme.muted_foreground),
        Some(ms) if ms < 180 => (format!("{} ms", ms), theme.success),
        Some(ms) if ms < 450 => (format!("{} ms", ms), theme.warning),
        Some(ms) => (format!("{} ms", ms), theme.danger),
    };
    let ping_target = store.clone();
    let ping_profile = profile_id.to_string();
    let ping_node = node.id.clone();
    let ping = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .px(px(6.0))
        .rounded(px(RADIUS_MD))
        .cursor_pointer()
        .hover(|style| style.bg(theme.muted))
        .id(crate::ui::kit::next_id())
        .on_click(move |_event, _window, cx| {
            ping_target.update(cx, |store, cx| {
                store.command::<serde_json::Value>(
                    "test_node_latency",
                    json!({ "profileId": ping_profile, "nodeId": ping_node }),
                    cx,
                );
            });
        })
        .child(signal_bars(theme, node.latency_ms.map(|ms| ms as f64)))
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(11.0))
                .text_color(color)
                .child(label),
        );
    right = right.child(ping);

    let mut footer = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .border_t_1()
        .border_color(theme.hairline)
        .pt(px(10.0));
    footer = footer.child(left).child(right);

    let mut card = div()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_XL))
        .bg(if selected {
            theme.primary.opacity(0.05)
        } else {
            theme.card
        })
        .border_1()
        .border_color(if selected {
            theme.primary
        } else {
            theme.hairline
        })
        .px_4()
        .py(px(14.0))
        .gap(px(12.0))
        .hover(|style| style.border_color(theme.hairline_strong));
    card = card.child(title).child(address);
    if let Some(failure) = failure {
        card = card.child(failure);
    }
    card = card.child(footer);
    card
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    // Everything the page shows is read first, and the state is let go of
    // again: the buttons of the page write to the store, and the store
    // cannot be held twice.
    let (profile, settings, speed, page) = {
        let state = store.read(cx);
        let profile = state.bootstrap.as_ref().and_then(|bootstrap| {
            bootstrap
                .profiles
                .iter()
                .find(|profile| Some(profile.id.as_str()) == bootstrap.active_profile_id.as_deref())
                .cloned()
        });
        (
            profile,
            state.settings().cloned(),
            state.speed.clone(),
            state.page.clone(),
        )
    };
    let local = LOCAL.with(|l| l.borrow().clone());

    // The first time the page is drawn, the reliability of the servers and
    // the server of the automatic selection are read from the service.
    if !local.reliability_read {
        LOCAL.with(|l| l.borrow_mut().reliability_read = true);
        let target = store.clone();
        target.update(cx, |store, cx| {
            store.fetch::<HashMap<String, NodeReliability>, _>(
                "get_node_reliability",
                json!({}),
                |_store, answer| {
                    LOCAL.with(|l| l.borrow_mut().reliability = answer);
                },
                cx,
            );
            store.fetch::<Option<ActiveAutoNode>, _>(
                "get_active_auto_node",
                json!({}),
                |_store, answer| {
                    LOCAL.with(|l| l.borrow_mut().auto_node = answer);
                },
                cx,
            );
        });
    }

    let Some(profile) = profile else {
        // Without a subscription there is nothing to show.
        let header = page_header(
            theme,
            "Proxies",
            Some("Browse and test the servers of a profile.".to_string()),
            None,
        );
        return div()
            .flex()
            .flex_col()
            .h_full()
            .child(header)
            .child(
                div()
                    .id(crate::ui::kit::next_id())
                    .flex_1()
                    .overflow_y_scroll()
                    .p_4()
                    .child(empty_state(
                        theme,
                        "No active profile",
                        "Add a subscription first, then pick the server that should carry your traffic.",
                    )),
            );
    };

    let profile_id = profile.id.clone();
    let auto_select = settings.as_ref().map(|s| s.auto_select).unwrap_or(false);

    // The filters the user has chosen. A filter the user never touched
    // keeps the value the service holds.
    let country = if local.country {
        page.proxy_country.clone()
    } else {
        settings
            .as_ref()
            .and_then(|s| s.preferred_country.clone())
            .unwrap_or_else(|| "all".to_string())
    };
    let protocol = if local.protocol {
        page.proxy_protocol.clone()
    } else {
        settings
            .as_ref()
            .map(|s| s.proxy_protocol_filter.clone())
            .unwrap_or_else(|| "all".to_string())
    };
    let sort = if local.sort {
        page.proxy_sort.clone()
    } else {
        settings
            .as_ref()
            .map(|s| sort_name(&s.proxy_sort_by).to_string())
            .unwrap_or_else(|| "default".to_string())
    };
    let keep_top: u32 = if local.keep {
        if page.proxy_keep_all {
            0
        } else {
            local.keep_top.parse().unwrap_or(0)
        }
    } else {
        settings.as_ref().map(|s| s.max_active_servers).unwrap_or(0)
    };

    // The servers of the profile, after the filters and the order.
    let query = page.proxy_search.trim().to_lowercase();
    let mut nodes: Vec<ProxyNode> = profile
        .nodes
        .iter()
        .filter(|node| {
            if protocol != "all" && node.protocol.as_str() != protocol {
                return false;
            }
            if country != "all" && node.country_code.as_deref() != Some(country.as_str()) {
                return false;
            }
            if !query.is_empty() {
                let name = node.name.to_lowercase();
                if !name.contains(&query)
                    && !node.protocol.as_str().contains(&query)
                    && !node.server.to_lowercase().contains(&query)
                {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect();

    match sort.as_str() {
        "latency" => nodes.sort_by_key(|node| node.latency_ms.unwrap_or(u32::MAX)),
        "speed" => nodes.sort_by(|left, right| {
            right
                .speed_mbps
                .unwrap_or(-1.0)
                .partial_cmp(&left.speed_mbps.unwrap_or(-1.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        "name" => nodes.sort_by(|left, right| left.name.cmp(&right.name)),
        _ => {}
    }

    // The servers that carry the traffic, and the ones that wait.
    let (active, resting_list) = if keep_top > 0 && nodes.len() > keep_top as usize {
        (
            nodes[..keep_top as usize].to_vec(),
            nodes[keep_top as usize..].to_vec(),
        )
    } else {
        (nodes.clone(), Vec::new())
    };

    // The server that answers fastest is the one the automatic selection
    // should take.
    let fastest = active
        .iter()
        .filter(|node| node.latency_ms.is_some())
        .min_by_key(|node| node.latency_ms.unwrap_or(u32::MAX))
        .map(|node| node.id.clone());

    // ------------------------------------------------------- the header
    let mut actions = div().flex().flex_none().items_center().gap_2();

    let fastest_store = store.clone();
    let fastest_profile = profile_id.clone();
    let fastest_node = fastest.clone();
    actions = actions.child(button_with_icon(
        theme,
        crate::ui::kit::ButtonVariant::Outline,
        crate::ui::kit::ButtonSize::Default,
        Some(Icon::Zap),
        "Fastest",
        move |_event, _window, cx| {
            let node = fastest_node.clone();
            fastest_store.update(cx, |store, cx| {
                match node {
                    Some(node) => {
                        store.command::<serde_json::Value>(
                            "select_proxy_node",
                            json!({ "profileId": fastest_profile, "nodeId": node }),
                            cx,
                        );
                    }
                    None => {
                        store.command::<serde_json::Value>(
                            "test_all_latencies",
                            json!({ "profileId": fastest_profile }),
                            cx,
                        );
                    }
                }
            });
        },
    ));

    let speed_store = store.clone();
    let speed_profile = profile_id.clone();
    let speed_ids: Vec<String> = active.iter().map(|node| node.id.clone()).collect();
    let speed_direction = settings
        .as_ref()
        .map(|s| match s.speed_test_direction {
            lumina_core::models::SpeedTestDirection::Download => "download",
            lumina_core::models::SpeedTestDirection::Upload => "upload",
            lumina_core::models::SpeedTestDirection::Both => "both",
        })
        .unwrap_or("download")
        .to_string();
    let speed_size = settings.as_ref().map(|s| s.speed_test_size_mb).unwrap_or(5);
    let speed_limit = settings.as_ref().map(|s| s.speed_test_limit).unwrap_or(10);
    let running = speed.as_ref().map(|progress| progress.running).unwrap_or(false);
    if running {
        let stop_store = store.clone();
        let (done, total) = speed
            .as_ref()
            .map(|progress| (progress.completed, progress.total))
            .unwrap_or((0, 0));
        actions = actions.child(button_with_icon(
            theme,
            crate::ui::kit::ButtonVariant::Outline,
            crate::ui::kit::ButtonSize::Default,
            Some(Icon::Square),
            format!("Stop ({}/{})", done, total),
            move |_event, _window, cx| {
                stop_store.update(cx, |store, cx| {
                    store.command::<serde_json::Value>("cancel_speed_test", json!({}), cx);
                });
            },
        ));
    } else {
        actions = actions.child(button_with_icon(
            theme,
            crate::ui::kit::ButtonVariant::Outline,
            crate::ui::kit::ButtonSize::Default,
            Some(Icon::Gauge),
            "Speed test",
            move |_event, _window, cx| {
                let ids = speed_ids.clone();
                let direction = speed_direction.clone();
                speed_store.update(cx, |store, cx| {
                    store.command::<serde_json::Value>(
                        "start_speed_test",
                        json!({
                            "profileId": speed_profile,
                            "nodeIds": ids,
                            "direction": direction,
                            "sizeMb": speed_size,
                            "limit": speed_limit,
                        }),
                        cx,
                    );
                });
            },
        ));
    }

    let ping_store = store.clone();
    let ping_profile = profile_id.clone();
    actions = actions.child(button_with_icon(
        theme,
        crate::ui::kit::ButtonVariant::Default,
        crate::ui::kit::ButtonSize::Default,
        Some(Icon::Activity),
        "Ping all",
        move |_event, _window, cx| {
            ping_store.update(cx, |store, cx| {
                // The servers are measured, and the reliability of them is
                // read again once the measurement is done.
                store.fetch::<serde_json::Value, _>(
                    "test_all_latencies",
                    json!({ "profileId": ping_profile }),
                    |_store, _answer| {
                        LOCAL.with(|l| l.borrow_mut().reliability_read = false);
                    },
                    cx,
                );
            });
        },
    ));

    let header = page_header(
        theme,
        "Proxies",
        Some("Choose the server that carries your traffic and measure how it behaves.".to_string()),
        Some(actions),
    );

    // ------------------------------------------------------ the toolbar
    let search_focus = store.read(cx).focus.proxy_search.clone();
    let search_store = store.clone();
    let search = search_field(
        theme,
        &page.proxy_search,
        "Search by name, protocol or address",
        &search_focus,
        move |next, _window, cx| {
            search_store.update(cx, |store, cx| {
                store.page.proxy_search = next;
                cx.notify();
            });
        },
    );

    // The countries of the servers, with how many of them there are.
    let mut counts: Vec<(String, usize)> = Vec::new();
    for node in &profile.nodes {
        if let Some(code) = &node.country_code {
            match counts.iter_mut().find(|(known, _)| known == code) {
                Some(entry) => entry.1 += 1,
                None => counts.push((code.clone(), 1)),
            }
        }
    }
    counts.sort_by(|left, right| right.1.cmp(&left.1));
    let mut country_options = vec![SelectOption::new("all", "All countries")];
    for (code, count) in &counts {
        let name = country_name(code);
        let label = if name.is_empty() {
            format!("{} ({})", code, count)
        } else {
            format!("{} · {} ({})", code, name, count)
        };
        country_options.push(SelectOption::new(code.clone(), label));
    }
    let country_label = country_options
        .iter()
        .find(|option| option.value == country)
        .map(|option| option.label.clone())
        .unwrap_or_else(|| "All countries".to_string());

    let keep_options = vec![
        SelectOption::new("0", "Keep all servers"),
        SelectOption::new("5", "Keep the top 5"),
        SelectOption::new("10", "Keep the top 10"),
        SelectOption::new("20", "Keep the top 20"),
        SelectOption::new("50", "Keep the top 50"),
    ];
    let keep_label = keep_options
        .iter()
        .find(|option| option.value == keep_top.to_string())
        .map(|option| option.label.clone())
        .unwrap_or_else(|| "Keep all servers".to_string());

    let sort_options = vec![
        SelectOption::new("default", "Sort: default"),
        SelectOption::new("latency", "Sort: latency"),
        SelectOption::new("speed", "Sort: speed"),
        SelectOption::new("name", "Sort: name"),
    ];
    let sort_label = sort_options
        .iter()
        .find(|option| option.value == sort)
        .map(|option| option.label.clone())
        .unwrap_or_else(|| "Sort: default".to_string());

    let open_menu = page.open_menu.clone().unwrap_or_default();

    // The country filter.
    let country_store = store.clone();
    let country_toggle = country_store.clone();
    let country_field = select_field(
        theme,
        &country_label,
        &country_options,
        open_menu == "country",
        move |_event, _window, cx| {
            country_toggle.update(cx, |store, cx| {
                store.page.open_menu = if store.page.open_menu.as_deref() == Some("country") {
                    None
                } else {
                    Some("country".to_string())
                };
                cx.notify();
            });
        },
        move |value, _window, cx| {
            country_store.update(cx, |store, cx| {
                store.page.proxy_country = value.clone();
                store.page.open_menu = None;
                cx.notify();
                if let Some(mut settings) = store.settings().cloned() {
                    settings.preferred_country = if value == "all" { None } else { Some(value) };
                    store.command::<serde_json::Value>(
                        "save_settings",
                        json!({ "settings": settings }),
                        cx,
                    );
                }
            });
            LOCAL.with(|l| l.borrow_mut().country = true);
        },
    );

    // How many servers are kept.
    let keep_store = store.clone();
    let keep_toggle = keep_store.clone();
    let keep_field = select_field(
        theme,
        &keep_label,
        &keep_options,
        open_menu == "keep",
        move |_event, _window, cx| {
            keep_toggle.update(cx, |store, cx| {
                store.page.open_menu = if store.page.open_menu.as_deref() == Some("keep") {
                    None
                } else {
                    Some("keep".to_string())
                };
                cx.notify();
            });
        },
        move |value, _window, cx| {
            let top: u32 = value.parse().unwrap_or(0);
            keep_store.update(cx, |store, cx| {
                store.page.proxy_keep_all = top == 0;
                store.page.open_menu = None;
                cx.notify();
                if let Some(mut settings) = store.settings().cloned() {
                    settings.max_active_servers = top;
                    store.command::<serde_json::Value>(
                        "save_settings",
                        json!({ "settings": settings }),
                        cx,
                    );
                }
            });
            LOCAL.with(|l| {
                let mut local = l.borrow_mut();
                local.keep = true;
                local.keep_top = value;
            });
        },
    );

    // The order of the servers.
    let sort_store = store.clone();
    let sort_toggle = sort_store.clone();
    let sort_field = select_field(
        theme,
        &sort_label,
        &sort_options,
        open_menu == "sort",
        move |_event, _window, cx| {
            sort_toggle.update(cx, |store, cx| {
                store.page.open_menu = if store.page.open_menu.as_deref() == Some("sort") {
                    None
                } else {
                    Some("sort".to_string())
                };
                cx.notify();
            });
        },
        move |value, _window, cx| {
            sort_store.update(cx, |store, cx| {
                store.page.proxy_sort = value.clone();
                store.page.open_menu = None;
                cx.notify();
                if let Some(mut settings) = store.settings().cloned() {
                    settings.proxy_sort_by = match value.as_str() {
                        "latency" => ProxySortBy::Latency,
                        "speed" => ProxySortBy::Speed,
                        "name" => ProxySortBy::Name,
                        _ => ProxySortBy::Default,
                    };
                    store.command::<serde_json::Value>(
                        "save_settings",
                        json!({ "settings": settings }),
                        cx,
                    );
                }
            });
            LOCAL.with(|l| l.borrow_mut().sort = true);
        },
    );

    let mut toolbar = div().flex().flex_wrap().items_center().gap_2();
    toolbar = toolbar
        .child(div().flex_1().min_w(px(200.0)).child(search))
        .child(country_field)
        .child(keep_field)
        .child(sort_field);

    // ---------------------------------------------------- the protocols
    let mut protocols: Vec<String> = vec!["all".to_string()];
    for node in &profile.nodes {
        let name = node.protocol.as_str().to_string();
        if !protocols.contains(&name) {
            protocols.push(name);
        }
    }
    let mut chips = div().flex().flex_wrap().items_center().gap_2();
    if protocols.len() > 1 {
        for name in &protocols {
            let chosen = protocol == *name;
            let chip_store = store.clone();
            let value = name.clone();
            chips = chips.child(
                div()
                    .id(crate::ui::kit::next_id())
                    .h(px(28.0))
                    .px(px(10.0))
                    .flex()
                    .flex_none()
                    .items_center()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if chosen { theme.primary } else { theme.border })
                    .bg(if chosen {
                        theme.primary.opacity(0.05)
                    } else {
                        theme.background
                    })
                    .text_size(px(13.0))
                    .font_weight(if chosen {
                        gpui::FontWeight::MEDIUM
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(theme.foreground)
                    .cursor_pointer()
                    .on_click(move |_event, _window, cx| {
                        chip_store.update(cx, |store, cx| {
                            store.page.proxy_protocol = value.clone();
                            cx.notify();
                            if let Some(mut settings) = store.settings().cloned() {
                                settings.proxy_protocol_filter = value.clone();
                                store.command::<serde_json::Value>(
                                    "save_settings",
                                    json!({ "settings": settings }),
                                    cx,
                                );
                            }
                        });
                        LOCAL.with(|l| l.borrow_mut().protocol = true);
                    })
                    .child(name.clone()),
            );
        }
    }

    // --------------------------------------------- the running test
    let mut column = div().w_full().max_w(px(PAGE_WIDTH)).flex().flex_col().gap(px(16.0));
    column = column.child(toolbar);
    if protocols.len() > 1 {
        column = column.child(chips);
    }

    if let Some(progress) = speed.as_ref().filter(|progress| progress.running) {
        let share = if progress.total > 0 {
            (progress.completed as f32 / progress.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let banner = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .rounded(px(RADIUS_XL))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.card)
            .px_4()
            .py_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .text_size(px(12.0))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child("Background speed test running"),
                    )
                    .child(quiet_mono(
                        theme,
                        format!("{} / {}", progress.completed, progress.total),
                        12.0,
                    )),
            )
            .child(
                div()
                    .h(px(4.0))
                    .w_full()
                    .rounded_full()
                    .bg(theme.muted)
                    .child(
                        div()
                            .h_full()
                            .w(gpui::DefiniteLength::Fraction(share))
                            .rounded_full()
                            .bg(theme.primary_strong),
                    ),
            );
        column = column.child(banner);
    }

    // ------------------------------------------------- the automatic one
    let auto_subtitle = if auto_select {
        match local.auto_node.as_ref().map(|node| node.name.clone()) {
            Some(name) => format!("Carrying traffic through {}", display_name(&name)),
            None => "Picks the server that answers fastest".to_string(),
        }
    } else {
        "Picks the server that answers fastest".to_string()
    };
    let mut auto_title = div().flex().flex_wrap().items_center().gap_2();
    auto_title = auto_title.child(
        div()
            .text_size(px(14.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child("Auto (best answer)"),
    );
    if country != "all" {
        auto_title = auto_title.child(quiet_mono(theme, country.clone(), 11.0));
    }
    if keep_top > 0 {
        auto_title = auto_title.child(
            div()
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .child(format!("top {}", keep_top)),
        );
    }
    let auto_text = div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(2.0))
        .child(auto_title)
        .child(
            div()
                .truncate()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child(auto_subtitle),
        );
    let auto_store = store.clone();
    let auto_profile = profile_id.clone();
    let auto = div()
        .id(crate::ui::kit::next_id())
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .rounded(px(RADIUS_XL))
        .border_1()
        .border_color(if auto_select {
            theme.primary
        } else {
            theme.hairline
        })
        .bg(if auto_select {
            theme.primary.opacity(0.05)
        } else {
            theme.card
        })
        .px_4()
        .py_3()
        .cursor_pointer()
        .hover(|style| style.border_color(theme.hairline_strong))
        .on_click(move |_event, _window, cx| {
            auto_store.update(cx, |store, cx| {
                store.command::<serde_json::Value>(
                    "select_proxy_node",
                    json!({ "profileId": auto_profile, "nodeId": "auto" }),
                    cx,
                );
            });
        })
        .child(auto_text);
    let auto = if auto_select {
        auto.child(icon(Icon::Check, 16.0, theme.primary_strong))
    } else {
        auto
    };
    column = column.child(auto);

    // ------------------------------------------------------- the servers
    let visible = if local.visible == 0 {
        PAGE_SIZE
    } else {
        local.visible
    };
    let shown = active.len().min(visible);
    let hidden = active.len() - shown;

    // The grid holds three cards across on a wide window, two on a
    // middle one and one on a narrow one.
    let columns: u16 = if window.viewport_size().width >= px(1280.0) {
        3
    } else if window.viewport_size().width >= px(768.0) {
        2
    } else {
        1
    };

    if active.is_empty() {
        column = column.child(empty_state(
            theme,
            "No server matches",
            "Clear the search or widen the filters to see the servers of this profile again.",
        ));
    } else {
        let mut grid = div().grid().grid_cols(columns).gap(px(12.0));
        for node in active.iter().take(shown) {
            let selected = !auto_select && profile.active_node_id.as_deref() == Some(node.id.as_str());
            let reliability = local.reliability.get(&node.id);
            grid = grid.child(server_card(
                theme,
                node,
                selected,
                reliability,
                store,
                &profile_id,
            ));
        }
        column = column.child(grid);
    }

    // -------------------------------------------------- the resting ones
    if !resting_list.is_empty() {
        let resting_store = store.clone();
        let toggle = div()
            .id(crate::ui::kit::next_id())
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .text_size(px(13.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .cursor_pointer()
            .on_click(move |_event, _window, cx| {
                resting_store.update(cx, |store, cx| {
                    store.page.proxy_resting = !store.page.proxy_resting;
                    cx.notify();
                });
            })
            .child(icon(Icon::ChevronDown, 14.0, theme.muted_foreground))
            .child(format!("Resting servers ({})", resting_list.len()));
        let mut resting = div().flex().flex_col().gap(px(12.0)).pt_1();
        resting = resting.child(toggle);
        if page.proxy_resting {
            let mut grid = div().grid().grid_cols(columns).gap(px(12.0));
            for node in resting_list.iter().take(visible) {
                let selected =
                    !auto_select && profile.active_node_id.as_deref() == Some(node.id.as_str());
                let reliability = local.reliability.get(&node.id);
                grid = grid.child(server_card(
                    theme,
                    node,
                    selected,
                    reliability,
                    store,
                    &profile_id,
                ));
            }
            resting = resting.child(grid);
        }
        column = column.child(resting);
    }

    // ------------------------------------------------- the ones that wait
    if hidden > 0 {
        let more_store = store.clone();
        let more = div().flex().justify_center().pt_1().child(
            crate::ui::kit::button(
                theme,
                crate::ui::kit::ButtonVariant::Outline,
                crate::ui::kit::ButtonSize::Small,
                format!("Show more servers ({} hidden)", hidden),
                move |_event, _window, cx| {
                    more_store.update(cx, |_store, cx| {
                        cx.notify();
                    });
                    LOCAL.with(|l| {
                        let mut local = l.borrow_mut();
                        local.visible = if local.visible == 0 {
                            PAGE_SIZE
                        } else {
                            local.visible
                        } + PAGE_SIZE;
                    });
                },
            ),
        );
        column = column.child(more);
    }

    column = column.child(
        div()
            .pt_1()
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child(format!(
                "{} of {} servers shown",
                shown,
                profile.nodes.len()
            )),
    );

    let body = div()
        .id(crate::ui::kit::next_id())
        .flex_1()
        .overflow_y_scroll()
        .p_4()
        .child(div().flex().flex_col().items_center().child(column));

    div().flex().flex_col().h_full().child(header).child(body)
}
