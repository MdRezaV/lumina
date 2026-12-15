//! The page that holds the lines of the core.

use std::cell::RefCell;

use gpui::div;
use gpui::prelude::*;
use gpui::{px, App, Div, Entity, Window};
use lumina_core::models::{CoreType, LogEntry, LogLevel, SetupView};
use serde_json::json;

use crate::app::store::Store;
use crate::theme::{Theme, FONT_MONO};
use crate::ui::icons::Icon;
use crate::ui::kit::{button_with_icon, icon, page_header, ButtonSize, ButtonVariant};

/// The state the page keeps between the frames.
#[derive(Default)]
struct Local {
    /// The lines the page holds while it is paused.
    paused: Option<Vec<LogEntry>>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// The kinds of lines the page can show.
const LEVELS: [(&str, &str); 5] = [
    ("all", "All"),
    ("info", "Info"),
    ("warn", "Warn"),
    ("error", "Error"),
    ("debug", "Debug"),
];

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, _window: &mut Window, cx: &mut App) -> Div {
    let (entries, setups, level, search, focus, core) = {
        let state = store.read(cx);
        let entries = if state.logs.is_empty() {
            state
                .bootstrap
                .as_ref()
                .map(|state| state.logs.clone())
                .unwrap_or_default()
        } else {
            state.logs.clone()
        };
        (
            entries,
            state
                .bootstrap
                .as_ref()
                .map(|state| state.setups.clone())
                .unwrap_or_default(),
            state.page.log_level.clone(),
            state.page.log_search.clone(),
            state.focus.log_search.clone(),
            state
                .bootstrap
                .as_ref()
                .map(|state| state.core_info.active_core.clone())
                .unwrap_or_default(),
        )
    };

    let core_name = match core {
        CoreType::Xray => "xray",
        CoreType::PattCore => "pattcore",
        CoreType::SingBox => "sing-box",
    };

    // The actions of the header.
    let paused = LOCAL.with(|local| local.borrow().paused.is_some());
    let mut actions = div().flex().items_center().gap_2();

    let pause_store = store.clone();
    let held = entries.clone();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        Some(if paused { Icon::Play } else { Icon::Pause }),
        if paused { "Resume" } else { "Pause" },
        move |_event, _window, cx| {
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.paused = if local.paused.is_some() {
                    None
                } else {
                    Some(held.clone())
                };
            });
            pause_store.update(cx, |_store, cx| cx.notify());
        },
    ));

    // A paused page holds the lines it had when it was paused.
    let entries = LOCAL
        .with(|local| local.borrow().paused.clone())
        .unwrap_or(entries);
    let visible = visible(&entries, &level, &search);
    let copy_text = visible
        .iter()
        .map(|entry| {
            format!(
                "[{}] [{}] [{}] {}",
                entry.timestamp,
                level_label(&entry.level).to_uppercase(),
                entry.source,
                entry.message
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let copy_store = store.clone();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Default,
        Some(Icon::Copy),
        "Copy",
        move |_event, _window, cx| {
            cx.write_to_clipboard(copy_text.clone().into());
            copy_store.update(cx, |store, cx| {
                store.toast(
                    "Logs copied to the clipboard".to_string(),
                    crate::app::store::ToastKind::Success,
                );
                cx.notify();
            });
        },
    ));

    let clear_store = store.clone();
    actions = actions.child(button_with_icon(
        theme,
        ButtonVariant::Destructive,
        ButtonSize::Default,
        Some(Icon::Trash2),
        "Clear",
        move |_event, _window, cx| {
            LOCAL.with(|local| local.borrow_mut().paused = None);
            clear_store.update(cx, |store, cx| {
                store.logs.clear();
                store.command::<()>("clear_logs", json!({}), cx);
                cx.notify();
            });
        },
    ));

    let header = page_header(
        theme,
        "Logs",
        Some(format!(
            "Live {} core output and connection diagnostics.",
            core_name
        )),
        Some(actions),
    );

    // The filters.
    let mut filters = div().flex().flex_wrap().items_center().gap_2();
    filters = filters.child(search_field(theme, store, &search, &focus));

    for (value, label) in LEVELS {
        let count = count_of(&entries, value);
        let selected = level == value;
        let filter_store = store.clone();
        filters = filters.child(level_chip(
            theme,
            label,
            count,
            selected,
            move |_event, _window, cx| {
                filter_store.update(cx, |store, cx| {
                    store.page.log_level = value.to_string();
                    if let Some(mut settings) = store.settings().cloned() {
                        settings.log_level_filter = value.to_string();
                        store.save_settings(settings, cx);
                    }
                    cx.notify();
                });
            },
        ));
    }

    // The lines of the log.
    let mut card = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .rounded(px(14.0))
        .bg(theme.card)
        .border_1()
        .border_color(theme.hairline)
        .overflow_hidden();

    if visible.is_empty() {
        card = card.child(empty_block(theme));
    } else {
        let mut lines = div()
            .id(crate::ui::kit::next_id())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_2()
            .py_2()
            .font_family(FONT_MONO)
            .text_size(px(12.0));
        for entry in &visible {
            lines = lines.child(log_line(theme, entry, &setups));
        }
        card = card.child(lines);
    }

    div().flex().flex_col().h_full().child(header).child(
        div()
            .id(crate::ui::kit::next_id())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .w_full()
                    .max_w(px(1152.0))
                    .mx_auto()
                    .child(filters)
                    .child(card),
            ),
    )
}

/// The field the reader types into.
fn search_field(
    theme: &Theme,
    store: &Entity<Store>,
    search: &str,
    focus: &gpui::FocusHandle,
) -> impl IntoElement {
    let value = search.to_string();
    let current = value.clone();
    let field_store = store.clone();

    div()
        .flex_1()
        .min_w(px(180.0))
        .h(px(36.0))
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
                .text_size(px(14.0))
                .child(if value.is_empty() {
                    div()
                        .text_color(theme.muted_foreground)
                        .child("Search messages and sources")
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
                    store.page.log_search = next;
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
                field_store.update(cx, |store, cx| {
                    store.page.log_search = format!("{}{}", current, typed);
                    cx.notify();
                });
            }
        })
}

/// One of the filters of the level.
fn level_chip(
    theme: &Theme,
    label: &str,
    count: usize,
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
        .border_color(if selected {
            theme.primary
        } else {
            theme.border
        })
        .bg(if selected {
            theme.primary_soft.opacity(0.5)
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
        .child(label.to_string())
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .child(count.to_string()),
        )
        .on_click(on_click)
}

/// The place where nothing is shown yet.
fn empty_block(theme: &Theme) -> Div {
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
                .child(icon(Icon::Search, 20.0, theme.muted_foreground)),
        )
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child("No log entries"),
        )
        .child(
            div()
                .max_w(px(420.0))
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .text_align(gpui::TextAlign::Center)
                .child("Nothing matches the current filter yet. The core writes here as it runs."),
        )
}

/// One line of the log.
fn log_line(theme: &Theme, entry: &LogEntry, setups: &[SetupView]) -> Div {
    let color = level_color(theme, &entry.level);
    let mut line = div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(12.0))
        .rounded(px(6.0))
        .px_2()
        .py(px(2.0))
        .hover(|style| style.bg(theme.muted));

    line = line.child(
        div()
            .flex_none()
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child(entry.timestamp.clone()),
    );
    line = line.child(
        div()
            .flex_none()
            .w(px(44.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_size(px(12.0))
            .text_color(color)
            .child(level_label(&entry.level).to_uppercase()),
    );
    line = line.child(
        div()
            .flex_none()
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child(format!("[{}]", entry.source)),
    );
    if setups.len() > 1 {
        if let Some(id) = &entry.setup_id {
            let name = setups
                .iter()
                .find(|setup| &setup.setup.id == id)
                .map(|setup| setup.setup.name.clone())
                .unwrap_or_else(|| id.clone());
            line = line.child(
                div()
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(theme.muted_foreground)
                    .child(name),
            );
        }
    }
    line = line.child(
        div()
            .flex_1()
            .min_w_0()
            .text_size(px(12.0))
            .text_color(theme.foreground)
            .child(entry.message.clone()),
    );
    line
}

/// The name of a level.
fn level_label(level: &LogLevel) -> &'static str {
    match level {
        LogLevel::Debug => "debug",
        LogLevel::Info => "info",
        LogLevel::Warn => "warn",
        LogLevel::Error => "error",
    }
}

/// The colour of a level.
fn level_color(theme: &Theme, level: &LogLevel) -> gpui::Rgba {
    match level {
        LogLevel::Debug => theme.muted_foreground,
        LogLevel::Info => theme.success,
        LogLevel::Warn => theme.warning,
        LogLevel::Error => theme.danger,
    }
}

/// How many lines there are of a kind.
fn count_of(entries: &[LogEntry], level: &str) -> usize {
    if level == "all" {
        return entries.len();
    }
    entries
        .iter()
        .filter(|entry| level_label(&entry.level) == level)
        .count()
}

/// The lines the reader wants to see.
fn visible(entries: &[LogEntry], level: &str, search: &str) -> Vec<LogEntry> {
    let query = search.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| {
            if level != "all" && level_label(&entry.level) != level {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            entry.message.to_lowercase().contains(&query)
                || entry.source.to_lowercase().contains(&query)
        })
        .cloned()
        .collect()
}
