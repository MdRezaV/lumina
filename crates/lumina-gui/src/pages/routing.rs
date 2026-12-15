//! The page that holds the routing rules.
//!
//! The web interface of the same page is src/pages/RoutingPage.tsx: the
//! same sections in the same order, with the same words.

use gpui::div;
use gpui::prelude::*;
use gpui::{px, App, ClickEvent, Div, Entity, FocusHandle, Window};
use lumina_core::models::{
    DnsRule, RegionPreset, RouteRule, RouteTestResult, RuleAction, RuleMatchType,
    RuleSetSubscription, SetupView,
};
use serde_json::json;
use std::cell::RefCell;

use crate::app::store::Store;
use crate::theme::{Theme, FONT_MONO, RADIUS_MD};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, BadgeVariant, ButtonSize, ButtonVariant, SelectOption};

/// The region presets the page offers.
const PRESETS: [(&str, &str, &str); 5] = [
    ("bypassLan", "Bypass LAN", "Private addresses go direct"),
    ("iran", "Iran", "Direct .ir and private addresses"),
    ("china", "China", "Direct .cn and private addresses"),
    ("russia", "Russia", "Direct .ru, .su and private addresses"),
    ("global", "Global", "Send everything through the proxy"),
];

/// The kinds of match a rule can carry.
const MATCH_TYPES: [(&str, &str); 7] = [
    ("domainSuffix", "Domain suffix"),
    ("domain", "Exact domain"),
    ("domainKeyword", "Domain keyword"),
    ("ipCidr", "IP CIDR"),
    ("port", "Port"),
    ("processName", "App / process name (TUN)"),
    ("processPath", "Process path (TUN)"),
];

/// What a rule does with the traffic it matches.
const ACTIONS: [(&str, &str); 3] = [("direct", "Direct"), ("proxy", "Proxy"), ("block", "Block")];

/// The rule sets the page offers as a starting point.
const RULE_SET_PRESETS: [(&str, &str, &str, &str); 4] = [
    (
        "OISD Ad Block",
        "oisd-big",
        "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-category-ads-all.srs",
        "block",
    ),
    (
        "GeoSite Iran",
        "geosite-ir",
        "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-ir.srs",
        "direct",
    ),
    (
        "GeoSite China",
        "geosite-cn",
        "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-cn.srs",
        "direct",
    ),
    (
        "GeoSite Russia",
        "geosite-ru",
        "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-category-ru.srs",
        "direct",
    ),
];

/// The values the page keeps for itself.
#[derive(Clone, Default)]
struct Local {
    /// The setup the page is about.
    setup_id: Option<String>,
    /// The kind of match the new rule carries.
    match_type: String,
    /// The value of the new rule.
    value: String,
    /// What the new rule does.
    action: String,
    /// The note of the new rule.
    note: String,
    /// The port of the route test.
    test_port: String,
    /// The name of the new rule-set subscription.
    rs_name: String,
    /// The address of the new rule-set subscription.
    rs_url: String,
    /// The format of the new rule-set subscription.
    rs_format: String,
    /// What the new rule-set subscription does.
    rs_action: String,
    /// The domain of the new split DNS rule.
    dns_domain: String,
    /// The resolver of the new split DNS rule.
    dns_server: String,
    /// The answer of the last route test.
    result: Option<RouteTestResult>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// The places the user types into on this page.
#[derive(Clone)]
struct PageFocus {
    value: FocusHandle,
    note: FocusHandle,
    test_port: FocusHandle,
    rs_name: FocusHandle,
    rs_url: FocusHandle,
    dns_domain: FocusHandle,
    dns_server: FocusHandle,
}

thread_local! {
    static FOCUS: RefCell<Option<PageFocus>> = const { RefCell::new(None) };
}

/// The focus handles of the page, made once and kept.
fn page_focus(cx: &App) -> PageFocus {
    FOCUS.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(PageFocus {
                value: cx.focus_handle(),
                note: cx.focus_handle(),
                test_port: cx.focus_handle(),
                rs_name: cx.focus_handle(),
                rs_url: cx.focus_handle(),
                dns_domain: cx.focus_handle(),
                dns_server: cx.focus_handle(),
            });
        }
        slot.clone().expect("the handles are there")
    })
}

/// The region preset the service wrote.
fn preset_of(value: &str) -> RegionPreset {
    match value {
        "iran" => RegionPreset::Iran,
        "china" => RegionPreset::China,
        "russia" => RegionPreset::Russia,
        "global" => RegionPreset::Global,
        _ => RegionPreset::BypassLan,
    }
}

/// The name of a kind of match, as the service writes it.
fn match_name(value: RuleMatchType) -> &'static str {
    match value {
        RuleMatchType::Domain => "domain",
        RuleMatchType::DomainSuffix => "domainSuffix",
        RuleMatchType::DomainKeyword => "domainKeyword",
        RuleMatchType::IpCidr => "ipCidr",
        RuleMatchType::Port => "port",
        RuleMatchType::ProcessName => "processName",
        RuleMatchType::ProcessPath => "processPath",
    }
}

/// The kind of match the service wrote.
fn match_of(value: &str) -> RuleMatchType {
    match value {
        "domain" => RuleMatchType::Domain,
        "domainKeyword" => RuleMatchType::DomainKeyword,
        "ipCidr" => RuleMatchType::IpCidr,
        "port" => RuleMatchType::Port,
        "processName" => RuleMatchType::ProcessName,
        "processPath" => RuleMatchType::ProcessPath,
        _ => RuleMatchType::DomainSuffix,
    }
}

/// The name of an action, as the service writes it.
fn action_name(value: RuleAction) -> &'static str {
    match value {
        RuleAction::Proxy => "proxy",
        RuleAction::Direct => "direct",
        RuleAction::Block => "block",
    }
}

/// The action the service wrote.
fn action_of(value: &str) -> RuleAction {
    match value {
        "proxy" => RuleAction::Proxy,
        "block" => RuleAction::Block,
        _ => RuleAction::Direct,
    }
}

/// The name of a setup, the way the picker shows it.
fn setup_label(setup: &SetupView) -> String {
    let name = setup.setup.name.clone();
    // The default setup is often called "default": repeating it would read
    // as "Default (default)".
    if setup.setup.default && !name.eq_ignore_ascii_case("default") {
        format!("{} (default)", name)
    } else {
        name
    }
}

/// A name for something new, unique enough for the service.
fn new_id(prefix: &str) -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    format!("{}-{}", prefix, stamp)
}

/// A tag for a rule-set subscription, the way the service writes it.
fn tag_of(name: &str) -> String {
    let mut tag = String::new();
    for ch in name.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            tag.push(ch);
        } else {
            tag.push('-');
        }
    }
    let tag = tag.trim_matches('-').to_string();
    if tag.is_empty() {
        new_id("rs")
    } else {
        tag
    }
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

/// The heading of a section: the name and the line under it.
fn heading(theme: &Theme, title: &str, description: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .child(description.to_string()),
        )
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, _window: &mut Window, cx: &mut App) -> Div {
    let handles = page_focus(cx);

    // What the service holds.
    let state = store.read(cx);
    let setups: Vec<SetupView> = state
        .bootstrap
        .as_ref()
        .map(|b| b.setups.clone())
        .unwrap_or_default();
    let global_rules: Vec<RouteRule> = state
        .bootstrap
        .as_ref()
        .map(|b| b.rules.clone())
        .unwrap_or_default();
    let settings = state.settings().cloned().unwrap_or_default();
    let query = state.page.route_query.clone();
    let query_focus = state.focus.route_query.clone();

    let local = LOCAL.with(|slot| slot.borrow().clone());

    // The setup the page is about: the one that was picked, else the default
    // one, else the first.
    let selected: Option<SetupView> = setups
        .iter()
        .find(|setup| Some(&setup.setup.id) == local.setup_id.as_ref())
        .or_else(|| setups.iter().find(|setup| setup.setup.default))
        .or_else(|| setups.first())
        .cloned();
    let setup_id = selected
        .as_ref()
        .map(|setup| setup.setup.id.clone())
        .unwrap_or_default();
    let rules = selected
        .as_ref()
        .map(|setup| setup.setup.rules.clone())
        .unwrap_or(global_rules);
    let preset = selected
        .as_ref()
        .map(|setup| setup.setup.region_preset)
        .unwrap_or(settings.region_preset);

    // ------------------------------------------------------------- header
    let actions = if setups.len() > 1 {
        let options: Vec<SelectOption> = setups
            .iter()
            .map(|setup| SelectOption::new(setup.setup.id.clone(), setup_label(setup)))
            .collect();
        let label = selected
            .as_ref()
            .map(setup_label)
            .unwrap_or_else(|| "Setup".to_string());
        let target = store.clone();
        Some(div().w(px(224.0)).child(picker_box(
            store,
            theme,
            cx,
            "routing.setup",
            &label,
            &options,
            move |value, _window, cx| {
                LOCAL.with(|slot| slot.borrow_mut().setup_id = Some(value));
                target.update(cx, |_store, cx| cx.notify());
            },
        )))
    } else {
        None
    };

    let header = kit::page_header(
        theme,
        "Routing",
        Some(
            "Decide which traffic travels through the proxy and which goes out directly."
                .to_string(),
        ),
        actions,
    );

    // ----------------------------------------------------------- presets
    let mut preset_row = div().flex().flex_wrap().gap(px(8.0));
    for (id, label, description) in PRESETS {
        let active = preset == preset_of(id);
        let card = div()
            .flex()
            .flex_1()
            .min_w(px(150.0))
            .flex_col()
            .items_start()
            .gap(px(4.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if active {
                theme.primary
            } else {
                theme.hairline
            })
            .bg(if active {
                theme.primary.opacity(0.10)
            } else {
                theme.card
            })
            .px_3()
            .py_3()
            .cursor_pointer()
            .child(
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(label.to_string()),
                    )
                    .when(active, |row| {
                        row.child(kit::icon(Icon::Check, 14.0, theme.primary_strong))
                    }),
            )
            .child(
                div()
                    .w_full()
                    .text_size(px(11.0))
                    .text_color(theme.muted_foreground)
                    .child(description.to_string()),
            );

        let target = store.clone();
        let setup = setup_id.clone();
        let chosen = id.to_string();
        preset_row = preset_row.child(card.id(kit::next_id()).on_click(
            move |_event, _window, cx| {
                target.update(cx, |store, cx| {
                    // The preset belongs to the setup the page is about.
                    if let Some(bootstrap) = store.bootstrap.as_ref() {
                        if let Some(current) =
                            bootstrap.setups.iter().find(|item| item.setup.id == setup)
                        {
                            let mut updated = current.setup.clone();
                            updated.region_preset = preset_of(&chosen);
                            store.command::<SetupView>(
                                "update_setup",
                                json!({ "setup": updated }),
                                cx,
                            );
                        }
                    }
                    // The setting of the service follows the preset.
                    let mut next = store.settings().cloned().unwrap_or_default();
                    next.region_preset = preset_of(&chosen);
                    store.save_settings(next, cx);
                });
            },
        ));
    }

    let presets = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(heading(
            theme,
            "Region preset",
            "A starting point for the built-in rules. Custom rules below are always applied on top.",
        ))
        .child(preset_row);

    // ------------------------------------------------------------- rules
    let match_options: Vec<SelectOption> = MATCH_TYPES
        .iter()
        .map(|(value, label)| SelectOption::new(*value, *label))
        .collect();
    let action_options: Vec<SelectOption> = ACTIONS
        .iter()
        .map(|(value, label)| SelectOption::new(*value, *label))
        .collect();
    let match_type = if local.match_type.is_empty() {
        "domainSuffix".to_string()
    } else {
        local.match_type.clone()
    };
    let action = if local.action.is_empty() {
        "direct".to_string()
    } else {
        local.action.clone()
    };

    let column = |title: &str, width: f32, flexible: bool| -> Div {
        let label = div()
            .text_size(px(11.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(title.to_string());
        if flexible {
            div().flex_1().min_w_0().child(label)
        } else {
            div().w(px(width)).flex_none().child(label)
        }
    };

    let rules_header = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .pb(px(12.0))
        .border_b_1()
        .border_color(theme.hairline)
        .child(column("Match", 170.0, false))
        .child(column("Value", 0.0, true))
        .child(column("Action", 140.0, false))
        .child(column("Note", 0.0, true))
        .child(div().w(px(120.0)).flex_none().child({
            let target = store.clone();
            let setup = setup_id.clone();
            kit::button_with_icon(
                theme,
                ButtonVariant::Default,
                ButtonSize::Small,
                Some(Icon::Plus),
                "Add rule",
                move |_event, _window, cx| {
                    let value = LOCAL.with(|slot| slot.borrow().value.trim().to_string());
                    if value.is_empty() {
                        return;
                    }
                    let note = LOCAL.with(|slot| slot.borrow().note.trim().to_string());
                    let kind = LOCAL.with(|slot| slot.borrow().match_type.clone());
                    let what = LOCAL.with(|slot| slot.borrow().action.clone());
                    target.update(cx, |store, cx| {
                        let mut rules = store
                            .bootstrap
                            .as_ref()
                            .and_then(|b| {
                                b.setups
                                    .iter()
                                    .find(|item| item.setup.id == setup)
                                    .map(|item| item.setup.rules.clone())
                            })
                            .unwrap_or_default();
                        rules.push(RouteRule {
                            id: new_id("rule"),
                            enabled: true,
                            match_type: match_of(&kind),
                            value: value.clone(),
                            action: action_of(&what),
                            note: if note.is_empty() {
                                None
                            } else {
                                Some(note.clone())
                            },
                        });
                        store.command::<Vec<RouteRule>>(
                            "save_route_rules",
                            json!({ "rules": rules, "setupId": setup }),
                            cx,
                        );
                        LOCAL.with(|slot| {
                            let mut slot = slot.borrow_mut();
                            slot.value.clear();
                            slot.note.clear();
                        });
                        cx.notify();
                    });
                },
            )
        }));

    let value_field = {
        let target = store.clone();
        input(
            theme,
            &local.value,
            ".example.com or 10.0.0.0/8",
            &handles.value,
            move |next, _window, cx| {
                LOCAL.with(|slot| slot.borrow_mut().value = next);
                target.update(cx, |_store, cx| cx.notify());
            },
        )
    };
    let note_field = {
        let target = store.clone();
        input(
            theme,
            &local.note,
            "Optional",
            &handles.note,
            move |next, _window, cx| {
                LOCAL.with(|slot| slot.borrow_mut().note = next);
                target.update(cx, |_store, cx| cx.notify());
            },
        )
    };

    let match_target = store.clone();
    let action_target = store.clone();

    let rules_form = div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap(px(12.0))
        .pt(px(12.0))
        .child(
            div().w(px(170.0)).flex_none().child(picker_box(
                store,
                theme,
                cx,
                "routing.match",
                MATCH_TYPES
                    .iter()
                    .find(|(value, _)| *value == match_type)
                    .map(|(_, label)| *label)
                    .unwrap_or("Domain suffix"),
                &match_options,
                move |value, _window, cx| {
                    LOCAL.with(|slot| slot.borrow_mut().match_type = value);
                    match_target.update(cx, |_store, cx| cx.notify());
                },
            )),
        )
        .child(div().flex_1().min_w(px(190.0)).child(value_field))
        .child(
            div().w(px(140.0)).flex_none().child(picker_box(
                store,
                theme,
                cx,
                "routing.action",
                ACTIONS
                    .iter()
                    .find(|(value, _)| *value == action)
                    .map(|(_, label)| *label)
                    .unwrap_or("Direct"),
                &action_options,
                move |value, _window, cx| {
                    LOCAL.with(|slot| slot.borrow_mut().action = value);
                    action_target.update(cx, |_store, cx| cx.notify());
                },
            )),
        )
        .child(div().flex_1().min_w(px(150.0)).child(note_field))
        .child(div().w(px(120.0)).flex_none());

    let mut rules_body = div().flex().flex_col().gap(px(16.0));
    if rules.is_empty() {
        rules_body = rules_body.child(
            div()
                .rounded(px(8.0))
                .border_1()
                .border_dashed()
                .border_color(theme.hairline)
                .px_4()
                .py_4()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .text_center()
                .child(
                    "No custom route rules yet. Add one above to send a domain, address or port somewhere specific.",
                ),
        );
    } else {
        let mut list = div()
            .flex()
            .flex_col()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.hairline)
            .overflow_hidden();
        for rule in &rules {
            let row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x(px(12.0))
                .gap_y(px(8.0))
                .px_4()
                .py_3()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_3()
                        .child({
                            let target = store.clone();
                            let setup = setup_id.clone();
                            let id = rule.id.clone();
                            kit::switch(theme, rule.enabled, move |_event, _window, cx| {
                                target.update(cx, |store, cx| {
                                    let mut rules = store
                                        .bootstrap
                                        .as_ref()
                                        .and_then(|b| {
                                            b.setups
                                                .iter()
                                                .find(|item| item.setup.id == setup)
                                                .map(|item| item.setup.rules.clone())
                                        })
                                        .unwrap_or_default();
                                    for item in rules.iter_mut() {
                                        if item.id == id {
                                            item.enabled = !item.enabled;
                                        }
                                    }
                                    store.command::<Vec<RouteRule>>(
                                        "save_route_rules",
                                        json!({ "rules": rules, "setupId": setup }),
                                        cx,
                                    );
                                });
                            })
                        })
                        .child(
                            div()
                                .flex_none()
                                .rounded(px(5.0))
                                .bg(theme.muted)
                                .px(px(6.0))
                                .py(px(2.0))
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(theme.muted_foreground)
                                .child(match_name(rule.match_type)),
                        )
                        .child(
                            div()
                                .truncate()
                                .font_family(FONT_MONO)
                                .text_size(px(13.0))
                                .text_color(theme.foreground)
                                .child(rule.value.clone()),
                        )
                        .when(rule.note.is_some(), |line| {
                            line.child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(theme.muted_foreground)
                                    .child(rule.note.clone().unwrap_or_default()),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(match rule.action {
                                    RuleAction::Direct => theme.success,
                                    RuleAction::Block => theme.danger,
                                    RuleAction::Proxy => theme.primary_strong,
                                })
                                .child(action_name(rule.action)),
                        )
                        .child({
                            let target = store.clone();
                            let setup = setup_id.clone();
                            let id = rule.id.clone();
                            kit::icon_button(
                                theme,
                                ButtonVariant::Ghost,
                                ButtonSize::IconSmall,
                                Icon::Trash2,
                                move |_event, _window, cx| {
                                    target.update(cx, |store, cx| {
                                        let mut rules = store
                                            .bootstrap
                                            .as_ref()
                                            .and_then(|b| {
                                                b.setups
                                                    .iter()
                                                    .find(|item| item.setup.id == setup)
                                                    .map(|item| item.setup.rules.clone())
                                            })
                                            .unwrap_or_default();
                                        rules.retain(|item| item.id != id);
                                        store.command::<Vec<RouteRule>>(
                                            "save_route_rules",
                                            json!({ "rules": rules, "setupId": setup }),
                                            cx,
                                        );
                                    });
                                },
                            )
                        }),
                );
            list = list.child(row);
        }
        rules_body = rules_body.child(list);
    }

    let rules_card = kit::card(theme)
        .gap(px(16.0))
        .child(rules_header)
        .child(rules_form)
        .child(rules_body);

    let rules_section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(heading(
            theme,
            "Custom rules",
            "Rules are matched in the order they appear here.",
        ))
        .child(rules_card);

    // ----------------------------------------------------------- tester
    let destination = {
        let target = store.clone();
        input(
            theme,
            &query,
            "example.com, 192.168.1.1, or https://site.ir:443",
            &query_focus,
            move |next, _window, cx| {
                target.update(cx, |store, cx| {
                    store.page.route_query = next;
                    cx.notify();
                });
            },
        )
    };
    let port = {
        let target = store.clone();
        input(
            theme,
            &local.test_port,
            "443",
            &handles.test_port,
            move |next, _window, cx| {
                LOCAL.with(|slot| slot.borrow_mut().test_port = next);
                target.update(cx, |_store, cx| cx.notify());
            },
        )
    };

    let tester_card = kit::card(theme).gap(px(16.0)).child(
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.0))
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Destination (domain, URL, or IP)"),
                    )
                    .child(destination),
            )
            .child(
                div()
                    .w(px(120.0))
                    .flex_none()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Port (optional)"),
                    )
                    .child(port),
            )
            .child({
                let target = store.clone();
                let setup = setup_id.clone();
                kit::button_with_icon(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Default,
                    Some(Icon::Route),
                    "Test route",
                    move |_event, _window, cx| {
                        let query = target.read(cx).page.route_query.trim().to_string();
                        if query.is_empty() {
                            return;
                        }
                        let raw = LOCAL.with(|slot| slot.borrow().test_port.trim().to_string());
                        let port = raw.parse::<u16>().ok();
                        target.update(cx, |store, cx| {
                            store.fetch::<RouteTestResult, _>(
                                "test_route",
                                json!({ "query": query, "setupId": setup, "port": port }),
                                |_store, answer| {
                                    LOCAL.with(|slot| slot.borrow_mut().result = Some(answer));
                                },
                                cx,
                            );
                        });
                    },
                )
            }),
    );

    let mut tester_section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(kit::section_heading(theme, "Route tester"))
        .child(tester_card);

    if let Some(result) = &local.result {
        let variant = match result.action.as_str() {
            "block" => BadgeVariant::Danger,
            "direct" => BadgeVariant::Neutral,
            _ => BadgeVariant::Primary,
        };
        let mut path = div().flex().flex_wrap().items_center().gap_2().pt(px(4.0));
        for (index, step) in result.path.iter().enumerate() {
            if index > 0 {
                path = path.child(kit::icon(Icon::ArrowRight, 14.0, theme.muted_foreground));
            }
            path = path.child(
                div()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.hairline)
                    .bg(theme.card)
                    .px(px(10.0))
                    .py(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(step.label.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(theme.muted_foreground)
                            .child(step.detail.clone()),
                    ),
            );
        }

        tester_section = tester_section.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.panel)
                .p_4()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(kit::badge(theme, variant, result.action.to_uppercase()))
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .child(result.outbound_label.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "{} ({})",
                                    result.matched_rule, result.matched_source
                                )),
                        ),
                )
                .when(!result.path.is_empty(), |panel| panel.child(path)),
        );
    }

    // ------------------------------------------------------- rule sets
    let mut preset_buttons = div().flex().flex_wrap().gap(px(8.0));
    for (name, tag, url, what) in RULE_SET_PRESETS {
        let target = store.clone();
        let name = name.to_string();
        let tag = tag.to_string();
        let url = url.to_string();
        let what = what.to_string();
        preset_buttons = preset_buttons.child(kit::button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Small,
            Some(Icon::Plus),
            name.clone(),
            move |_event, _window, cx| {
                target.update(cx, |store, cx| {
                    let mut next = store.settings().cloned().unwrap_or_default();
                    if next.rule_sets.iter().any(|item| item.tag == tag) {
                        return;
                    }
                    next.rule_sets.push(RuleSetSubscription {
                        id: new_id("rs"),
                        tag: tag.clone(),
                        name: name.clone(),
                        url: url.clone(),
                        format: "binary".to_string(),
                        action: action_of(&what),
                        enabled: true,
                        update_interval_hours: 24,
                        last_updated: None,
                    });
                    store.save_settings(next, cx);
                });
            },
        ));
    }

    let format_options = vec![
        SelectOption::new("binary", "Binary (.srs)"),
        SelectOption::new("source", "Source (.json)"),
    ];
    let rs_format = if local.rs_format.is_empty() {
        "binary".to_string()
    } else {
        local.rs_format.clone()
    };
    let rs_action = if local.rs_action.is_empty() {
        "block".to_string()
    } else {
        local.rs_action.clone()
    };

    let format_target = store.clone();
    let rs_action_target = store.clone();

    let rule_sets_form = div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap(px(12.0))
        .child(
            div()
                .w(px(160.0))
                .flex_none()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Name"),
                )
                .child({
                    let target = store.clone();
                    input(
                        theme,
                        &local.rs_name,
                        "Custom blocklist",
                        &handles.rs_name,
                        move |next, _window, cx| {
                            LOCAL.with(|slot| slot.borrow_mut().rs_name = next);
                            target.update(cx, |_store, cx| cx.notify());
                        },
                    )
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(220.0))
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Remote .srs / .json URL"),
                )
                .child({
                    let target = store.clone();
                    input(
                        theme,
                        &local.rs_url,
                        "https://example.com/list.srs",
                        &handles.rs_url,
                        move |next, _window, cx| {
                            LOCAL.with(|slot| slot.borrow_mut().rs_url = next);
                            target.update(cx, |_store, cx| cx.notify());
                        },
                    )
                }),
        )
        .child(
            div()
                .w(px(120.0))
                .flex_none()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Format"),
                )
                .child(picker_box(
                    store,
                    theme,
                    cx,
                    "routing.rs_format",
                    if rs_format == "source" {
                        "Source (.json)"
                    } else {
                        "Binary (.srs)"
                    },
                    &format_options,
                    move |value, _window, cx| {
                        LOCAL.with(|slot| slot.borrow_mut().rs_format = value);
                        format_target.update(cx, |_store, cx| cx.notify());
                    },
                )),
        )
        .child(
            div()
                .w(px(120.0))
                .flex_none()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Action"),
                )
                .child(picker_box(
                    store,
                    theme,
                    cx,
                    "routing.rs_action",
                    ACTIONS
                        .iter()
                        .find(|(value, _)| *value == rs_action)
                        .map(|(_, label)| *label)
                        .unwrap_or("Block"),
                    &action_options,
                    move |value, _window, cx| {
                        LOCAL.with(|slot| slot.borrow_mut().rs_action = value);
                        rs_action_target.update(cx, |_store, cx| cx.notify());
                    },
                )),
        )
        .child({
            let target = store.clone();
            kit::button_with_icon(
                theme,
                ButtonVariant::Default,
                ButtonSize::Default,
                Some(Icon::Plus),
                "Add",
                move |_event, _window, cx| {
                    let name = LOCAL.with(|slot| slot.borrow().rs_name.trim().to_string());
                    let url = LOCAL.with(|slot| slot.borrow().rs_url.trim().to_string());
                    if name.is_empty() || url.is_empty() {
                        return;
                    }
                    let format = LOCAL.with(|slot| slot.borrow().rs_format.clone());
                    let what = LOCAL.with(|slot| slot.borrow().rs_action.clone());
                    target.update(cx, |store, cx| {
                        let mut next = store.settings().cloned().unwrap_or_default();
                        next.rule_sets.push(RuleSetSubscription {
                            id: new_id("rs"),
                            tag: tag_of(&name),
                            name: name.clone(),
                            url: url.clone(),
                            format: if format.is_empty() {
                                "binary".to_string()
                            } else {
                                format.clone()
                            },
                            action: action_of(&what),
                            enabled: true,
                            update_interval_hours: 24,
                            last_updated: None,
                        });
                        store.save_settings(next, cx);
                        LOCAL.with(|slot| {
                            let mut slot = slot.borrow_mut();
                            slot.rs_name.clear();
                            slot.rs_url.clear();
                        });
                        cx.notify();
                    });
                },
            )
        });

    let mut rule_sets_body = div().flex().flex_col().gap(px(16.0));
    if !settings.rule_sets.is_empty() {
        let mut list = div()
            .flex()
            .flex_col()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.hairline)
            .overflow_hidden();
        for item in &settings.rule_sets {
            let id = item.id.clone();
            let row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .px_4()
                .py_3()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_3()
                        .child({
                            let target = store.clone();
                            let id = id.clone();
                            kit::switch(theme, item.enabled, move |_event, _window, cx| {
                                target.update(cx, |store, cx| {
                                    let mut next = store.settings().cloned().unwrap_or_default();
                                    for rule in next.rule_sets.iter_mut() {
                                        if rule.id == id {
                                            rule.enabled = !rule.enabled;
                                        }
                                    }
                                    store.save_settings(next, cx);
                                });
                            })
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .child(item.name.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(theme.muted_foreground)
                                        .child(item.url.clone()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .child(kit::badge(
                            theme,
                            BadgeVariant::Neutral,
                            action_name(item.action),
                        ))
                        .child({
                            let target = store.clone();
                            let id = id.clone();
                            kit::icon_button(
                                theme,
                                ButtonVariant::Ghost,
                                ButtonSize::IconSmall,
                                Icon::Trash2,
                                move |_event, _window, cx| {
                                    target.update(cx, |store, cx| {
                                        let mut next =
                                            store.settings().cloned().unwrap_or_default();
                                        next.rule_sets.retain(|rule| rule.id != id);
                                        store.save_settings(next, cx);
                                    });
                                },
                            )
                        }),
                );
            list = list.child(row);
        }
        rule_sets_body = rule_sets_body.child(list);
    }

    let rule_sets_card = kit::card(theme)
        .gap(px(16.0))
        .child(preset_buttons)
        .child(rule_sets_form)
        .child(rule_sets_body);

    let rule_sets_section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(kit::section_heading(
            theme,
            "Rule-set subscriptions (SRS / GeoSite)",
        ))
        .child(rule_sets_card);

    // ------------------------------------------------------- split DNS
    let dns_form = div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(px(220.0))
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Domain suffix"),
                )
                .child({
                    let target = store.clone();
                    input(
                        theme,
                        &local.dns_domain,
                        "corp.internal or ir",
                        &handles.dns_domain,
                        move |next, _window, cx| {
                            LOCAL.with(|slot| slot.borrow_mut().dns_domain = next);
                            target.update(cx, |_store, cx| cx.notify());
                        },
                    )
                }),
        )
        .child(
            div()
                .w(px(220.0))
                .flex_none()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Resolver (direct / remote / DoH URL)"),
                )
                .child({
                    let target = store.clone();
                    input(
                        theme,
                        &local.dns_server,
                        "direct",
                        &handles.dns_server,
                        move |next, _window, cx| {
                            LOCAL.with(|slot| slot.borrow_mut().dns_server = next);
                            target.update(cx, |_store, cx| cx.notify());
                        },
                    )
                }),
        )
        .child({
            let target = store.clone();
            kit::button_with_icon(
                theme,
                ButtonVariant::Default,
                ButtonSize::Default,
                Some(Icon::Plus),
                "Add DNS rule",
                move |_event, _window, cx| {
                    let domain = LOCAL.with(|slot| slot.borrow().dns_domain.trim().to_string());
                    if domain.is_empty() {
                        return;
                    }
                    let server = LOCAL.with(|slot| slot.borrow().dns_server.trim().to_string());
                    target.update(cx, |store, cx| {
                        let mut next = store.settings().cloned().unwrap_or_default();
                        next.dns_rules.push(DnsRule {
                            id: new_id("dns"),
                            enabled: true,
                            domain_suffix: domain.clone(),
                            server: if server.is_empty() {
                                "direct".to_string()
                            } else {
                                server.clone()
                            },
                        });
                        store.save_settings(next, cx);
                        LOCAL.with(|slot| slot.borrow_mut().dns_domain.clear());
                        cx.notify();
                    });
                },
            )
        });

    let mut dns_body = div().flex().flex_col().gap(px(16.0));
    if !settings.dns_rules.is_empty() {
        let mut list = div()
            .flex()
            .flex_col()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.hairline)
            .overflow_hidden();
        for rule in &settings.dns_rules {
            let id = rule.id.clone();
            let row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .px_4()
                .py_3()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_3()
                        .child({
                            let target = store.clone();
                            let id = id.clone();
                            kit::switch(theme, rule.enabled, move |_event, _window, cx| {
                                target.update(cx, |store, cx| {
                                    let mut next = store.settings().cloned().unwrap_or_default();
                                    for item in next.dns_rules.iter_mut() {
                                        if item.id == id {
                                            item.enabled = !item.enabled;
                                        }
                                    }
                                    store.save_settings(next, cx);
                                });
                            })
                        })
                        .child(
                            div()
                                .truncate()
                                .font_family(FONT_MONO)
                                .text_size(px(13.0))
                                .text_color(theme.foreground)
                                .child(rule.domain_suffix.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .child(kit::badge(
                            theme,
                            BadgeVariant::Neutral,
                            rule.server.clone(),
                        ))
                        .child({
                            let target = store.clone();
                            let id = id.clone();
                            kit::icon_button(
                                theme,
                                ButtonVariant::Ghost,
                                ButtonSize::IconSmall,
                                Icon::Trash2,
                                move |_event, _window, cx| {
                                    target.update(cx, |store, cx| {
                                        let mut next =
                                            store.settings().cloned().unwrap_or_default();
                                        next.dns_rules.retain(|item| item.id != id);
                                        store.save_settings(next, cx);
                                    });
                                },
                            )
                        }),
                );
            list = list.child(row);
        }
        dns_body = dns_body.child(list);
    }

    let dns_card = kit::card(theme)
        .gap(px(16.0))
        .child(dns_form)
        .child(dns_body);

    let dns_section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(kit::section_heading(theme, "Split DNS rules"))
        .child(dns_card);

    // ------------------------------------------------------------- body
    let body = div()
        .flex_1()
        .p_4()
        .id(kit::next_id())
        .overflow_y_scroll()
        .child(
            div()
                .mx_auto()
                .w_full()
                .max_w(px(1024.0))
                .flex()
                .flex_col()
                .gap(px(32.0))
                .child(presets)
                .child(rules_section)
                .child(tester_section)
                .child(rule_sets_section)
                .child(dns_section),
        );

    div().flex().flex_col().h_full().child(header).child(body)
}
