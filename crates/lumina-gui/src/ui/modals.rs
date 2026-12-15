//! Global modal overlays shared across the interface: CommandPalette,
//! AddProfileModal, LeakTestModal, LanShareModal, and SpeedTestModal.

use gpui::{div, prelude::*, px, ClipboardItem, Context, Div, Entity};
use serde_json::{json, Value};

use crate::app::format::display_name;
use crate::app::nav::NavTab;
use crate::app::store::{SpeedTestScope, Store, ToastKind};
use crate::theme::{Theme, ThemeKind, FONT_MONO, RADIUS_LG, RADIUS_MD, RADIUS_XL};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    badge, button, button_with_icon, empty_state, icon, icon_button, next_id, qr_canvas,
    select_field, separator, status_dot, switch, text_field, text_field_opts, BadgeVariant,
    ButtonSize, ButtonVariant, SelectOption, TextFieldOptions,
};

/// Renders whichever global modal is currently active on `Store`, if any.
pub fn render_modals(store: &Store, entity: Entity<Store>) -> Option<Div> {
    if store.command_palette_open {
        return Some(render_command_palette(store, entity));
    }
    if store.add_profile_open {
        return Some(render_add_profile_modal(store, entity));
    }
    if store.leak_test_open {
        return Some(render_leak_test_modal(store, entity));
    }
    if store.lan_share_open {
        return Some(render_lan_share_modal(store, entity));
    }
    if store.speed_test_modal_open {
        return Some(render_speed_test_modal(store, entity));
    }
    None
}

fn modal_backdrop(
    theme: &Theme,
    width: f32,
    on_close: impl Fn(&mut gpui::Window, &mut gpui::App) + Clone + 'static,
    body: Div,
) -> Div {
    let close_bg = on_close.clone();
    div().absolute().inset_0().child(
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(gpui::rgba(0x00000090))
            .id(next_id())
            .on_click(move |_event, window, cx| close_bg(window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(width))
                    .max_w_full()
                    .max_h(px(640.0))
                    .min_w_0()
                    .rounded(px(RADIUS_XL))
                    .bg(theme.card)
                    .border_1()
                    .border_color(theme.hairline_strong)
                    .shadow_lg()
                    .overflow_hidden()
                    .id(next_id())
                    .on_click(|_event, _window, cx| cx.stop_propagation())
                    .child(body),
            ),
    )
}

#[derive(Clone)]
struct PaletteEntry {
    group: &'static str,
    title: String,
    subtitle: String,
    icon: Icon,
    action: PaletteAction,
}

#[derive(Clone)]
enum PaletteAction {
    ToggleTunnel,
    SwitchTab(NavTab),
    OpenAddProfile,
    OpenLeakTest,
    OpenLanShare,
    OpenSpeedTest,
    Refresh,
    ClearLogs,
    ApplyTheme(&'static str),
    ConnectSetup(String),
    SelectGroup(String),
    SelectServer { profile_id: String, node_id: String },
}

fn palette_entries(store: &Store) -> Vec<PaletteEntry> {
    let mut items = Vec::new();
    let connected = store.status() == "connected";
    items.push(PaletteEntry {
        group: "Actions",
        title: if connected {
            "Disconnect tunnel".to_string()
        } else {
            "Connect tunnel".to_string()
        },
        subtitle: "Toggle active VPN / proxy connection".to_string(),
        icon: Icon::Power,
        action: PaletteAction::ToggleTunnel,
    });
    items.push(PaletteEntry {
        group: "Actions",
        title: "Add subscription or proxy URI".to_string(),
        subtitle: "Import URL, paste link, file, or QR image".to_string(),
        icon: Icon::Plus,
        action: PaletteAction::OpenAddProfile,
    });
    items.push(PaletteEntry {
        group: "Actions",
        title: "Run IP & DNS leak test".to_string(),
        subtitle: "Compare direct vs proxied egress IP and resolvers".to_string(),
        icon: Icon::ShieldCheck,
        action: PaletteAction::OpenLeakTest,
    });
    items.push(PaletteEntry {
        group: "Actions",
        title: "Share proxy on LAN".to_string(),
        subtitle: "View LAN endpoints and QR setup".to_string(),
        icon: Icon::Share2,
        action: PaletteAction::OpenLanShare,
    });
    items.push(PaletteEntry {
        group: "Actions",
        title: "Run bandwidth speed test".to_string(),
        subtitle: "Measure download/upload throughput".to_string(),
        icon: Icon::Zap,
        action: PaletteAction::OpenSpeedTest,
    });
    items.push(PaletteEntry {
        group: "Actions",
        title: "Refresh service state".to_string(),
        subtitle: "Reload bootstrap state from daemon".to_string(),
        icon: Icon::RefreshCw,
        action: PaletteAction::Refresh,
    });
    items.push(PaletteEntry {
        group: "Actions",
        title: "Clear logs".to_string(),
        subtitle: "Empty buffered daemon log entries".to_string(),
        icon: Icon::Trash2,
        action: PaletteAction::ClearLogs,
    });

    for (id, label) in [
        ("dark", "Theme: Dark"),
        ("light", "Theme: Light"),
        ("black", "Theme: Black"),
        ("system", "Theme: System"),
    ] {
        items.push(PaletteEntry {
            group: "Appearance",
            title: label.to_string(),
            subtitle: "Switch color theme".to_string(),
            icon: Icon::SlidersHorizontal,
            action: PaletteAction::ApplyTheme(id),
        });
    }

    for (_section, tabs) in NavTab::groups() {
        for tab in tabs {
            items.push(PaletteEntry {
                group: "Pages",
                title: format!("Go to {}", tab.label()),
                subtitle: format!("Open {} section", tab.label()),
                icon: tab.icon(),
                action: PaletteAction::SwitchTab(tab),
            });
        }
    }

    if let Some(bs) = &store.bootstrap {
        for setup in &bs.setups {
            let core_name = match setup.core_type {
                lumina_core::models::CoreType::SingBox => "SING-BOX",
                lumina_core::models::CoreType::Xray => "XRAY",
                lumina_core::models::CoreType::PattCore => "PATTCORE",
            };
            items.push(PaletteEntry {
                group: "Setups",
                title: setup.setup.name.clone(),
                subtitle: format!("Connect setup · {} core", core_name),
                icon: Icon::Workflow,
                action: PaletteAction::ConnectSetup(setup.setup.id.clone()),
            });
        }
        for group in &bs.groups {
            items.push(PaletteEntry {
                group: "Groups",
                title: group.group.name.clone(),
                subtitle: format!("Set active group ({} servers)", group.servers.len()),
                icon: Icon::Users,
                action: PaletteAction::SelectGroup(group.group.id.clone()),
            });
        }
        for profile in &bs.profiles {
            for node in profile.nodes.iter().take(30) {
                items.push(PaletteEntry {
                    group: "Servers",
                    title: display_name(&node.name),
                    subtitle: format!(
                        "{} · {}:{}",
                        profile.name, node.server, node.port
                    ),
                    icon: Icon::Globe,
                    action: PaletteAction::SelectServer {
                        profile_id: profile.id.clone(),
                        node_id: node.id.clone(),
                    },
                });
            }
        }
    }

    let query = store.command_query.trim().to_lowercase();
    if query.is_empty() {
        return items.into_iter().take(18).collect();
    }
    items
        .into_iter()
        .filter(|entry| {
            entry.title.to_lowercase().contains(&query)
                || entry.subtitle.to_lowercase().contains(&query)
                || entry.group.to_lowercase().contains(&query)
        })
        .take(24)
        .collect()
}

fn execute_palette_action(
    action: PaletteAction,
    store: &mut Store,
    cx: &mut Context<Store>,
) {
    store.command_palette_open = false;
    store.command_query.clear();
    store.command_cursor = 0;
    match action {
        PaletteAction::ToggleTunnel => store.toggle_tunnel(cx),
        PaletteAction::SwitchTab(tab) => store.set_tab(tab, cx),
        PaletteAction::OpenAddProfile => {
            store.add_profile_open = true;
            store.add_profile_error = None;
        }
        PaletteAction::OpenLeakTest => store.run_leak_test(cx),
        PaletteAction::OpenLanShare => store.open_lan_share(cx),
        PaletteAction::OpenSpeedTest => {
            store.speed_test_scope = SpeedTestScope::All;
            store.speed_test_modal_open = true;
        }
        PaletteAction::Refresh => store.refresh(cx),
        PaletteAction::ClearLogs => {
            store.logs.clear();
            store.command::<Value>("clear_logs", json!({}), cx);
        }
        PaletteAction::ApplyTheme(name) => {
            if let Some(mut settings) = store.settings().cloned() {
                settings.theme = match name {
                    "light" => lumina_core::models::ThemeMode::Light,
                    "black" => lumina_core::models::ThemeMode::Black,
                    "system" => lumina_core::models::ThemeMode::System,
                    _ => lumina_core::models::ThemeMode::Dark,
                };
                let _ = ThemeKind::from_str(name);
                store.save_settings(settings, cx);
            }
        }
        PaletteAction::ConnectSetup(id) => {
            store.command::<Value>("connect_setup", json!({ "setupId": id }), cx);
        }
        PaletteAction::SelectGroup(id) => {
            store.command::<Value>("set_active_group", json!({ "groupId": id }), cx);
        }
        PaletteAction::SelectServer {
            profile_id,
            node_id,
        } => {
            store.command::<Value>(
                "select_proxy_node",
                json!({ "profileId": profile_id, "nodeId": node_id }),
                cx,
            );
        }
    }
    cx.notify();
}

fn render_command_palette(store: &Store, entity: Entity<Store>) -> Div {
    let theme = &store.theme;
    let entries = palette_entries(store);
    let cursor = store.command_cursor.min(entries.len().saturating_sub(1));

    let e_search = entity.clone();
    let e_keys = entity.clone();
    let entries_for_keys = entries.clone();

    let mut list = div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .max_h(px(360.0))
        .id(next_id())
        .overflow_y_scroll();

    if entries.is_empty() {
        list = list.child(empty_state(
            theme,
            "No matching commands",
            "Try another keyword or clear the search filter.",
        ));
    } else {
        let mut last_group = "";
        for (idx, item) in entries.into_iter().enumerate() {
            if item.group != last_group {
                last_group = item.group;
                list = list.child(
                    div()
                        .px_2()
                        .pt_2()
                        .pb_1()
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(item.group),
                );
            }
            let selected = idx == cursor;
            let action = item.action.clone();
            let e_pick = entity.clone();
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .w_full()
                    .min_w_0()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(RADIUS_MD))
                    .bg(if selected {
                        theme.accent
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .hover(|s| s.bg(theme.accent))
                    .cursor_pointer()
                    .child(icon(item.icon, 15.0, theme.muted_foreground))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.foreground)
                                    .child(item.title),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(theme.muted_foreground)
                                    .child(item.subtitle),
                            ),
                    )
                    .id(next_id())
                    .on_click(move |_, _, cx| {
                        let action = action.clone();
                        e_pick.update(cx, |s, cx| execute_palette_action(action, s, cx));
                    }),
            );
        }
    }

    let body = div()
        .flex()
        .flex_col()
        .min_w_0()
        .on_key_down(move |event, _window, cx| {
            let key = event.keystroke.key.as_str();
            match key {
                "escape" => {
                    e_keys.update(cx, |s, cx| {
                        s.command_palette_open = false;
                        cx.notify();
                    });
                }
                "down" => {
                    let count = entries_for_keys.len();
                    e_keys.update(cx, |s, cx| {
                        if count > 0 {
                            s.command_cursor = (s.command_cursor + 1) % count;
                        }
                        cx.notify();
                    });
                }
                "up" => {
                    let count = entries_for_keys.len();
                    e_keys.update(cx, |s, cx| {
                        if count > 0 {
                            s.command_cursor = s.command_cursor.checked_sub(1).unwrap_or(count - 1);
                        }
                        cx.notify();
                    });
                }
                "enter" => {
                    if let Some(entry) = entries_for_keys.get(cursor).cloned() {
                        e_keys.update(cx, |s, cx| execute_palette_action(entry.action, s, cx));
                    }
                }
                _ => {}
            }
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(theme.hairline)
                .child(icon(Icon::Search, 15.0, theme.muted_foreground))
                .child(div().flex_1().min_w_0().child(text_field(
                    theme,
                    &store.command_query,
                    "Type a command, page, setup, group, or server...",
                    &store.focus.command_query,
                    move |val, _, cx| {
                        e_search.update(cx, |s, cx| {
                            s.command_query = val;
                            s.command_cursor = 0;
                            cx.notify();
                        });
                    },
                )))
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::X,
                    {
                        let e = entity.clone();
                        move |_, _, cx| {
                            e.update(cx, |s, cx| {
                                s.command_palette_open = false;
                                cx.notify();
                            });
                        }
                    },
                )),
        )
        .child(list)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(theme.hairline)
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .child("Up/Down navigate · Enter run")
                .child("Esc close"),
        );

    let e_close = entity.clone();
    modal_backdrop(
        theme,
        560.0,
        move |_, cx| {
            e_close.update(cx, |s, cx| {
                s.command_palette_open = false;
                cx.notify();
            });
        },
        body,
    )
}

fn render_add_profile_modal(store: &Store, entity: Entity<Store>) -> Div {
    let theme = &store.theme;
    let e_name = entity.clone();
    let e_url = entity.clone();
    let e_paste = entity.clone();
    let e_file = entity.clone();
    let e_qr = entity.clone();
    let e_submit = entity.clone();
    let e_cancel = entity.clone();
    let e_x = entity.clone();

    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p_4()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("Add profile"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.muted_foreground)
                                .child("Paste a subscription URL, proxy link, Clash YAML, or import a file / QR image."),
                        ),
                )
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::X,
                    move |_, _, cx| {
                        e_x.update(cx, |s, cx| {
                            s.add_profile_open = false;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Name (optional)"),
                )
                .child(text_field(
                    theme,
                    &store.add_profile_name,
                    "Work, Personal, Backup...",
                    &store.focus.add_profile_name,
                    move |val, _, cx| {
                        e_name.update(cx, |s, cx| {
                            s.add_profile_name = val;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Subscription URL, link, or config"),
                )
                .child(text_field_opts(
                    theme,
                    &store.add_profile_url,
                    "https://... or vless:// / vmess:// / trojan:// / ss:// / hy2://",
                    &store.focus.add_profile_url,
                    TextFieldOptions {
                        multiline: true,
                        monospace: true,
                        masked: false,
                    },
                    move |val, _, cx| {
                        e_url.update(cx, |s, cx| {
                            s.add_profile_url = val;
                            s.add_profile_error = None;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
                    Some(Icon::Copy),
                    "Paste",
                    move |_, _, cx| {
                        let pasted = cx.read_from_clipboard().and_then(|c| c.text());
                        e_paste.update(cx, |s, cx| {
                            if let Some(text) = pasted {
                                s.add_profile_url = text;
                                s.add_profile_error = None;
                            } else {
                                s.add_profile_error =
                                    Some("Clipboard does not contain text.".to_string());
                            }
                            cx.notify();
                        });
                    },
                ))
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
                    Some(Icon::Upload),
                    "Import file",
                    move |_, _, cx| {
                        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: false,
                            prompt: Some("Select profile or subscription file".into()),
                        });
                        let e_inner = e_file.clone();
                        cx.spawn(async move |cx| {
                            let picked = rx.await.ok().and_then(|r| r.ok()).flatten();
                            let Some(path) = picked.and_then(|mut v| v.pop()) else {
                                return;
                            };
                            let text = std::fs::read_to_string(&path);
                            let stem = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_string();
                            let _ = e_inner.update(cx, |s, cx| {
                                match text {
                                    Ok(body) => {
                                        s.add_profile_url = body;
                                        if s.add_profile_name.trim().is_empty() && !stem.is_empty() {
                                            s.add_profile_name = stem;
                                        }
                                        s.add_profile_error = None;
                                    }
                                    Err(err) => {
                                        s.add_profile_error =
                                            Some(format!("Could not read file: {err}"));
                                    }
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                    },
                ))
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
                    Some(Icon::QrCode),
                    "Decode QR image",
                    move |_, _, cx| {
                        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: false,
                            prompt: Some("Select QR code image".into()),
                        });
                        let e_inner = e_qr.clone();
                        cx.spawn(async move |cx| {
                            let picked = rx.await.ok().and_then(|r| r.ok()).flatten();
                            let Some(path) = picked.and_then(|mut v| v.pop()) else {
                                return;
                            };
                            let decoded = decode_qr_image(&path);
                            let _ = e_inner.update(cx, |s, cx| {
                                match decoded {
                                    Ok(payload) => {
                                        s.add_profile_url = payload;
                                        s.add_profile_error = None;
                                        s.toast_auto(
                                            "QR code decoded".to_string(),
                                            ToastKind::Success,
                                            cx,
                                        );
                                    }
                                    Err(err) => {
                                        s.add_profile_error = Some(err);
                                    }
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                    },
                )),
        );

    if let Some(err) = &store.add_profile_error {
        content = content.child(
            div()
                .rounded(px(RADIUS_MD))
                .bg(theme.danger_soft)
                .border_1()
                .border_color(theme.danger)
                .px_3()
                .py_2()
                .text_size(px(12.0))
                .text_color(theme.danger)
                .child(err.clone()),
        );
    }

    content = content.child(
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .pt_1()
            .child(button(
                theme,
                ButtonVariant::Outline,
                ButtonSize::Small,
                "Cancel",
                move |_, _, cx| {
                    e_cancel.update(cx, |s, cx| {
                        s.add_profile_open = false;
                        cx.notify();
                    });
                },
            ))
            .child(button_with_icon(
                theme,
                ButtonVariant::Default,
                ButtonSize::Small,
                Some(Icon::Plus),
                if store.add_profile_busy {
                    "Adding..."
                } else {
                    "Add profile"
                },
                move |_, _, cx| {
                    e_submit.update(cx, |s, cx| s.submit_add_profile(cx));
                },
            )),
    );

    let e_bg = entity.clone();
    modal_backdrop(
        theme,
        520.0,
        move |_, cx| {
            e_bg.update(cx, |s, cx| {
                s.add_profile_open = false;
                cx.notify();
            });
        },
        content,
    )
}

fn decode_qr_image(path: &std::path::Path) -> Result<String, String> {
    let img = image::open(path)
        .map_err(|e| format!("Failed to open image: {e}"))?
        .to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(img);
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            if !content.trim().is_empty() {
                return Ok(content);
            }
        }
    }
    Err("No readable QR code found in image.".to_string())
}

fn render_leak_test_modal(store: &Store, entity: Entity<Store>) -> Div {
    let theme = &store.theme;
    let e_x = entity.clone();
    let e_close = entity.clone();
    let e_rerun = entity.clone();

    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p_4()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("IP & DNS leak test"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.muted_foreground)
                                .child("Verifies your external IP changes through the tunnel and DNS stays remote."),
                        ),
                )
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::X,
                    move |_, _, cx| {
                        e_x.update(cx, |s, cx| {
                            s.leak_test_open = false;
                            cx.notify();
                        });
                    },
                )),
        );

    if store.leak_test_busy {
        content = content.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(RADIUS_LG))
                .bg(theme.muted)
                .p_4()
                .child(icon(Icon::Loader2, 16.0, theme.primary_strong))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.foreground)
                        .child("Probing direct and proxied endpoints..."),
                ),
        );
    } else if let Some(err) = &store.leak_test_error {
        content = content.child(
            div()
                .rounded(px(RADIUS_MD))
                .bg(theme.danger_soft)
                .border_1()
                .border_color(theme.danger)
                .p_3()
                .text_size(px(12.0))
                .text_color(theme.danger)
                .child(err.clone()),
        );
    } else if let Some(res) = &store.leak_result {
        let verdict_ok = res.ip_changed;
        content = content
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(px(RADIUS_LG))
                    .border_1()
                    .border_color(if verdict_ok { theme.success } else { theme.warning })
                    .bg(if verdict_ok {
                        theme.success_soft
                    } else {
                        theme.warning_soft
                    })
                    .px_3()
                    .py_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon(
                                if verdict_ok {
                                    Icon::ShieldCheck
                                } else {
                                    Icon::ShieldAlert
                                },
                                16.0,
                                if verdict_ok {
                                    theme.success
                                } else {
                                    theme.warning
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.foreground)
                                    .child(if verdict_ok {
                                        "Tunnel egress differs from direct ISP IP"
                                    } else {
                                        "Proxied IP matches direct IP (or tunnel disconnected)"
                                    }),
                            ),
                    )
                    .child(badge(
                        theme,
                        if res.tun_mode {
                            BadgeVariant::Primary
                        } else {
                            BadgeVariant::Neutral
                        },
                        if res.tun_mode { "TUN active" } else { "Proxy mode" },
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(endpoint_box(theme, "Direct (ISP)", &res.direct))
                    .child(endpoint_box(theme, "Proxied (Tunnel)", &res.proxied)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .rounded(px(RADIUS_LG))
                    .border_1()
                    .border_color(theme.hairline)
                    .bg(theme.background)
                    .p_3()
                    .child(kv_line(theme, "Remote DNS", &res.remote_dns))
                    .child(kv_line(theme, "Direct DNS", &res.direct_dns))
                    .child(kv_line(
                        theme,
                        "Observed DNS resolvers",
                        if res.dns_servers.is_empty() {
                            "none".to_string()
                        } else {
                            res.dns_servers.join(", ")
                        },
                    ))
                    .child(kv_line(
                        theme,
                        "Fake-IP",
                        if res.fake_ip { "enabled" } else { "disabled" }.to_string(),
                    )),
            );
    }

    content = content.child(
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .child(button(
                theme,
                ButtonVariant::Outline,
                ButtonSize::Small,
                "Close",
                move |_, _, cx| {
                    e_close.update(cx, |s, cx| {
                        s.leak_test_open = false;
                        cx.notify();
                    });
                },
            ))
            .child(button_with_icon(
                theme,
                ButtonVariant::Default,
                ButtonSize::Small,
                Some(Icon::RefreshCw),
                "Re-run test",
                move |_, _, cx| {
                    e_rerun.update(cx, |s, cx| s.run_leak_test(cx));
                },
            )),
    );

    let e_bg = entity.clone();
    modal_backdrop(
        theme,
        560.0,
        move |_, cx| {
            e_bg.update(cx, |s, cx| {
                s.leak_test_open = false;
                cx.notify();
            });
        },
        content,
    )
}

fn endpoint_box(theme: &Theme, title: &str, ep: &lumina_core::models::LeakTestEndpoint) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(4.0))
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.background)
        .p_3()
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .child(title.to_string()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .truncate()
                .child(ep.ip.clone().unwrap_or_else(|| "—".to_string())),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(
                    ep.country
                        .clone()
                        .or_else(|| ep.error.clone())
                        .unwrap_or_else(|| "Unknown location".to_string()),
                ),
        )
        .when_some(ep.org.clone(), |d, org| {
            d.child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(org),
            )
        })
}

fn kv_line(theme: &Theme, label: &str, value: impl Into<String>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_w_0()
        .child(
            div()
                .flex_none()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_family(FONT_MONO)
                .text_size(px(12.0))
                .text_color(theme.foreground)
                .child(value.into()),
        )
}

fn render_lan_share_modal(store: &Store, entity: Entity<Store>) -> Div {
    let theme = &store.theme;
    let e_x = entity.clone();
    let e_close = entity.clone();
    let e_toggle = entity.clone();

    let allow_lan = store
        .bootstrap
        .as_ref()
        .map(|b| b.settings.allow_lan)
        .unwrap_or(false);

    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p_4()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("Share tunnel on LAN"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.muted_foreground)
                                .child("Allow phones or laptops on your Wi-Fi / LAN to route through this device."),
                        ),
                )
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::X,
                    move |_, _, cx| {
                        e_x.update(cx, |s, cx| {
                            s.lan_share_open = false;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .rounded(px(RADIUS_LG))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.background)
                .p_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Allow LAN connections"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted_foreground)
                                .child("Binds proxies to all interfaces instead of 127.0.0.1."),
                        ),
                )
                .child(switch(theme, allow_lan, move |_, _, cx| {
                    e_toggle.update(cx, |s, cx| {
                        if let Some(mut settings) = s.settings().cloned() {
                            settings.allow_lan = !settings.allow_lan;
                            s.save_settings(settings, cx);
                            s.open_lan_share(cx);
                        }
                    });
                })),
        );

    if let Some(info) = &store.lan_share {
        let primary_ip = info
            .lan_ips
            .first()
            .cloned()
            .unwrap_or_else(|| info.listen_host.clone());
        let socks_ep = format!("{}:{}", primary_ip, info.mixed_port);
        let http_ep = format!("{}:{}", primary_ip, info.http_port);
        let qr_payload = if !info.http_uri.is_empty() {
            info.http_uri.clone()
        } else {
            format!("http://{}", http_ep)
        };

        content = content.child(
            div()
                .flex()
                .items_center()
                .gap(px(14.0))
                .child(qr_canvas(theme, &qr_payload, 152.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(8.0))
                        .child(copy_pill(theme, "SOCKS5", &socks_ep, entity.clone()))
                        .child(copy_pill(theme, "HTTP", &http_ep, entity.clone()))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "Active setup: {} · IPs: {}",
                                    info.setup_name,
                                    if info.lan_ips.is_empty() {
                                        info.listen_host.clone()
                                    } else {
                                        info.lan_ips.join(", ")
                                    }
                                )),
                        ),
                ),
        );
    } else if store.lan_share_busy {
        content = content.child(
            div()
                .p_3()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .child("Loading LAN interfaces..."),
        );
    }

    content = content.child(
        div()
            .flex()
            .justify_end()
            .child(button(
                theme,
                ButtonVariant::Outline,
                ButtonSize::Small,
                "Close",
                move |_, _, cx| {
                    e_close.update(cx, |s, cx| {
                        s.lan_share_open = false;
                        cx.notify();
                    });
                },
            )),
    );

    let e_bg = entity.clone();
    modal_backdrop(
        theme,
        520.0,
        move |_, cx| {
            e_bg.update(cx, |s, cx| {
                s.lan_share_open = false;
                cx.notify();
            });
        },
        content,
    )
}

fn copy_pill(theme: &Theme, tag: &str, value: &str, entity: Entity<Store>) -> impl IntoElement {
    let val = value.to_string();
    let tag_s = tag.to_string();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .min_w_0()
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.background)
        .px_3()
        .py_2()
        .hover(|s| s.border_color(theme.hairline_strong))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(badge(theme, BadgeVariant::Neutral, tag_s.clone()))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family(FONT_MONO)
                        .text_size(px(12.0))
                        .text_color(theme.foreground)
                        .child(val.clone()),
                ),
        )
        .child(icon(Icon::Copy, 14.0, theme.muted_foreground))
        .id(next_id())
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(val.clone()));
            entity.update(cx, |s, cx| {
                s.toast_auto(format!("Copied {tag_s} endpoint"), ToastKind::Success, cx);
            });
        })
}

fn render_speed_test_modal(store: &Store, entity: Entity<Store>) -> Div {
    let theme = &store.theme;
    let e_x = entity.clone();
    let e_cancel = entity.clone();
    let e_start = entity.clone();
    let e_dir_toggle = entity.clone();
    let e_dir_pick = entity.clone();
    let e_size = entity.clone();
    let e_limit = entity.clone();

    let scope_label = match &store.speed_test_scope {
        SpeedTestScope::All => "All nodes in active profile".to_string(),
        SpeedTestScope::Group(id) => store
            .bootstrap
            .as_ref()
            .and_then(|b| b.groups.iter().find(|g| &g.group.id == id))
            .map(|g| format!("Group: {}", g.group.name))
            .unwrap_or_else(|| format!("Group: {id}")),
        SpeedTestScope::Single(id) => format!("Node: {id}"),
    };

    let dir_options = vec![
        SelectOption::new("download", "Download only"),
        SelectOption::new("upload", "Upload only"),
        SelectOption::new("both", "Download + Upload"),
    ];
    let dir_label = dir_options
        .iter()
        .find(|o| o.value == store.speed_test_direction)
        .map(|o| o.label.as_str())
        .unwrap_or("Download only");

    let size_mb: u64 = store.speed_test_size_mb.trim().parse().unwrap_or(10).clamp(1, 200);
    let node_count = match &store.speed_test_scope {
        SpeedTestScope::Single(_) => 1,
        SpeedTestScope::Group(id) => store
            .bootstrap
            .as_ref()
            .and_then(|b| b.groups.iter().find(|g| &g.group.id == id))
            .map(|g| g.servers.len())
            .unwrap_or(1),
        SpeedTestScope::All => store
            .bootstrap
            .as_ref()
            .and_then(|b| {
                let active_id = b.active_profile_id.as_deref();
                b.profiles
                    .iter()
                    .find(|p| Some(p.id.as_str()) == active_id)
                    .map(|p| p.nodes.len())
            })
            .unwrap_or(1),
    };
    let mult = if store.speed_test_direction == "both" {
        2
    } else {
        1
    };
    let est_mb = size_mb * mult * node_count as u64;

    let content = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p_4()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("Bandwidth speed test"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.muted_foreground)
                                .child(scope_label),
                        ),
                )
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::X,
                    move |_, _, cx| {
                        e_x.update(cx, |s, cx| {
                            s.speed_test_modal_open = false;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child("Direction"),
                )
                .child(select_field(
                    theme,
                    dir_label,
                    &dir_options,
                    store.speed_test_open_select.as_deref() == Some("dir"),
                    move |_, _, cx| {
                        e_dir_toggle.update(cx, |s, cx| {
                            s.speed_test_open_select =
                                if s.speed_test_open_select.as_deref() == Some("dir") {
                                    None
                                } else {
                                    Some("dir".to_string())
                                };
                            cx.notify();
                        });
                    },
                    move |val, _, cx| {
                        e_dir_pick.update(cx, |s, cx| {
                            s.speed_test_direction = val;
                            s.speed_test_open_select = None;
                            cx.notify();
                        });
                    },
                )),
        )
        .child(
            div()
                .flex()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Payload (MB)"),
                        )
                        .child(text_field(
                            theme,
                            &store.speed_test_size_mb,
                            "10",
                            &store.focus.speed_test_size_mb,
                            move |val, _, cx| {
                                e_size.update(cx, |s, cx| {
                                    s.speed_test_size_mb = val;
                                    cx.notify();
                                });
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Speed cap (Mbps, optional)"),
                        )
                        .child(text_field(
                            theme,
                            &store.speed_test_limit_mbps,
                            "100",
                            &store.focus.speed_test_limit_mbps,
                            move |val, _, cx| {
                                e_limit.update(cx, |s, cx| {
                                    s.speed_test_limit_mbps = val;
                                    cx.notify();
                                });
                            },
                        )),
                ),
        )
        .child(separator(theme))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child(format!("Nodes in scope: {node_count}"))
                .child(format!("Est. max data: ~{est_mb} MB")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .child(button(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
                    "Cancel",
                    move |_, _, cx| {
                        e_cancel.update(cx, |s, cx| {
                            s.speed_test_modal_open = false;
                            cx.notify();
                        });
                    },
                ))
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Default,
                    ButtonSize::Small,
                    Some(Icon::Zap),
                    "Start speed test",
                    move |_, _, cx| {
                        e_start.update(cx, |s, cx| {
                            let size_bytes = s
                                .speed_test_size_mb
                                .trim()
                                .parse::<u64>()
                                .unwrap_or(10)
                                .clamp(1, 200)
                                * 1024
                                * 1024;
                            let limit_bps = s
                                .speed_test_limit_mbps
                                .trim()
                                .parse::<u64>()
                                .ok()
                                .filter(|v| *v > 0)
                                .map(|mbps| mbps * 125_000);
                            let dir = s.speed_test_direction.clone();
                            let scope = s.speed_test_scope.clone();
                            s.speed_test_modal_open = false;
                            match scope {
                                SpeedTestScope::All => {
                                    if let Some(pid) = s
                                        .bootstrap
                                        .as_ref()
                                        .and_then(|b| b.active_profile_id.clone())
                                    {
                                        s.command::<Value>(
                                            "start_speed_test",
                                            json!({
                                                "profileId": pid,
                                                "direction": dir,
                                                "sizeBytes": size_bytes,
                                                "limitBps": limit_bps,
                                            }),
                                            cx,
                                        );
                                    }
                                }
                                SpeedTestScope::Group(gid) => {
                                    s.command::<Value>(
                                        "start_group_speed_test",
                                        json!({
                                            "groupId": gid,
                                            "direction": dir,
                                            "sizeBytes": size_bytes,
                                            "limitBps": limit_bps,
                                        }),
                                        cx,
                                    );
                                }
                                SpeedTestScope::Single(nid) => {
                                    if let Some(pid) = s
                                        .bootstrap
                                        .as_ref()
                                        .and_then(|b| b.active_profile_id.clone())
                                    {
                                        s.command::<Value>(
                                            "test_node_speed",
                                            json!({
                                                "profileId": pid,
                                                "nodeId": nid,
                                                "direction": dir,
                                                "sizeBytes": size_bytes,
                                                "limitBps": limit_bps,
                                            }),
                                            cx,
                                        );
                                    }
                                }
                            }
                            cx.notify();
                        });
                    },
                )),
        );

    let e_bg = entity.clone();
    modal_backdrop(
        theme,
        460.0,
        move |_, cx| {
            e_bg.update(cx, |s, cx| {
                s.speed_test_modal_open = false;
                cx.notify();
            });
        },
        content,
    )
}

/// Renders the small status dot indicator helper for modals when needed.
#[allow(dead_code)]
fn _keep(theme: &Theme) -> Div {
    status_dot(theme, "connected")
}
