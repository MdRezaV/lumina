//! The page that lists the subscriptions Lumina draws from.

use gpui::div;
use gpui::prelude::*;
use gpui::{px, App, ClipboardItem, Div, Entity, Window};
use lumina_core::models::Profile;
use serde_json::json;
use std::cell::RefCell;

use crate::app::format::{display_name, format_remaining_days};
use crate::app::store::{Store, ToastKind};
use crate::theme::{Theme, FONT_MONO, RADIUS_MD, RADIUS_XL};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    button, button_with_icon, card, card_description, card_title, empty_state, icon, icon_button,
    next_id, qr_canvas, text_field, usage_meter, ButtonSize, ButtonVariant,
};

/// The width of the page: the body of the web interface is this wide.
const PAGE_WIDTH: f32 = 1152.0;

/// What the page is doing with the form it shows.
#[derive(Default, Clone, PartialEq)]
enum Form {
    /// No form is open.
    #[default]
    None,
    /// A new profile is being added.
    Add,
    /// The profile with this id is being renamed.
    Edit(String),
}

/// The values the page keeps for itself.
#[derive(Default, Clone)]
struct Local {
    /// The form that is open, if one is.
    form: Form,
    /// The profile whose address is shown, and the address itself.
    shared: Option<(String, String)>,
    /// Profile pending delete confirmation.
    confirm_delete: Option<String>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// The moment a profile was refreshed, as a person reads it.
fn updated_date(iso: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(iso) {
        Ok(time) => time
            .with_timezone(&chrono::Local)
            .format("%b %-d, %I:%M %p")
            .to_string(),
        Err(_) => "Unknown".to_string(),
    }
}

/// The name of a field, above the field.
fn field_label(theme: &Theme, text: &str) -> Div {
    div()
        .text_size(px(13.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(text.to_string())
}

/// The form that adds a profile, or renames one.
#[allow(clippy::too_many_arguments)]
fn profile_form(
    theme: &Theme,
    title: &str,
    description: &str,
    name_label: &str,
    url_label: &str,
    name_value: &str,
    url_value: &str,
    name_focus: &gpui::FocusHandle,
    url_focus: &gpui::FocusHandle,
    confirm_label: &str,
    store: &Entity<Store>,
    target: Form,
) -> Div {
    let name_store = store.clone();
    let name_field = text_field(
        theme,
        name_value,
        "My subscription",
        name_focus,
        move |next, _window, cx| {
            name_store.update(cx, |store, cx| {
                store.page.profile_name = next;
                cx.notify();
            });
        },
    );

    let url_store = store.clone();
    let url_field = text_field(
        theme,
        url_value,
        "https://example.com/sub",
        url_focus,
        move |next, _window, cx| {
            url_store.update(cx, |store, cx| {
                store.page.profile_url = next;
                cx.notify();
            });
        },
    );

    // The button that saves the form.
    let save_store = store.clone();
    let save_name = name_value.to_string();
    let save_url = url_value.to_string();
    let save_target = target.clone();
    let save = button(
        theme,
        ButtonVariant::Default,
        ButtonSize::Default,
        confirm_label,
        move |_event, _window, cx| {
            let name = save_name.trim().to_string();
            let url = save_url.trim().to_string();
            let target = save_target.clone();
            // A profile needs a name, and a new one needs an address.
            if name.is_empty() {
                return;
            }
            if matches!(&target, Form::Add) && url.is_empty() {
                return;
            }
            save_store.update(cx, |store, cx| {
                match &target {
                    Form::Edit(id) => {
                        store.command::<serde_json::Value>(
                            "update_profile_meta",
                            json!({
                                "profileId": id,
                                "name": name,
                                "url": if url.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(url) },
                            }),
                            cx,
                        );
                    }
                    _ => {
                        store.command::<serde_json::Value>(
                            "add_profile_from_url",
                            json!({ "name": name, "url": url }),
                            cx,
                        );
                    }
                }
            });
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.form = Form::None;
                local.shared = None;
            });
        },
    );

    // The button that closes the form.
    let cancel_store = store.clone();
    let cancel = button(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        "Cancel",
        move |_event, _window, cx| {
            cancel_store.update(cx, |store, cx| {
                store.page.profile_name.clear();
                store.page.profile_url.clear();
                store.page.profile_selected = None;
                cx.notify();
            });
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.form = Form::None;
                local.shared = None;
            });
        },
    );

    // The words that say what is still missing.
    let status = if name_value.trim().is_empty() {
        "Enter a profile name.".to_string()
    } else if !url_value.trim().is_empty()
        && !url_value.trim().starts_with("http://")
        && !url_value.trim().starts_with("https://")
    {
        "Enter an HTTP or HTTPS address.".to_string()
    } else if matches!(target, Form::Add) && url_value.trim().is_empty() {
        "Enter a subscription address.".to_string()
    } else {
        "All saved".to_string()
    };

    let mut form = card(theme);
    form = form.child(card_title(theme, title));
    form = form.child(card_description(theme, description));
    form = form.child(
        div()
            .mt_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(field_label(theme, name_label))
                    .child(name_field),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(field_label(theme, url_label))
                    .child(url_field),
            ),
    );
    form = form.child(
        div()
            .mt_3()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.0))
                    .text_color(theme.muted_foreground)
                    .child(status),
            )
            .child(cancel)
            .child(save),
    );
    form
}

/// One subscription, drawn as a card.
#[allow(clippy::too_many_arguments)]
fn profile_card(
    theme: &Theme,
    profile: &Profile,
    active: bool,
    editing: bool,
    store: &Entity<Store>,
    name_value: &str,
    url_value: &str,
    name_focus: &gpui::FocusHandle,
    url_focus: &gpui::FocusHandle,
) -> gpui::Stateful<Div> {
    // The name of the profile, with the mark of the active one.
    let mut title = div()
        .id(crate::ui::kit::next_id())
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .cursor_pointer();
    if active {
        title = title.child(icon(Icon::Check, 14.0, theme.primary_strong));
    }
    let target = store.clone();
    let profile_id = profile.id.clone();
    title = title.child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(14.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child(display_name(&profile.name)),
    );
    title = title.on_click(move |_event, _window, cx| {
        target.update(cx, |store, cx| {
            store.command::<serde_json::Value>(
                "set_active_profile",
                json!({ "profileId": profile_id }),
                cx,
            );
        });
    });

    // How many servers it holds, and when it was read.
    let days = format_remaining_days(
        profile
            .subscription_info
            .as_ref()
            .and_then(|info| info.expire),
    );
    let mut meta = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(8.0))
        .text_size(px(11.0))
        .text_color(theme.muted_foreground);
    meta = meta.child(format!("{} servers", profile.nodes.len()));
    meta = meta.child(div().child("·"));
    meta = meta.child(updated_date(&profile.last_updated));
    if let Some(days) = days {
        meta = meta.child(div().child("·"));
        meta = meta.child(days);
    }

    // The address of the subscription.
    let mut address = div().flex().flex_col().min_w_0().gap(px(4.0));
    address = address.child(title).child(meta);
    if let Some(url) = &profile.url {
        address = address.child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap(px(6.0))
                .child(icon(Icon::Link2, 12.0, theme.muted_foreground))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child(url.clone()),
                ),
        );
    }

    // The actions of the profile.
    let mut actions = div().flex().flex_none().items_center().gap_2();

    if profile.url.is_some() {
        let refresh_store = store.clone();
        let refresh_id = profile.id.clone();
        actions = actions.child(icon_button(
            theme,
            ButtonVariant::Ghost,
            ButtonSize::IconSmall,
            Icon::RefreshCw,
            move |_event, _window, cx| {
                refresh_store.update(cx, |store, cx| {
                    store.command::<serde_json::Value>(
                        "update_profile_subscription",
                        json!({ "profileId": refresh_id }),
                        cx,
                    );
                });
            },
        ));
    }

    let share_store = store.clone();
    let share_name = profile.name.clone();
    let share_payload = profile
        .url
        .clone()
        .or_else(|| {
            profile
                .nodes
                .iter()
                .find(|node| !node.raw_uri.is_empty())
                .map(|node| node.raw_uri.clone())
        })
        .unwrap_or_default();
    actions = actions.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::QrCode,
        move |_event, _window, cx| {
            let payload = share_payload.clone();
            let name = share_name.clone();
            share_store.update(cx, |_store, cx| {
                cx.notify();
            });
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.shared = Some((name, payload));
            });
        },
    ));

    let edit_store = store.clone();
    let edit_id = profile.id.clone();
    let edit_name = profile.name.clone();
    let edit_url = profile.url.clone().unwrap_or_default();
    let edit_focus = name_focus.clone();
    actions = actions.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::Pencil,
        move |_event, window, cx| {
            edit_store.update(cx, |store, cx| {
                store.page.profile_name = edit_name.clone();
                store.page.profile_url = edit_url.clone();
                store.page.profile_selected = Some(edit_id.clone());
                cx.notify();
            });
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.form = Form::Edit(edit_id.clone());
            });
            window.focus(&edit_focus, cx);
        },
    ));

    let delete_store = store.clone();
    let delete_id = profile.id.clone();
    let confirm_del = LOCAL.with(|l| l.borrow().confirm_delete.as_deref() == Some(profile.id.as_str()));
    if confirm_del {
        let cancel_s = store.clone();
        actions = actions
            .child(button(
                theme,
                ButtonVariant::Destructive,
                ButtonSize::ExtraSmall,
                "Confirm",
                move |_event, _window, cx| {
                    LOCAL.with(|l| l.borrow_mut().confirm_delete = None);
                    delete_store.update(cx, |store, cx| {
                        store.command::<serde_json::Value>(
                            "delete_profile",
                            json!({ "profileId": delete_id }),
                            cx,
                        );
                    });
                },
            ))
            .child(button(
                theme,
                ButtonVariant::Ghost,
                ButtonSize::ExtraSmall,
                "No",
                move |_, _, cx| {
                    LOCAL.with(|l| l.borrow_mut().confirm_delete = None);
                    cancel_s.update(cx, |_, cx| cx.notify());
                },
            ));
    } else {
        let ask_store = store.clone();
        actions = actions.child(icon_button(
            theme,
            ButtonVariant::Ghost,
            ButtonSize::IconSmall,
            Icon::Trash2,
            move |_event, _window, cx| {
                LOCAL.with(|l| l.borrow_mut().confirm_delete = Some(delete_id.clone()));
                ask_store.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    let mut row = div().flex().items_start().justify_between().gap(px(12.0));
    row = row
        .child(div().flex().flex_1().min_w_0().child(address))
        .child(actions);

    let mut body = div().flex().flex_col().gap(px(12.0)).px_4().py(px(14.0));
    body = body.child(row);

    // The row that renames the profile, when the user asked for it.
    if editing {
        let edit_id = profile.id.clone();
        body = body.child(profile_form(
            theme,
            "Edit profile",
            "Rename the profile or point it at a different subscription address.",
            "Profile name",
            "Subscription address (optional)",
            name_value,
            url_value,
            name_focus,
            url_focus,
            "Save",
            store,
            Form::Edit(edit_id),
        ));
    }

    // The allowance of the subscription.
    let used = profile
        .subscription_info
        .as_ref()
        .map(|info| info.upload.unwrap_or(0) + info.download.unwrap_or(0))
        .unwrap_or(0);
    let total = profile
        .subscription_info
        .as_ref()
        .map(|info| info.total.unwrap_or(0))
        .unwrap_or(0);
    if total > 0 {
        body = body.child(usage_meter(theme, used, total));
    }

    div()
        .id(next_id())
        .flex()
        .flex_col()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(RADIUS_XL))
        .bg(if active {
            theme.primary.opacity(0.05)
        } else {
            theme.card
        })
        .border_1()
        .border_color(if active {
            theme.primary
        } else {
            theme.hairline
        })
        .hover(|style| style.border_color(theme.hairline_strong))
        .cursor_pointer()
        .on_click({
            let s_act = store.clone();
            let pid_act = profile.id.clone();
            move |_, _, cx| {
                s_act.update(cx, |store, cx| {
                    store.command::<serde_json::Value>(
                        "set_active_profile",
                        json!({ "profileId": pid_act }),
                        cx,
                    );
                });
            }
        })
        .child(body)
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let (profiles, active_id, page) = {
        let state = store.read(cx);
        let bootstrap = state.bootstrap.clone();
        (
            bootstrap
                .as_ref()
                .map(|state| state.profiles.clone())
                .unwrap_or_default(),
            bootstrap
                .as_ref()
                .and_then(|state| state.active_profile_id.clone()),
            state.page.clone(),
        )
    };
    let local = LOCAL.with(|l| l.borrow().clone());
    let name_focus = store.read(cx).focus.profile_name.clone();
    let url_focus = store.read(cx).focus.profile_url.clone();

    // ------------------------------------------------------- the header
    let add_store = store.clone();
    let mut actions = div().flex().flex_none().items_center().gap_2();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Default,
        ButtonSize::Default,
        Some(Icon::Plus),
        "Add profile",
        move |_event, _window, cx| {
            add_store.update(cx, |store, cx| {
                store.add_profile_open = true;
                store.add_profile_error = None;
                cx.notify();
            });
        },
    ));

    let header = crate::ui::kit::page_header(
        theme,
        "Profiles",
        Some("The subscriptions and server collections Lumina draws from.".to_string()),
        Some(actions),
    );

    // --------------------------------------------------------- the body
    let mut column = div()
        .w_full()
        .max_w(px(PAGE_WIDTH))
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(16.0));

    // The form that adds a profile.
    if local.form == Form::Add {
        column = column.child(profile_form(
            theme,
            "Add a profile",
            "Import a subscription or paste proxy links. Lumina reads VLESS, VMess, Trojan, Shadowsocks, Hysteria2 and TUIC.",
            "Profile name",
            "Subscription address",
            &page.profile_name,
            &page.profile_url,
            &name_focus,
            &url_focus,
            "Add",
            store,
            Form::Add,
        ));
    }

    // The address + QR of a profile, when the user asked to share it.
    if let Some((name, payload)) = local.shared.as_ref() {
        let s_copy = store.clone();
        let s_close = store.clone();
        let copy_val = payload.clone();
        let mut shared = card(theme);
        shared = shared.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(card_title(theme, format!("Share {}", display_name(name))))
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::X,
                    move |_, _, cx| {
                        LOCAL.with(|l| l.borrow_mut().shared = None);
                        s_close.update(cx, |_, cx| cx.notify());
                    },
                )),
        );
        shared = shared.child(card_description(
            theme,
            "Scan this QR code from another device to import this profile.",
        ));
        shared = shared.child(
            div()
                .mt_3()
                .flex()
                .items_center()
                .gap_4()
                .child(qr_canvas(theme, payload, 152.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .h(px(36.0))
                                .px_3()
                                .rounded(px(RADIUS_MD))
                                .border_1()
                                .border_color(theme.input)
                                .bg(theme.field)
                                .child(icon(Icon::Link2, 14.0, theme.muted_foreground))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(FONT_MONO)
                                        .text_size(px(12.0))
                                        .text_color(theme.foreground)
                                        .child(payload.clone()),
                                ),
                        )
                        .child(div().child(button_with_icon(
                            theme,
                            ButtonVariant::Outline,
                            ButtonSize::Small,
                            Some(Icon::Copy),
                            "Copy link",
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_val.clone()));
                                s_copy.update(cx, |s, cx| {
                                    s.toast_auto("Copied profile link".to_string(), ToastKind::Success, cx);
                                });
                            },
                        ))),
                ),
        );
        column = column.child(shared);
    }

    if profiles.is_empty() {
        let s_add_empty = store.clone();
        column = column.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(empty_state(
                    theme,
                    "No profiles yet",
                    "Import a subscription link, file, or QR code to add your first servers.",
                ))
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Default,
                    ButtonSize::Small,
                    Some(Icon::Plus),
                    "Add profile",
                    move |_, _, cx| {
                        s_add_empty.update(cx, |s, cx| {
                            s.add_profile_open = true;
                            s.add_profile_error = None;
                            cx.notify();
                        });
                    },
                )),
        );
    } else {
        let cols: u16 = if window.viewport_size().width >= px(1240.0) {
            3
        } else if window.viewport_size().width >= px(820.0) {
            2
        } else {
            1
        };
        let mut grid = div().grid().grid_cols(cols).gap(px(12.0));
        for profile in &profiles {
            let active = Some(profile.id.as_str()) == active_id.as_deref();
            let editing = matches!(&local.form, Form::Edit(id) if id == &profile.id);
            grid = grid.child(profile_card(
                theme,
                profile,
                active,
                editing,
                store,
                &page.profile_name,
                &page.profile_url,
                &name_focus,
                &url_focus,
            ));
        }
        column = column.child(grid);
    }

    let body = div()
        .id(crate::ui::kit::next_id())
        .flex_1()
        .overflow_y_scroll()
        .p_4()
        .child(div().flex().flex_col().items_center().child(column));

    div().flex().flex_col().h_full().child(header).child(body)
}
