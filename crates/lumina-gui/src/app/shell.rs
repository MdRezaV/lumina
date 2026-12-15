//! The frame around the pages: the rail on the left, the page on the
//! right.

use gpui::div;
use gpui::prelude::*;
use gpui::{px, App, Entity, Window};
use serde_json::json;

use crate::app::format::{format_bytes, format_duration, format_speed};
use crate::app::nav::NavTab;
use crate::app::store::{Store, ToastKind};
use crate::theme::{Theme, FONT_MONO, FONT_SANS, RADIUS_LG, RADIUS_MD, RADIUS_XL};
use crate::ui::charts::lumina_mark;
use crate::ui::icons::Icon;
use crate::ui::kit::{
    badge, button, button_with_icon, icon, icon_button, next_id, status_dot, switch, text_field,
    text_field_opts, BadgeVariant, ButtonSize, ButtonVariant, TextFieldOptions,
};

/// The width of the rail.
const RAIL_WIDTH: f32 = 264.0;

/// Draws the whole interface.
pub fn render(store: &Entity<Store>, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let state = store.read(cx);
    let theme = state.theme;
    let loading = state.loading;
    let reachable = state.reachable;
    let needs_login = state
        .auth
        .as_ref()
        .map(|a| a.enabled && !a.authenticated)
        .unwrap_or(false);

    let key_store = store.clone();
    let mut root = div()
        .relative()
        .flex()
        .size_full()
        .bg(theme.canvas)
        .font_family(FONT_SANS)
        .text_color(theme.foreground)
        .on_key_down({
            let cmd_focus = state.focus.command_query.clone();
            move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
                if ctrl && (key == "k" || key == "K") {
                    key_store.update(cx, |s, cx| {
                        s.command_palette_open = !s.command_palette_open;
                        s.command_cursor = 0;
                        if s.command_palette_open {
                            window.focus(&cmd_focus, cx);
                        }
                        cx.notify();
                    });
                    return;
                }
                if key == "escape" {
                    key_store.update(cx, |s, cx| {
                        let had_modal = s.command_palette_open
                            || s.add_profile_open
                            || s.leak_test_open
                            || s.lan_share_open
                            || s.speed_test_modal_open
                            || s.host_switcher_open
                            || s.page.open_menu.is_some();
                        if had_modal {
                            s.command_palette_open = false;
                            s.add_profile_open = false;
                            s.leak_test_open = false;
                            s.lan_share_open = false;
                            s.speed_test_modal_open = false;
                            s.host_switcher_open = false;
                            s.host_manager_open = false;
                            s.page.open_menu = None;
                            cx.notify();
                        }
                    });
                }
            }
        });

    if loading && state.bootstrap.is_none() {
        root = root.child(loading_screen(&theme));
    } else if !reachable {
        root = root.child(offline_screen(store, &theme, cx));
    } else if needs_login {
        root = root.child(login_screen(store, &theme, cx));
    } else {
        root = root
            .child(rail(store, &theme, cx))
            .child(page(store, &theme, window, cx));
    }

    if let Some(modal) = crate::ui::modals::render_modals(store.read(cx), store.clone()) {
        root = root.child(modal);
    }

    if let Some(toast) = store.read(cx).toast.clone() {
        root = root.child(toast_banner(store, &theme, &toast.message, toast.kind));
    }

    root
}

fn loading_screen(theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .size_full()
        .gap_3()
        .child(lumina_mark(theme, 44.0))
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child("Connecting to Lumina..."),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("Waiting for the background service to respond."),
        )
}

fn offline_screen(store: &Entity<Store>, theme: &Theme, cx: &mut App) -> impl IntoElement {
    let state = store.read(cx);
    let url_draft = state.offline_url_draft.clone();
    let busy = state.offline_busy;
    let url_focus = state.focus.offline_url_draft.clone();

    let s_url = store.clone();
    let s_connect = store.clone();
    let s_retry = store.clone();
    let s_start = store.clone();

    div()
        .flex()
        .items_center()
        .justify_center()
        .size_full()
        .p_6()
        .child(
            div()
                .flex()
                .flex_col()
                .w(px(440.0))
                .max_w_full()
                .gap(px(14.0))
                .rounded(px(RADIUS_XL))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.card)
                .p_6()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(40.0))
                                .rounded(px(RADIUS_LG))
                                .bg(theme.danger_soft)
                                .child(icon(Icon::ServerCrash, 20.0, theme.danger)),
                        )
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
                                        .child("Background service unreachable"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(theme.muted_foreground)
                                        .child("Start luminad on this device or point the client at another host."),
                                ),
                        ),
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
                                .child("Service address"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().min_w_0().child(text_field(
                                    theme,
                                    &url_draft,
                                    "http://127.0.0.1:17420",
                                    &url_focus,
                                    move |val, _, cx| {
                                        s_url.update(cx, |s, cx| {
                                            s.offline_url_draft = val;
                                            cx.notify();
                                        });
                                    },
                                )))
                                .child(button(
                                    theme,
                                    ButtonVariant::Outline,
                                    ButtonSize::Small,
                                    "Connect",
                                    move |_, _, cx| {
                                        s_connect.update(cx, |s, cx| {
                                            let url = s.offline_url_draft.clone();
                                            s.set_server_url(&url, cx);
                                        });
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .pt_1()
                        .child(button_with_icon(
                            theme,
                            ButtonVariant::Outline,
                            ButtonSize::Small,
                            Some(Icon::RefreshCw),
                            "Retry",
                            move |_, _, cx| {
                                s_retry.update(cx, |s, cx| s.load(cx));
                            },
                        ))
                        .child(button_with_icon(
                            theme,
                            ButtonVariant::Default,
                            ButtonSize::Small,
                            Some(Icon::Play),
                            if busy {
                                "Starting..."
                            } else {
                                "Start local service"
                            },
                            move |_, _, cx| {
                                s_start.update(cx, |s, cx| s.start_local_service(cx));
                            },
                        )),
                ),
        )
}

fn login_screen(store: &Entity<Store>, theme: &Theme, cx: &mut App) -> impl IntoElement {
    let state = store.read(cx);
    let server_url = state.server_url.clone();
    let username = state.login_username.clone();
    let password = state.login_password.clone();
    let remember = state.login_remember;
    let show_pw = state.login_show_pw;
    let busy = state.login_busy;
    let error = state.login_error.clone();
    let u_focus = state.focus.login_username.clone();
    let p_focus = state.focus.login_password.clone();
    let url_focus = state.focus.offline_url_draft.clone();
    let url_draft = state.offline_url_draft.clone();

    let s_user = store.clone();
    let s_pass = store.clone();
    let s_eye = store.clone();
    let s_rem = store.clone();
    let s_login = store.clone();
    let s_login_enter = store.clone();
    let s_url = store.clone();
    let s_switch = store.clone();

    div()
        .flex()
        .items_center()
        .justify_center()
        .size_full()
        .p_6()
        .child(
            div()
                .flex()
                .flex_col()
                .w(px(400.0))
                .max_w_full()
                .gap(px(14.0))
                .rounded(px(RADIUS_XL))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.card)
                .p_6()
                .on_key_down(move |event, _, cx| {
                    if event.keystroke.key == "enter" {
                        s_login_enter.update(cx, |s, cx| s.login(cx));
                    }
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(lumina_mark(theme, 32.0))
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
                                        .child("Sign in to Lumina"),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .font_family(FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(theme.muted_foreground)
                                        .child(server_url),
                                ),
                        ),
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
                                .child("Username"),
                        )
                        .child(text_field(
                            theme,
                            &username,
                            "admin",
                            &u_focus,
                            move |val, _, cx| {
                                s_user.update(cx, |s, cx| {
                                    s.login_username = val;
                                    s.login_error = None;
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
                                .child("Password"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().min_w_0().child(text_field_opts(
                                    theme,
                                    &password,
                                    "Enter password",
                                    &p_focus,
                                    TextFieldOptions {
                                        masked: !show_pw,
                                        monospace: false,
                                        multiline: false,
                                    },
                                    move |val, _, cx| {
                                        s_pass.update(cx, |s, cx| {
                                            s.login_password = val;
                                            s.login_error = None;
                                            cx.notify();
                                        });
                                    },
                                )))
                                .child(icon_button(
                                    theme,
                                    ButtonVariant::Outline,
                                    ButtonSize::Icon,
                                    if show_pw { Icon::EyeOff } else { Icon::Eye },
                                    move |_, _, cx| {
                                        s_eye.update(cx, |s, cx| {
                                            s.login_show_pw = !s.login_show_pw;
                                            cx.notify();
                                        });
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.muted_foreground)
                                .child("Remember this device"),
                        )
                        .child(switch(theme, remember, move |_, _, cx| {
                            s_rem.update(cx, |s, cx| {
                                s.login_remember = !s.login_remember;
                                cx.notify();
                            });
                        })),
                )
                .when_some(error, |d, err| {
                    d.child(
                        div()
                            .rounded(px(RADIUS_MD))
                            .bg(theme.danger_soft)
                            .border_1()
                            .border_color(theme.danger)
                            .px_3()
                            .py_2()
                            .text_size(px(12.0))
                            .text_color(theme.danger)
                            .child(err),
                    )
                })
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Default,
                    ButtonSize::Default,
                    Some(Icon::Lock),
                    if busy { "Signing in..." } else { "Sign in" },
                    move |_, _, cx| {
                        s_login.update(cx, |s, cx| s.login(cx));
                    },
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .pt_2()
                        .border_t_1()
                        .border_color(theme.hairline)
                        .child(div().flex_1().min_w_0().child(text_field(
                            theme,
                            &url_draft,
                            "http://127.0.0.1:17420",
                            &url_focus,
                            move |val, _, cx| {
                                s_url.update(cx, |s, cx| {
                                    s.offline_url_draft = val;
                                    cx.notify();
                                });
                            },
                        )))
                        .child(button(
                            theme,
                            ButtonVariant::Ghost,
                            ButtonSize::Small,
                            "Switch host",
                            move |_, _, cx| {
                                s_switch.update(cx, |s, cx| {
                                    let url = s.offline_url_draft.clone();
                                    s.set_server_url(&url, cx);
                                });
                            },
                        )),
                ),
        )
}

fn toast_banner(
    store: &Entity<Store>,
    theme: &Theme,
    message: &str,
    kind: ToastKind,
) -> impl IntoElement {
    let (bg, border, color) = match kind {
        ToastKind::Success => (theme.elevated, theme.success, theme.success),
        ToastKind::Error => (theme.elevated, theme.danger, theme.danger),
        ToastKind::Info => (theme.elevated, theme.hairline_strong, theme.foreground),
    };
    let s_close = store.clone();
    div()
        .absolute()
        .bottom_4()
        .right_4()
        .flex()
        .items_center()
        .gap_2()
        .max_w(px(380.0))
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(border)
        .bg(bg)
        .px_3()
        .py_2()
        .shadow_lg()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .text_color(color)
                .child(message.to_string()),
        )
        .child(icon_button(
            theme,
            ButtonVariant::Ghost,
            ButtonSize::IconSmall,
            Icon::X,
            move |_, _, cx| {
                s_close.update(cx, |s, cx| {
                    s.toast = None;
                    cx.notify();
                });
            },
        ))
}

/// The rail: the mark, the pages and the state of the tunnel.
fn rail(store: &Entity<Store>, theme: &Theme, cx: &mut App) -> impl IntoElement {
    let state = store.read(cx);
    let tab = state.tab;
    let status = state.status().to_string();
    let traffic = state.traffic.clone();

    let mut column = div()
        .w(px(RAIL_WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .flex_none()
        .bg(theme.rail)
        .border_r_1()
        .border_color(theme.hairline)
        .text_color(theme.rail_foreground);

    let cmd_store = store.clone();
    let cmd_focus = state.focus.command_query.clone();

    // The header: the mark of the product and the command palette.
    let header = div()
        .h(px(56.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .border_b_1()
        .border_color(theme.hairline)
        .px_4()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(lumina_mark(theme, 28.0))
                .child(
                    div()
                        .font_family(FONT_SANS)
                        .text_size(px(15.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Lumina"),
                ),
        )
        .child(
            div()
                .id("command-palette-trigger")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.panel)
                .px_2()
                .py_1()
                .cursor_pointer()
                .hover(|s| s.bg(theme.accent))
                .child(icon(Icon::Search, 12.0, theme.muted_foreground))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(theme.muted_foreground)
                        .child("Ctrl K"),
                )
                .on_click(move |_, window, cx| {
                    cmd_store.update(cx, |s, cx| {
                        s.command_palette_open = true;
                        s.command_cursor = 0;
                        window.focus(&cmd_focus, cx);
                        cx.notify();
                    });
                }),
        );
    column = column.child(header);

    // The pages, in their groups.
    let mut navigation = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap_4()
        .px_2()
        .py_4()
        .id("rail-navigation")
        .overflow_y_scroll();
    for (label, items) in NavTab::groups() {
        let mut group = div().flex().flex_col().gap(px(2.0));
        group = group.child(
            div()
                .px(px(10.0))
                .pb(px(4.0))
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(label),
        );
        for item in items {
            let active = tab == item;
            let element = div()
                .id(item.label())
                .h(px(36.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .rounded(px(8.0))
                .px(px(10.0))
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
                .bg(if active {
                    gpui::Hsla::from(theme.accent)
                } else {
                    gpui::transparent_black()
                })
                .hover(|style| style.text_color(theme.foreground))
                .cursor_pointer()
                .child(icon(
                    item.icon(),
                    16.0,
                    if active {
                        theme.primary_strong
                    } else {
                        theme.muted_foreground
                    },
                ))
                .child(item.label());

            let target = store.clone();
            group = group.child(element.on_click(move |_, _window, cx| {
                target.update(cx, |store, cx| store.set_tab(item, cx));
            }));
        }
        navigation = navigation.child(group);
    }
    column = column.child(navigation);

    // The footer: the service and the state of the tunnel.
    let mode_label = match state.settings().map(|settings| settings.proxy_mode.clone()) {
        Some(lumina_core::models::ProxyMode::Tun) => "TUN",
        Some(lumina_core::models::ProxyMode::ProxyOnly) => "Proxy",
        _ => "System",
    };

    // The service the interface talks to, and the other services the
    // user has saved.
    let hosts = state.hosts.clone();
    let active_url = state.server_url.clone();
    let active_name = hosts
        .iter()
        .find(|saved| saved.url == active_url)
        .map(|saved| saved.name.clone())
        .unwrap_or_else(|| host_name(&active_url));
    let hosts_open = state.host_switcher_open;
    let host_manager_open = state.host_manager_open;
    let host_name_val = state.host_name.clone();
    let host_url_val = state.host_url.clone();
    let host_name_focus = state.focus.host_name.clone();
    let host_url_focus = state.focus.host_url.clone();
    let speed = state.speed.clone();

    let host_trigger = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(active_name.clone()),
        )
        .child(
            div()
                .truncate()
                .font_family(FONT_MONO)
                .text_size(px(10.0))
                .text_color(theme.muted_foreground)
                .child(active_url.clone()),
        );

    let toggle_store = store.clone();
    let host = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .rounded(px(8.0))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.panel)
        .px(px(10.0))
        .py(px(6.0))
        .cursor_pointer()
        .hover(|style| style.bg(theme.accent))
        .child(host_trigger)
        .child(icon(Icon::ChevronsUpDown, 14.0, theme.muted_foreground))
        .id("host-trigger")
        .on_click(move |_event, _window, cx| {
            toggle_store.update(cx, |store, cx| {
                store.host_switcher_open = !store.host_switcher_open;
                cx.notify();
            });
        });

    let mut summary = div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.panel)
        .p_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(status_dot(theme, &status))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(crate::app::format::status_label(&status)),
                        ),
                )
                .child(badge(theme, BadgeVariant::Neutral, mode_label)),
        )
        .child(
            div()
                .mt_3()
                .flex()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(10.0))
                                .text_color(theme.muted_foreground)
                                .child(icon(Icon::ArrowDown, 12.0, theme.muted_foreground))
                                .child("Down"),
                        )
                        .child(
                            div()
                                .truncate()
                                .font_family(FONT_MONO)
                                .text_size(px(12.0))
                                .text_color(theme.foreground)
                                .child(format_speed(traffic.down_speed as f64)),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(10.0))
                                .text_color(theme.muted_foreground)
                                .child(icon(Icon::ArrowUp, 12.0, theme.muted_foreground))
                                .child("Up"),
                        )
                        .child(
                            div()
                                .truncate()
                                .font_family(FONT_MONO)
                                .text_size(px(12.0))
                                .text_color(theme.foreground)
                                .child(format_speed(traffic.up_speed as f64)),
                        ),
                ),
        )
        .child(
            div()
                .mt_3()
                .flex()
                .items_center()
                .justify_between()
                .border_t_1()
                .border_color(theme.hairline)
                .pt(px(10.0))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child(format_bytes((traffic.total_up + traffic.total_down) as f64)),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child(format_duration(traffic.uptime_secs)),
                ),
        );

    if let Some(sp) = speed.filter(|s| s.running) {
        let cancel_s = store.clone();
        let nav_s = store.clone();
        let pct = if sp.total > 0 {
            ((sp.completed as f32 / sp.total as f32) * 100.0).clamp(4.0, 100.0)
        } else {
            15.0
        };
        summary = summary.child(
            div()
                .mt_2()
                .pt_2()
                .border_t_1()
                .border_color(theme.hairline)
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(theme.primary_strong)
                                .cursor_pointer()
                                .child(format!("Speed test {}/{}", sp.completed, sp.total))
                                .id(next_id())
                                .on_click(move |_, _, cx| {
                                    nav_s.update(cx, |s, cx| s.set_tab(NavTab::Proxies, cx));
                                }),
                        )
                        .child(icon_button(
                            theme,
                            ButtonVariant::Ghost,
                            ButtonSize::IconSmall,
                            Icon::X,
                            move |_, _, cx| {
                                cancel_s.update(cx, |s, cx| {
                                    s.command::<serde_json::Value>("cancel_speed_test", json!({}), cx);
                                });
                            },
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
                                .w(gpui::DefiniteLength::Fraction(pct / 100.0))
                                .rounded_full()
                                .bg(theme.primary),
                        ),
                ),
        );
    }

    // The list of saved services opens above the card, the way a menu
    // opens at the foot of the rail.
    let mut footer = div().flex().flex_col().flex_none().gap_2().px_3().pb_3();

    if hosts_open {
        let mut panel = div()
            .flex()
            .flex_col()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.elevated)
            .overflow_hidden();

        let can_delete = hosts.len() > 1;
        for saved in &hosts {
            let url = saved.url.clone();
            let id = saved.id.clone();
            let name = saved.name.clone();
            let active = url == active_url;
            let pick_store = store.clone();
            let del_store = store.clone();
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py(px(6.0))
                    .text_size(px(11.0))
                    .font_weight(if active {
                        gpui::FontWeight::MEDIUM
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if active {
                        theme.accent_foreground
                    } else {
                        theme.foreground
                    })
                    .bg(if active {
                        gpui::Hsla::from(theme.accent)
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|style| style.bg(theme.accent))
                    .cursor_pointer()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(name))
                            .child(
                                div()
                                    .truncate()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.0))
                                    .text_color(theme.muted_foreground)
                                    .child(url.clone()),
                            ),
                    )
                    .when(can_delete, |row| {
                        row.child(icon_button(
                            theme,
                            ButtonVariant::Ghost,
                            ButtonSize::IconSmall,
                            Icon::Trash2,
                            move |_, _, cx| {
                                cx.stop_propagation();
                                del_store.update(cx, |s, cx| s.remove_host(&id, cx));
                            },
                        ))
                    })
                    .id(next_id())
                    .on_click(move |_event, _window, cx| {
                        pick_store.update(cx, |store, cx| {
                            store.host_switcher_open = false;
                            store.set_server_url(&url, cx);
                        });
                    }),
            );
        }

        let toggle_mgr = store.clone();
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .border_t_1()
                .border_color(theme.hairline)
                .px_2()
                .py(px(6.0))
                .text_size(px(11.0))
                .text_color(theme.primary_strong)
                .hover(|s| s.bg(theme.accent))
                .cursor_pointer()
                .child("+ Add remote host")
                .id(next_id())
                .on_click(move |_, _, cx| {
                    toggle_mgr.update(cx, |s, cx| {
                        s.host_manager_open = !s.host_manager_open;
                        cx.notify();
                    });
                }),
        );

        if host_manager_open {
            let s_n = store.clone();
            let s_u = store.clone();
            let s_add = store.clone();
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .p_2()
                    .border_t_1()
                    .border_color(theme.hairline)
                    .child(text_field(
                        theme,
                        &host_name_val,
                        "Host label (optional)",
                        &host_name_focus,
                        move |v, _, cx| {
                            s_n.update(cx, |s, cx| {
                                s.host_name = v;
                                cx.notify();
                            });
                        },
                    ))
                    .child(text_field(
                        theme,
                        &host_url_val,
                        "http://192.168.1.10:17420",
                        &host_url_focus,
                        move |v, _, cx| {
                            s_u.update(cx, |s, cx| {
                                s.host_url = v;
                                cx.notify();
                            });
                        },
                    ))
                    .child(button(
                        theme,
                        ButtonVariant::Default,
                        ButtonSize::ExtraSmall,
                        "Connect & save",
                        move |_, _, cx| {
                            s_add.update(cx, |s, cx| {
                                let name = s.host_name.clone();
                                let url = s.host_url.clone();
                                s.host_switcher_open = false;
                                s.host_manager_open = false;
                                s.add_host(&name, &url, cx);
                            });
                        },
                    )),
            );
        }

        footer = footer.child(panel);
    }

    footer = footer.child(host).child(summary);
    column = column.child(footer);

    column
}

/// The name the service is known by.
fn host_name(url: &str) -> String {
    if url.contains("127.0.0.1") || url.contains("localhost") {
        "Local".to_string()
    } else {
        url.to_string()
    }
}

/// The page that is open.
fn page(
    store: &Entity<Store>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let _tab = store.read(cx).tab;
    let content = crate::pages::render(store, theme, window, cx);
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.canvas)
        .child(content)
}
