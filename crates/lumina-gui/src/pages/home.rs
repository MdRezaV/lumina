//! The Home page: the tunnel, the server it runs through, local endpoints,
//! active profile/group, secondary setups, and live throughput.

use std::cell::RefCell;

use gpui::prelude::*;
use gpui::{div, px, App, ClipboardItem, Div, Entity, FocusHandle, Window};
use lumina_core::models::{ConnectionStatus, CoreType, ProxyMode, SetupView};
use serde_json::{json, Value};

use crate::app::format::{
    connection_copy, display_name, format_bytes, format_duration, format_remaining_days,
    format_speed, protocol_label,
};
use crate::app::nav::NavTab;
use crate::app::store::{Store, ToastKind};
use crate::theme::{Theme, FONT_MONO, FONT_SANS, RADIUS_MD};
use crate::ui::charts::{throughput_chart, tunnel_gauge};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    badge, button, button_with_icon, card, card_description, card_title, icon, icon_button,
    next_id, select_field, signal_bars, status_chip, text_field, usage_meter, BadgeVariant,
    ButtonSize, ButtonVariant, SelectOption,
};

#[derive(Default)]
struct HomeLocalState {
    listen_ip: String,
    socks_port: String,
    http_port: String,
    synced_settings_sig: String,
    focus_listen: Option<FocusHandle>,
    focus_socks: Option<FocusHandle>,
    focus_http: Option<FocusHandle>,
    copied: Option<String>,
    profile_open: bool,
    group_open: bool,
    updating_profile: bool,
}

thread_local! {
    static HOME_STATE: RefCell<HomeLocalState> = RefCell::new(HomeLocalState::default());
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let state = store.read(cx);
    let status = state.status().to_string();
    let traffic = state.traffic.clone();
    let settings = state.settings().cloned();
    let bootstrap = state.bootstrap.clone();
    let down_hist = state.down_history.clone();
    let up_hist = state.up_history.clone();

    let viewport_w: f32 = window.viewport_size().width.into();
    let narrow_page = viewport_w < 1040.0;
    let stack_middle = viewport_w < 1200.0;

    // Sync local endpoint input drafts cleanly when settings change from daemon.
    if let Some(s) = &settings {
        let sig = format!("{}:{}:{}", s.proxy_listen_host, s.mixed_port, s.http_port);
        HOME_STATE.with(|st| {
            let mut st = st.borrow_mut();
            if st.focus_listen.is_none() {
                st.focus_listen = Some(cx.focus_handle());
                st.focus_socks = Some(cx.focus_handle());
                st.focus_http = Some(cx.focus_handle());
            }
            if st.synced_settings_sig != sig {
                st.listen_ip = s.proxy_listen_host.clone();
                st.socks_port = s.mixed_port.to_string();
                st.http_port = s.http_port.to_string();
                st.synced_settings_sig = sig;
            }
        });
    }

    let (
        listen_draft,
        socks_draft,
        http_draft,
        focus_listen,
        focus_socks,
        focus_http,
        copied,
        profile_open,
        group_open,
        updating_profile,
    ) = HOME_STATE.with(|st| {
        let st = st.borrow();
        (
            st.listen_ip.clone(),
            st.socks_port.clone(),
            st.http_port.clone(),
            st.focus_listen.clone().unwrap_or_else(|| cx.focus_handle()),
            st.focus_socks.clone().unwrap_or_else(|| cx.focus_handle()),
            st.focus_http.clone().unwrap_or_else(|| cx.focus_handle()),
            st.copied.clone(),
            st.profile_open,
            st.group_open,
            st.updating_profile,
        )
    });

    let s_leak = store.clone();
    let s_lan = store.clone();
    let s_add = store.clone();

    let mut actions = div().flex().flex_wrap().items_center().gap_2();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        Some(Icon::ShieldCheck),
        "Leak test",
        move |_, _, cx| s_leak.update(cx, |s, cx| s.run_leak_test(cx)),
    ));
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        Some(Icon::QrCode),
        "Share on LAN",
        move |_, _, cx| s_lan.update(cx, |s, cx| s.open_lan_share(cx)),
    ));
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        Some(Icon::Plus),
        "Add profile",
        move |_, _, cx| {
            s_add.update(cx, |s, cx| {
                s.add_profile_open = true;
                s.add_profile_error = None;
                cx.notify();
            });
        },
    ));

    let header = crate::ui::kit::page_header(
        theme,
        "Home",
        Some(
            "Open the tunnel, pick the server that carries your traffic, and watch it flow."
                .to_string(),
        ),
        Some(actions),
    );

    // Check whether active core binary is installed.
    let active_core = settings
        .as_ref()
        .map(|s| match s.core_type {
            CoreType::SingBox => "sing-box",
            CoreType::Xray => "xray",
            CoreType::PattCore => "pattcore",
        })
        .unwrap_or("sing-box");
    let core_installed = bootstrap
        .as_ref()
        .map(|b| b.core_info.installed)
        .unwrap_or(true);

    let active_profile = bootstrap.as_ref().and_then(|bs| {
        bs.profiles
            .iter()
            .find(|p| Some(p.id.as_str()) == bs.active_profile_id.as_deref())
            .cloned()
    });
    let active_group = bootstrap.as_ref().and_then(|bs| {
        let gid = bs.active_group_id.as_deref()?;
        bs.groups.iter().find(|g| g.group.id == gid).cloned()
    });

    // Determine whether we have any server/group to connect with.
    let can_connect = active_group.is_some()
        || active_profile
            .as_ref()
            .map(|p| !p.nodes.is_empty())
            .unwrap_or(false)
        || status == "connected";

    // The gauge, with the words that say what it does.
    let (title, detail) = connection_copy(&status);
    let mut gauge = div().flex().flex_col().items_center().gap_3().pt_2();
    let target = store.clone();
    gauge = gauge.child(tunnel_gauge(
        theme,
        &status,
        if narrow_page { 176.0 } else { 204.0 },
        move |_, _window, cx| {
            if can_connect && core_installed {
                target.update(cx, |store, cx| store.toggle_tunnel(cx));
            } else if !core_installed {
                target.update(cx, |store, cx| {
                    store.toast_auto(
                        format!("Install {active_core} core before connecting."),
                        ToastKind::Error,
                        cx,
                    );
                });
            }
        },
    ));
    gauge = gauge.child(
        div()
            .font_family(FONT_SANS)
            .text_size(px(20.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(title),
    );
    gauge = gauge.child(
        div()
            .text_size(px(14.0))
            .text_color(theme.muted_foreground)
            .child(detail),
    );

    // Active node / group summary pill below the gauge.
    let active_node = active_profile.as_ref().and_then(|profile| {
        profile
            .nodes
            .iter()
            .find(|node| Some(node.id.as_str()) == profile.active_node_id.as_deref())
            .cloned()
    });

    let node_card = if let Some(group) = &active_group {
        let nav_s = store.clone();
        div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .max_w(px(440.0))
            .min_w_0()
            .rounded(px(12.0))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.panel)
            .px_3()
            .py_2()
            .cursor_pointer()
            .hover(|s| s.border_color(theme.hairline_strong))
            .child(icon(Icon::Users, 16.0, theme.primary_strong))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(group.group.name.clone()),
            )
            .child(badge(
                theme,
                BadgeVariant::Primary,
                format!("Group · {}", group.servers.len()),
            ))
            .child(icon(Icon::ChevronRight, 16.0, theme.muted_foreground))
            .id(next_id())
            .on_click(move |_, _, cx| nav_s.update(cx, |s, cx| s.set_tab(NavTab::Proxies, cx)))
    } else if let Some(node) = &active_node {
        let nav_s = store.clone();
        let ping_s = store.clone();
        let profile_id = active_profile.as_ref().map(|p| p.id.clone()).unwrap_or_default();
        let node_id = node.id.clone();
        let auto_select = settings.as_ref().map(|s| s.auto_select).unwrap_or(false);

        div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .max_w(px(440.0))
            .min_w_0()
            .rounded(px(12.0))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.panel)
            .px_3()
            .py_2()
            .cursor_pointer()
            .hover(|s| s.border_color(theme.hairline_strong))
            .child(icon(Icon::Radio, 16.0, theme.muted_foreground))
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
            .when(auto_select, |r| {
                r.child(badge(theme, BadgeVariant::Primary, "Auto"))
            })
            .child(badge(
                theme,
                BadgeVariant::Neutral,
                protocol_label(&node.protocol),
            ))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .px_1()
                    .py(px(2.0))
                    .rounded(px(6.0))
                    .hover(|s| s.bg(theme.accent))
                    .child(signal_bars(theme, node.latency_ms.map(|ms| ms as f64)))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(12.0))
                            .text_color(theme.muted_foreground)
                            .child(match node.latency_ms {
                                Some(ms) => format!("{} ms", ms),
                                None => "-".to_string(),
                            }),
                    )
                    .id(next_id())
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        ping_s.update(cx, |s, cx| {
                            s.command::<Value>(
                                "test_node_latency",
                                json!({ "profileId": profile_id, "nodeId": node_id }),
                                cx,
                            );
                        });
                    }),
            )
            .child(icon(Icon::ChevronRight, 16.0, theme.muted_foreground))
            .id(next_id())
            .on_click(move |_, _, cx| nav_s.update(cx, |s, cx| s.set_tab(NavTab::Proxies, cx)))
    } else {
        let nav_s = store.clone();
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .max_w(px(440.0))
            .min_w_0()
            .rounded(px(12.0))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.panel)
            .px_3()
            .py_2()
            .cursor_pointer()
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.muted_foreground)
                    .child("No server selected — pick one in Proxies"),
            )
            .child(icon(Icon::ChevronRight, 16.0, theme.muted_foreground))
            .id(next_id())
            .on_click(move |_, _, cx| nav_s.update(cx, |s, cx| s.set_tab(NavTab::Proxies, cx)))
    };

    // Proxy mode card (with strict min_w_0 + overflow_hidden so labels never bleed).
    let mode = settings
        .as_ref()
        .map(|settings| settings.proxy_mode.clone())
        .unwrap_or(ProxyMode::SystemProxy);
    let mut modes = card(theme);
    modes = modes.child(card_title(theme, "Proxy mode"));
    modes = modes.child(card_description(
        theme,
        "How the tunnel takes over the system traffic.",
    ));
    let mut list = div().mt_3().flex().flex_col().gap_2().min_w_0();
    for (kind, label, hint, mark) in [
        (
            ProxyMode::SystemProxy,
            "System proxy",
            "Route the browser and system apps",
            Icon::Globe,
        ),
        (
            ProxyMode::ProxyOnly,
            "Proxy only",
            "Just the apps that use the local ports",
            Icon::Plug,
        ),
        (
            ProxyMode::Tun,
            "TUN",
            "Capture every interface, including UDP",
            Icon::Network,
        ),
    ] {
        let selected = mode == kind;
        let mut row = div()
            .id(next_id())
            .flex()
            .items_start()
            .gap_3()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(8.0))
            .border_1()
            .border_color(if selected {
                theme.primary
            } else {
                theme.border
            })
            .bg(if selected {
                gpui::Hsla::from(theme.primary_soft.opacity(0.35))
            } else {
                gpui::transparent_black()
            })
            .px_3()
            .py_2()
            .cursor_pointer()
            .hover(|style| style.border_color(theme.primary_strong));

        let target = store.clone();
        let wanted = kind.clone();
        row = row.on_click(move |_, _window, cx| {
            target.update(cx, |store, cx| {
                if let Some(mut settings) = store.settings().cloned() {
                    settings.proxy_mode = wanted.clone();
                    store.save_settings(settings, cx);
                }
            });
        });

        row = row.child(icon(
            mark,
            16.0,
            if selected {
                theme.primary_strong
            } else {
                theme.muted_foreground
            },
        ));
        row = row.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .gap(px(2.0))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child(label),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(theme.muted_foreground)
                        .child(hint),
                ),
        );
        if selected {
            row = row.child(icon(Icon::Check, 16.0, theme.primary_strong));
        }
        list = list.child(row);
    }
    modes = modes.child(list);

    // Local endpoints card (effective host + copy pills + editable Listen IP & ports).
    let allow_lan = settings.as_ref().map(|s| s.allow_lan).unwrap_or(false);
    let mixed_port = settings.as_ref().map(|s| s.mixed_port).unwrap_or(10808);
    let http_port = settings.as_ref().map(|s| s.http_port).unwrap_or(10809);
    let listen_host = settings
        .as_ref()
        .map(|s| s.proxy_listen_host.clone())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let effective_host = if !allow_lan {
        "127.0.0.1".to_string()
    } else if listen_host.trim().is_empty() || listen_host == "0.0.0.0" || listen_host == "::" {
        "127.0.0.1".to_string()
    } else {
        listen_host.clone()
    };

    let mut endpoints = card(theme);
    endpoints = endpoints.child(card_title(theme, "Local endpoints"));
    endpoints = endpoints.child(card_description(
        theme,
        "Listen address and ports for the default connection.",
    ));

    let mut address_rows = div().mt_3().flex().flex_col().gap_2().min_w_0();
    for (tag, port) in [("SOCKS", mixed_port), ("HTTP", http_port)] {
        let ep = format!("{}:{}", effective_host, port);
        let ep_copy = ep.clone();
        let tag_s = tag.to_string();
        let is_copied = copied.as_deref() == Some(tag);
        let s_copy = store.clone();

        address_rows = address_rows.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .rounded(px(8.0))
                .border_1()
                .border_color(theme.border)
                .px_3()
                .py_2()
                .cursor_pointer()
                .hover(|s| s.bg(theme.accent))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground)
                                .child(tag),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(FONT_MONO)
                                .text_size(px(12.0))
                                .text_color(theme.foreground)
                                .child(ep),
                        ),
                )
                .child(icon(
                    if is_copied { Icon::Check } else { Icon::Copy },
                    14.0,
                    if is_copied {
                        theme.success
                    } else {
                        theme.muted_foreground
                    },
                ))
                .id(next_id())
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(ep_copy.clone()));
                    HOME_STATE.with(|st| st.borrow_mut().copied = Some(tag_s.clone()));
                    s_copy.update(cx, |s, cx| {
                        s.toast_auto(format!("Copied {tag_s} endpoint"), ToastKind::Success, cx);
                        cx.notify();
                    });
                }),
        );
    }
    endpoints = endpoints.child(address_rows);

    let s_preset_lo = store.clone();
    let s_preset_all = store.clone();
    let s_save_ep = store.clone();

    endpoints = endpoints.child(
        div()
            .mt_3()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .flex_wrap()
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Listen IP"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(preset_chip(
                        theme,
                        "127.0.0.1",
                        listen_draft == "127.0.0.1",
                        move |_, _, cx| {
                            HOME_STATE.with(|st| {
                                st.borrow_mut().listen_ip = "127.0.0.1".to_string();
                            });
                            s_preset_lo.update(cx, |s, cx| {
                                if let Some(mut settings) = s.settings().cloned() {
                                    settings.proxy_listen_host = "127.0.0.1".to_string();
                                    s.save_settings(settings, cx);
                                }
                            });
                        },
                    ))
                    .child(preset_chip(
                        theme,
                        "0.0.0.0",
                        listen_draft == "0.0.0.0",
                        move |_, _, cx| {
                            HOME_STATE.with(|st| {
                                st.borrow_mut().listen_ip = "0.0.0.0".to_string();
                            });
                            s_preset_all.update(cx, |s, cx| {
                                if let Some(mut settings) = s.settings().cloned() {
                                    settings.proxy_listen_host = "0.0.0.0".to_string();
                                    s.save_settings(settings, cx);
                                }
                            });
                        },
                    )),
            ),
    );

    let s_re_listen = store.clone();
    let s_re_socks = store.clone();
    let s_re_http = store.clone();

    endpoints = endpoints
        .child(
            div()
                .mt(px(6.0))
                .child(text_field(
                    theme,
                    &listen_draft,
                    "127.0.0.1",
                    &focus_listen,
                    move |val, _, cx| {
                        HOME_STATE.with(|st| st.borrow_mut().listen_ip = val);
                        s_re_listen.update(cx, |_, cx| cx.notify());
                    },
                )),
        )
        .child(
            div()
                .mt_2()
                .flex()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted_foreground)
                                .child("SOCKS port"),
                        )
                        .child(text_field(
                            theme,
                            &socks_draft,
                            "10808",
                            &focus_socks,
                            move |val, _, cx| {
                                HOME_STATE.with(|st| st.borrow_mut().socks_port = val);
                                s_re_socks.update(cx, |_, cx| cx.notify());
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted_foreground)
                                .child("HTTP port"),
                        )
                        .child(text_field(
                            theme,
                            &http_draft,
                            "10809",
                            &focus_http,
                            move |val, _, cx| {
                                HOME_STATE.with(|st| st.borrow_mut().http_port = val);
                                s_re_http.update(cx, |_, cx| cx.notify());
                            },
                        )),
                ),
        )
        .child(
            div()
                .mt_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child(if allow_lan {
                            "LAN sharing is enabled."
                        } else {
                            "LAN sharing is off, so the proxy listens on 127.0.0.1."
                        }),
                )
                .child(button(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::ExtraSmall,
                    "Apply",
                    move |_, _, cx| {
                        let (host, sp, hp) = HOME_STATE.with(|st| {
                            let st = st.borrow();
                            (
                                st.listen_ip.trim().to_string(),
                                st.socks_port.trim().parse::<u16>().ok(),
                                st.http_port.trim().parse::<u16>().ok(),
                            )
                        });
                        s_save_ep.update(cx, |s, cx| {
                            let Some(mixed) = sp.filter(|p| *p > 0) else {
                                s.toast_auto("Invalid SOCKS port".to_string(), ToastKind::Error, cx);
                                return;
                            };
                            let Some(http) = hp.filter(|p| *p > 0) else {
                                s.toast_auto("Invalid HTTP port".to_string(), ToastKind::Error, cx);
                                return;
                            };
                            if let Some(mut settings) = s.settings().cloned() {
                                settings.proxy_listen_host = if host.is_empty() {
                                    "127.0.0.1".to_string()
                                } else {
                                    host
                                };
                                settings.mixed_port = mixed;
                                settings.http_port = http;
                                s.save_settings(settings, cx);
                            }
                        });
                    },
                )),
        );

    // Active profile & Active group selector card.
    let profiles = bootstrap
        .as_ref()
        .map(|b| b.profiles.clone())
        .unwrap_or_default();
    let groups = bootstrap
        .as_ref()
        .map(|b| b.groups.clone())
        .unwrap_or_default();

    let profile_options: Vec<SelectOption> = profiles
        .iter()
        .map(|p| SelectOption::new(&p.id, display_name(&p.name)))
        .collect();
    let profile_label = active_profile
        .as_ref()
        .map(|p| display_name(&p.name))
        .unwrap_or_else(|| "No profile".to_string());

    let s_ptog = store.clone();
    let s_ppick = store.clone();
    let s_prefresh = store.clone();
    let active_pid = active_profile.as_ref().map(|p| p.id.clone());

    let mut active_card = card(theme);
    active_card = active_card.child(card_title(theme, "Active profile"));
    active_card = active_card.child(card_description(
        theme,
        "The subscription or group the tunnel draws its servers from.",
    ));
    active_card = active_card.child(
        div()
            .mt_3()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(div().flex_1().min_w_0().child(select_field(
                theme,
                &profile_label,
                &profile_options,
                profile_open,
                move |_, _, cx| {
                    HOME_STATE.with(|st| {
                        let mut st = st.borrow_mut();
                        st.profile_open = !st.profile_open;
                        st.group_open = false;
                    });
                    s_ptog.update(cx, |_, cx| cx.notify());
                },
                move |pid, _, cx| {
                    HOME_STATE.with(|st| st.borrow_mut().profile_open = false);
                    s_ppick.update(cx, |s, cx| {
                        s.command::<Value>("set_active_profile", json!({ "profileId": pid }), cx);
                    });
                },
            )))
            .child(icon_button(
                theme,
                ButtonVariant::Outline,
                ButtonSize::Icon,
                if updating_profile {
                    Icon::Loader2
                } else {
                    Icon::RotateCw
                },
                move |_, _, cx| {
                    if let Some(pid) = active_pid.clone() {
                        HOME_STATE.with(|st| st.borrow_mut().updating_profile = true);
                        s_prefresh.update(cx, |s, cx| {
                            s.fetch::<Value, _>(
                                "update_profile_subscription",
                                json!({ "profileId": pid }),
                                |store, _| {
                                    HOME_STATE.with(|st| st.borrow_mut().updating_profile = false);
                                    store.toast("Subscription updated".to_string(), ToastKind::Success);
                                },
                                cx,
                            );
                        });
                    }
                },
            )),
    );

    if !groups.is_empty() {
        let mut group_options = vec![SelectOption::new("", "None (use active profile server)")];
        for g in &groups {
            group_options.push(SelectOption::new(
                &g.group.id,
                format!("{} ({})", g.group.name, g.servers.len()),
            ));
        }
        let group_label = active_group
            .as_ref()
            .map(|g| format!("{} ({})", g.group.name, g.servers.len()))
            .unwrap_or_else(|| "None (single server)".to_string());
        let s_gtog = store.clone();
        let s_gpick = store.clone();

        active_card = active_card.child(
            div()
                .mt_2()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child("Active group override"),
                )
                .child(select_field(
                    theme,
                    &group_label,
                    &group_options,
                    group_open,
                    move |_, _, cx| {
                        HOME_STATE.with(|st| {
                            let mut st = st.borrow_mut();
                            st.group_open = !st.group_open;
                            st.profile_open = false;
                        });
                        s_gtog.update(cx, |_, cx| cx.notify());
                    },
                    move |gid, _, cx| {
                        HOME_STATE.with(|st| st.borrow_mut().group_open = false);
                        s_gpick.update(cx, |s, cx| {
                            let val = if gid.is_empty() {
                                Value::Null
                            } else {
                                json!(gid)
                            };
                            s.command::<Value>("set_active_group", json!({ "groupId": val }), cx);
                        });
                    },
                )),
        );
    }

    if let Some(profile) = &active_profile {
        if let Some(info) = &profile.subscription_info {
            if let Some(total) = info.total.filter(|t| *t > 0) {
                let used = info.upload.unwrap_or(0) + info.download.unwrap_or(0);
                active_card = active_card.child(div().mt_3().child(usage_meter(theme, used, total)));
            }
        }
        active_card = active_card.child(
            div()
                .mt_3()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child(format!("{} servers", profile.nodes.len()))
                .child(
                    format_remaining_days(
                        profile
                            .subscription_info
                            .as_ref()
                            .and_then(|info| info.expire),
                    )
                    .unwrap_or_default(),
                ),
        );
    }

    // Secondary setups card (setups that have an active/secondary connection or non-default setups).
    let setups = bootstrap
        .as_ref()
        .map(|b| b.setups.clone())
        .unwrap_or_default();
    let secondary_setups: Vec<&SetupView> = setups
        .iter()
        .filter(|s| !s.setup.default || s.status == ConnectionStatus::Connected)
        .collect();

    let mut secondary_card = None;
    if !secondary_setups.is_empty() {
        let mut sc = card(theme);
        sc = sc.child(card_title(theme, "Other setups"));
        sc = sc.child(card_description(
            theme,
            "Secondary tunnel configurations and ports.",
        ));
        let mut s_list = div().mt_3().flex().flex_col().gap_2().min_w_0();
        for sv in secondary_setups {
            let st_str = crate::app::format::status_str(&sv.status);
            let running = st_str == "connected";
            let sid_toggle = sv.setup.id.clone();
            let sid_del = sv.setup.id.clone();
            let core_name = match sv.core_type {
                CoreType::SingBox => "sing-box",
                CoreType::Xray => "xray",
                CoreType::PattCore => "pattcore",
            };
            let s_tog = store.clone();
            let s_del = store.clone();

            s_list = s_list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .min_w_0()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(theme.hairline)
                    .px(px(10.0))
                    .py(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.foreground)
                                    .child(sv.setup.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(FONT_MONO)
                                    .text_size(px(11.0))
                                    .text_color(theme.muted_foreground)
                                    .child(format!(
                                        "{} · SOCKS {} / HTTP {}",
                                        core_name, sv.setup.mixed_port, sv.setup.http_port
                                    )),
                            ),
                    )
                    .child(status_chip(theme, st_str))
                    .child(icon_button(
                        theme,
                        ButtonVariant::Outline,
                        ButtonSize::IconSmall,
                        if running { Icon::Square } else { Icon::Play },
                        move |_, _, cx| {
                            s_tog.update(cx, |s, cx| {
                                let cmd = if running {
                                    "disconnect_setup"
                                } else {
                                    "connect_setup"
                                };
                                s.command::<Value>(cmd, json!({ "setupId": sid_toggle }), cx);
                            });
                        },
                    ))
                    .when(!sv.setup.default, |row| {
                        row.child(icon_button(
                            theme,
                            ButtonVariant::Ghost,
                            ButtonSize::IconSmall,
                            Icon::Trash2,
                            move |_, _, cx| {
                                s_del.update(cx, |s, cx| {
                                    s.command::<Value>(
                                        "delete_setup",
                                        json!({ "setupId": sid_del }),
                                        cx,
                                    );
                                });
                            },
                        ))
                    }),
            );
        }
        sc = sc.child(s_list);
        secondary_card = Some(sc);
    }

    // Live traffic chart card.
    let mut traffic_card = card(theme);
    traffic_card = traffic_card.child(card_title(theme, "Traffic"));
    traffic_card = traffic_card.child(card_description(
        theme,
        "Live throughput over the open tunnel.",
    ));
    traffic_card = traffic_card.child(
        div()
            .mt_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(throughput_chart(theme, &down_hist, &up_hist, 64.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_8()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme.muted_foreground)
                                    .child("Down"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(FONT_MONO)
                                    .text_size(px(14.0))
                                    .text_color(theme.foreground)
                                    .child(format_speed(traffic.down_speed as f64)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme.muted_foreground)
                                    .child("Up"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(FONT_MONO)
                                    .text_size(px(14.0))
                                    .text_color(theme.foreground)
                                    .child(format_speed(traffic.up_speed as f64)),
                            ),
                    ),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(theme.hairline)
                    .pt_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(12.0))
                            .text_color(theme.muted_foreground)
                            .child(format_bytes((traffic.total_up + traffic.total_down) as f64)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(12.0))
                            .text_color(theme.muted_foreground)
                            .child(format_duration(traffic.uptime_secs)),
                    ),
            ),
    );

    let mut left_col = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4();

    if !core_installed {
        let dl_core = store.clone();
        let core_name = active_core.to_string();
        left_col = left_col.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .rounded(px(12.0))
                .border_1()
                .border_color(theme.warning)
                .bg(theme.warning_soft)
                .px_4()
                .py_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(format!("{} core binary not found", active_core)),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.muted_foreground)
                                .child("Download the core binary before starting the tunnel."),
                        ),
                )
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Default,
                    ButtonSize::Small,
                    Some(Icon::Download),
                    format!("Download {}", active_core),
                    move |_, _, cx| {
                        dl_core.update(cx, |s, cx| {
                            s.command::<Value>(
                                "download_core",
                                json!({ "core": core_name }),
                                cx,
                            );
                        });
                    },
                )),
        );
    }

    let middle_grid = if stack_middle {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .min_w_0()
            .child(modes)
            .child(endpoints)
    } else {
        div()
            .flex()
            .gap_4()
            .min_w_0()
            .child(modes.flex_1().min_w_0())
            .child(endpoints.flex_1().min_w_0())
    };

    left_col = left_col
        .child(gauge)
        .child(div().flex().justify_center().w_full().min_w_0().child(node_card))
        .child(middle_grid);

    let mut aside = div()
        .flex()
        .flex_col()
        .gap_4()
        .min_w_0()
        .child(active_card)
        .child(traffic_card);
    if let Some(sec) = secondary_card {
        aside = aside.child(sec);
    }

    let mut body = div()
        .flex_1()
        .flex()
        .gap_4()
        .p_4()
        .id("home-body")
        .overflow_y_scroll();

    if narrow_page {
        body = body
            .flex_col()
            .child(left_col)
            .child(aside.w_full());
    } else {
        body = body
            .flex_row()
            .child(left_col)
            .child(aside.w(px(332.0)).flex_none());
    }

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(header)
        .child(body)
}

fn preset_chip(
    theme: &Theme,
    label: &str,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .rounded(px(6.0))
        .border_1()
        .border_color(if active { theme.primary } else { theme.hairline })
        .bg(if active {
            theme.primary_soft
        } else {
            theme.panel
        })
        .px_2()
        .py(px(2.0))
        .font_family(FONT_MONO)
        .text_size(px(11.0))
        .text_color(if active {
            theme.primary_strong
        } else {
            theme.muted_foreground
        })
        .cursor_pointer()
        .child(label.to_string())
        .id(next_id())
        .on_click(on_click)
}
