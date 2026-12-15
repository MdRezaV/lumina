//! The pieces every page is built from.
//!
//! The web interface uses shadcn on top of Tailwind; this is the same set
//! of parts, written against the tokens of the theme. A button here is the
//! button of the web interface: the same height, the same radius, the same
//! colours.

use gpui::div;
use gpui::prelude::*;
use gpui::{px, Div, Rgba};
use lumina_core::models::ConnectionStatus;

use crate::theme::{Theme, FONT_MONO, FONT_SANS, RADIUS_MD, RADIUS_XL};
use crate::ui::icons::Icon;
use std::sync::atomic::{AtomicU64, Ordering};

/// Every control needs an identity of its own, so the interface can tell them
/// apart when they are drawn.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Resets the per-frame automatic control identity counter so persistent
/// buttons keep identical IDs across background ticks and repaints.
pub fn reset_ids() {
    NEXT_ID.store(1, Ordering::Relaxed);
}

/// The next identity of a control.
pub fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Draws one of the marks of the interface.
pub fn icon(icon: Icon, size: f32, color: Rgba) -> impl IntoElement {
    let svg = icon.svg(size, color);
    div().flex_none().size(px(size)).child(
        gpui::svg()
            .data(svg.as_bytes())
            .size(px(size))
            .text_color(color),
    )
}

/// The kind of a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonVariant {
    Default,
    Outline,
    Secondary,
    Ghost,
    Destructive,
    Link,
}

/// The size of a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonSize {
    Default,
    Small,
    ExtraSmall,
    Icon,
    IconSmall,
}

impl ButtonSize {
    /// The height of the button, in pixels.
    pub fn height(self) -> f32 {
        match self {
            ButtonSize::Default => 36.0,
            ButtonSize::Small => 32.0,
            ButtonSize::ExtraSmall => 28.0,
            ButtonSize::Icon => 36.0,
            ButtonSize::IconSmall => 32.0,
        }
    }

    /// The width of the button, in pixels, when it holds only a mark.
    pub fn width(self) -> f32 {
        self.height()
    }

    /// The gap between the parts of the button, in pixels.
    pub fn gap(self) -> f32 {
        match self {
            ButtonSize::Default => 8.0,
            ButtonSize::Small | ButtonSize::ExtraSmall => 6.0,
            _ => 0.0,
        }
    }

    /// The padding of the button, in pixels.
    pub fn padding(self) -> f32 {
        match self {
            ButtonSize::Default => 14.0,
            ButtonSize::Small => 12.0,
            ButtonSize::ExtraSmall => 8.0,
            _ => 0.0,
        }
    }

    /// The size of the label of the button, in pixels.
    pub fn font_size(self) -> f32 {
        match self {
            ButtonSize::Default => 14.0,
            ButtonSize::Small => 12.8,
            ButtonSize::ExtraSmall => 12.0,
            _ => 14.0,
        }
    }
}

/// A button with a label.
pub fn button(
    theme: &Theme,
    variant: ButtonVariant,
    size: ButtonSize,
    label: impl Into<String>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    button_with_icon(theme, variant, size, None, label, on_click)
}

/// A button with a mark and a label.
pub fn button_with_icon(
    theme: &Theme,
    variant: ButtonVariant,
    size: ButtonSize,
    mark: Option<Icon>,
    label: impl Into<String>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    button_with_id(
        next_id(),
        theme,
        variant,
        size,
        mark,
        label,
        on_click,
    )
}

/// A button with an explicit deterministic element ID.
pub fn button_with_id(
    id: impl Into<gpui::ElementId>,
    theme: &Theme,
    variant: ButtonVariant,
    size: ButtonSize,
    mark: Option<Icon>,
    label: impl Into<String>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let label = label.into();
    let mut element = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(size.height()))
        .gap(px(size.gap()))
        .px(px(size.padding()))
        .rounded(px(RADIUS_MD))
        .text_size(px(size.font_size()))
        .font_weight(gpui::FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .border_1()
        .border_color(gpui::transparent_black());

    if matches!(size, ButtonSize::Icon | ButtonSize::IconSmall) {
        element = element.w(px(size.width())).p_0();
    }

    element = match variant {
        ButtonVariant::Default => element
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
            .hover(|style| style.bg(theme.primary.opacity(0.8))),
        ButtonVariant::Outline => element
            .bg(theme.background)
            .border_color(theme.border)
            .text_color(theme.foreground)
            .hover(|style| style.bg(theme.muted)),
        ButtonVariant::Secondary => element
            .bg(theme.secondary)
            .text_color(theme.secondary_foreground)
            .hover(|style| style.bg(theme.accent)),
        ButtonVariant::Ghost => element
            .bg(gpui::transparent_black())
            .text_color(theme.foreground)
            .hover(|style| style.bg(theme.muted)),
        ButtonVariant::Destructive => element
            .bg(theme.danger.opacity(0.10))
            .text_color(theme.danger)
            .hover(|style| style.bg(theme.danger.opacity(0.20))),
        ButtonVariant::Link => element
            .bg(gpui::transparent_black())
            .text_color(theme.primary_strong)
            .hover(|style| style.text_color(theme.primary)),
    };

    if let Some(mark) = mark {
        let color = match variant {
            ButtonVariant::Default => theme.primary_foreground,
            ButtonVariant::Outline => theme.foreground,
            ButtonVariant::Secondary => theme.secondary_foreground,
            ButtonVariant::Ghost => theme.foreground,
            ButtonVariant::Destructive => theme.danger,
            ButtonVariant::Link => theme.primary_strong,
        };
        let mark_size = if matches!(size, ButtonSize::ExtraSmall) {
            12.0
        } else {
            16.0
        };
        element = element.child(icon(mark, mark_size, color));
    }

    element.id(id).child(label).on_click(on_click)
}

/// A button that holds only a mark.
pub fn icon_button(
    theme: &Theme,
    variant: ButtonVariant,
    size: ButtonSize,
    mark: Icon,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    button_with_icon(theme, variant, size, Some(mark), "", on_click)
}

/// A button that holds only a mark with an explicit deterministic element ID.
pub fn icon_button_with_id(
    id: impl Into<gpui::ElementId>,
    theme: &Theme,
    variant: ButtonVariant,
    size: ButtonSize,
    mark: Icon,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    button_with_id(id, theme, variant, size, Some(mark), "", on_click)
}

/// A card: the panel every block of content sits in.
pub fn card(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(RADIUS_XL))
        .bg(theme.card)
        .border_1()
        .border_color(theme.hairline)
        .p_4()
}

/// The heading of a card.
pub fn card_title(theme: &Theme, text: impl Into<String>) -> Div {
    div()
        .w_full()
        .min_w_0()
        .text_size(px(16.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.card_foreground)
        .child(text.into())
}

/// The explanation under the heading of a card.
pub fn card_description(theme: &Theme, text: impl Into<String>) -> Div {
    div()
        .w_full()
        .min_w_0()
        .text_size(px(14.0))
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// The kind of a badge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BadgeVariant {
    Neutral,
    Primary,
    Success,
    Warning,
    Danger,
}

/// A small pill of text.
pub fn badge(theme: &Theme, variant: BadgeVariant, text: impl Into<String>) -> Div {
    let (background, foreground) = match variant {
        BadgeVariant::Neutral => (theme.muted, theme.muted_foreground),
        BadgeVariant::Primary => (theme.primary_soft, theme.primary_soft_foreground),
        BadgeVariant::Success => (theme.success_soft, theme.success),
        BadgeVariant::Warning => (theme.warning_soft, theme.warning),
        BadgeVariant::Danger => (theme.danger_soft, theme.danger),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .rounded_full()
        .px_2()
        .py(px(2.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .bg(background)
        .text_color(foreground)
        .child(text.into())
}

/// A small square of colour that carries the state of the tunnel.
pub fn status_dot(theme: &Theme, status: &str) -> Div {
    div()
        .flex_none()
        .size(px(8.0))
        .rounded_full()
        .bg(theme.status_color(status))
}

/// The colour of a tunnel state.
pub fn status_tone(theme: &Theme, status: &str) -> Rgba {
    theme.status_color(status)
}

/// A pill that carries the state of the tunnel.
pub fn status_chip(theme: &Theme, status: &str) -> Div {
    let color = theme.status_color(status);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .rounded_full()
        .px_2()
        .py(px(2.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .bg(color.opacity(0.12))
        .text_color(color)
        .child(status_dot(theme, status))
        .child(crate::app::format::status_label(status))
}

/// Three bars that carry the meaning of a measured latency.
pub fn signal_bars(theme: &Theme, latency_ms: Option<f64>) -> Div {
    let bars = match latency_ms {
        None => 0,
        Some(ms) if ms < 180.0 => 3,
        Some(ms) if ms < 450.0 => 2,
        Some(_) => 1,
    };
    let color = match bars {
        3 => theme.success,
        2 => theme.warning,
        1 => theme.danger,
        _ => theme.muted_foreground,
    };

    let mut row = div()
        .flex()
        .flex_none()
        .items_end()
        .gap(px(2.0))
        .h(px(14.0));
    for level in 1..=3 {
        let height = 4.0 * level as f32 + 1.0;
        row = row.child(
            div()
                .w(px(3.0))
                .h(px(height))
                .rounded(px(1.0))
                .bg(if level <= bars {
                    color
                } else {
                    theme.hairline_strong
                }),
        );
    }
    row
}

/// A line of numbers, set in the mono face.
pub fn mono(theme: &Theme, text: impl Into<String>, size: f32) -> Div {
    div()
        .font_family(FONT_MONO)
        .text_size(px(size))
        .text_color(theme.foreground)
        .child(text.into())
}

/// The heading of a page, with the actions on the trailing edge.
pub fn page_header(
    theme: &Theme,
    title: impl Into<String>,
    description: Option<String>,
    actions: Option<Div>,
) -> Div {
    let mut header = div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_start()
        .justify_between()
        .gap_x(px(16.0))
        .gap_y(px(12.0))
        .border_b_1()
        .border_color(theme.hairline)
        .bg(theme.canvas)
        .px_4()
        .py_4();

    let mut heading = div().flex().flex_col().flex_1().min_w(px(220.0)).gap(px(4.0));
    heading = heading.child(
        div()
            .w_full()
            .min_w_0()
            .font_family(FONT_SANS)
            .text_size(px(20.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(title.into()),
    );
    if let Some(description) = description {
        heading = heading.child(
            div()
                .w_full()
                .min_w_0()
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .child(description),
        );
    }

    header = header.child(heading);
    if let Some(actions) = actions {
        header = header.child(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(actions),
        );
    }
    header
}

/// The name of a tunnel state, as the word beside the mark.
pub fn status_word(status: &ConnectionStatus) -> &'static str {
    crate::app::format::status_label(crate::app::format::status_str(status))
}

/// One choice of a select.
#[derive(Clone, Debug)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

impl SelectOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Options for customising a single-line text field.
#[derive(Clone, Copy, Default)]
pub struct TextFieldOptions {
    pub masked: bool,
    pub monospace: bool,
    pub multiline: bool,
}

/// A one line field the user types into.
///
/// The field is drawn the way the web interface draws it: the same height,
/// the same radius, the same border. The text of the field lives in the
/// store, so the field keeps it between the frames.
pub fn text_field(
    theme: &Theme,
    value: &str,
    placeholder: &str,
    focus: &gpui::FocusHandle,
    on_change: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    text_field_opts(
        theme,
        value,
        placeholder,
        focus,
        TextFieldOptions::default(),
        on_change,
    )
}

/// A text field with masking, monospace, or multiline options.
pub fn text_field_opts(
    theme: &Theme,
    value: &str,
    placeholder: &str,
    focus: &gpui::FocusHandle,
    opts: TextFieldOptions,
    on_change: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let value = value.to_string();
    let current = value.clone();
    let display = if opts.masked {
        "•".repeat(value.chars().count())
    } else {
        value.clone()
    };
    let ring = theme.ring;
    let focus_click = focus.clone();

    let mut inner = div()
        .flex()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .items_center()
        .text_size(px(14.0));
    if opts.monospace {
        inner = inner.font_family(FONT_MONO).text_size(px(13.0));
    }
    if display.is_empty() {
        let mut p = div()
            .w_full()
            .min_w_0()
            .text_color(theme.muted_foreground);
        if !opts.multiline {
            p = p.whitespace_nowrap().truncate();
        }
        inner = inner.child(p.child(placeholder.to_string()));
    } else {
        let mut d = div().w_full().min_w_0().text_color(theme.foreground);
        if !opts.multiline {
            d = d.whitespace_nowrap().truncate();
        }
        inner = inner.child(d.child(display));
    }

    let mut field = div()
        .flex()
        .flex_none()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .px_3()
        .rounded(px(RADIUS_MD))
        .bg(theme.background)
        .border_1()
        .border_color(theme.input)
        .cursor_text()
        .track_focus(focus);

    if opts.multiline {
        field = field.min_h(px(84.0)).py_2().items_start();
    } else {
        field = field.h(px(36.0)).items_center();
    }

    field
        .child(inner)
        .id(next_id())
        .focus(move |style| style.border_color(ring))
        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
            window.focus(&focus_click, cx);
        })
        .on_key_down(move |event, window, cx| {
            let key = event.keystroke.key.clone();
            let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
            if ctrl {
                match key.as_str() {
                    "v" | "V" => {
                        if let Some(pasted) = cx.read_from_clipboard().and_then(|c| c.text()) {
                            let clean = if opts.multiline {
                                pasted.replace("\r\n", "\n")
                            } else {
                                pasted.replace(['\r', '\n'], "")
                            };
                            if !clean.is_empty() {
                                on_change(format!("{}{}", current, clean), window, cx);
                            }
                        }
                    }
                    "c" | "C" => {
                        if !opts.masked && !current.is_empty() {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(current.clone()));
                        }
                    }
                    "x" | "X" => {
                        if !opts.masked && !current.is_empty() {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(current.clone()));
                        }
                        on_change(String::new(), window, cx);
                    }
                    "u" | "U" => {
                        on_change(String::new(), window, cx);
                    }
                    "w" | "W" | "backspace" => {
                        let trimmed = current.trim_end();
                        let next = match trimmed.rfind(char::is_whitespace) {
                            Some(idx) => current[..=idx].to_string(),
                            None => String::new(),
                        };
                        on_change(next, window, cx);
                    }
                    _ => {}
                }
                return;
            }
            if key == "backspace" {
                let mut next = current.clone();
                next.pop();
                on_change(next, window, cx);
                return;
            }
            if key == "enter" {
                if opts.multiline {
                    on_change(format!("{}\n", current), window, cx);
                }
                return;
            }
            if key == "escape" || key == "tab" {
                return;
            }
            if key == "space" {
                on_change(format!("{} ", current), window, cx);
                return;
            }
            let typed = match event.keystroke.key_char.clone() {
                Some(text) if !text.is_empty() => Some(text),
                _ if key.chars().count() == 1 => Some(key.clone()),
                _ => None,
            };
            if let Some(typed) = typed {
                on_change(format!("{}{}", current, typed), window, cx);
            }
        })
}

/// A field that picks one of a few values.
///
/// The list opens floating over the layout beneath the trigger.
pub fn select_field(
    theme: &Theme,
    label: &str,
    options: &[SelectOption],
    open: bool,
    on_toggle: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    on_pick: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let trigger = div()
        .flex()
        .flex_none()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap_2()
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
        .child(icon(Icon::ChevronDown, 16.0, theme.muted_foreground))
        .id(next_id())
        .on_click(on_toggle);

    let on_pick = std::sync::Arc::new(on_pick);
    let mut column = div()
        .flex()
        .flex_col()
        .flex_none()
        .min_w_0()
        .relative()
        .child(trigger);

    if open {
        let mut panel = div()
            .flex()
            .flex_col()
            .min_w(px(180.0))
            .max_w(px(320.0))
            .mt(px(4.0))
            .py_1()
            .rounded(px(RADIUS_MD))
            .bg(theme.elevated)
            .border_1()
            .border_color(theme.hairline_strong)
            .shadow_md()
            .overflow_hidden();

        for option in options {
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .min_h(px(32.0))
                    .px_3()
                    .py_1()
                    .text_size(px(13.0))
                    .text_color(theme.foreground)
                    .hover(|style| style.bg(theme.accent))
                    .cursor_pointer()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(option.label.clone()),
                    )
                    .id(next_id())
                    .on_click({
                        let value = option.value.clone();
                        let on_pick = on_pick.clone();
                        move |_event, window, cx| on_pick(value.clone(), window, cx)
                    }),
            );
        }

        column = column.child(
            div().h_0().w_full().child(
                gpui::deferred(
                    gpui::anchored()
                        .anchor(gpui::Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.0))
                        .child(panel),
                )
                .priority(20),
            ),
        );
    }

    column
}

/// A small switch, the way the settings page draws it.
pub fn switch(
    theme: &Theme,
    checked: bool,
    on_toggle: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let track = if checked {
        theme.primary
    } else {
        theme.hairline_strong
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .w(px(36.0))
        .h(px(20.0))
        .rounded_full()
        .bg(track)
        .px(px(2.0))
        .cursor_pointer()
        .child(
            div()
                .size(px(16.0))
                .rounded_full()
                .bg(gpui::white())
                .when(checked, |knob| knob.ml(px(16.0))),
        )
        .id(next_id())
        .on_click(on_toggle)
}

/// A small box that carries a choice.
pub fn checkbox(theme: &Theme, checked: bool) -> impl IntoElement {
    let box_style = div()
        .flex_none()
        .size(px(16.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(if checked { theme.primary } else { theme.input })
        .bg(if checked {
            theme.primary
        } else {
            theme.background
        })
        .items_center()
        .justify_center();

    if checked {
        box_style.child(icon(Icon::Check, 12.0, theme.primary_foreground))
    } else {
        box_style
    }
}

/// A bar that shows how much of an allowance is used.
pub fn usage_meter(theme: &Theme, used: u64, total: u64) -> impl IntoElement {
    let share = if total > 0 {
        ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .h(px(6.0))
                .w_full()
                .rounded_full()
                .bg(theme.muted)
                .child(
                    div()
                        .h_full()
                        .w(gpui::DefiniteLength::Fraction((share / 100.0) as f32))
                        .rounded_full()
                        .bg(theme.primary),
                ),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .child(format!(
                    "{} used · {}%",
                    crate::app::format::format_bytes(used as f64),
                    share.round() as u32
                ))
                .child(crate::app::format::format_bytes(total as f64)),
        )
}

/// A chip that carries the protocol of a server.
pub fn protocol_badge(theme: &Theme, protocol: &str) -> Div {
    let label = match protocol {
        "vless" => "VLESS",
        "vmess" => "VMess",
        "trojan" => "Trojan",
        "shadowsocks" => "Shadowsocks",
        "hysteria2" => "Hysteria2",
        "tuic" => "TUIC",
        "wireguard" => "WireGuard",
        other => other,
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(18.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.muted)
        .px(px(6.0))
        .text_size(px(10.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
        .child(label.to_string())
}

/// A place where nothing is shown yet.
pub fn empty_state(theme: &Theme, title: &str, description: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .py(px(48.0))
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::MEDIUM)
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

/// The name of a group of settings.
pub fn section_heading(theme: &Theme, text: &str) -> Div {
    div()
        .w_full()
        .min_w_0()
        .text_size(px(13.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
        .child(text.to_string())
}

/// A line that separates two blocks.
pub fn separator(theme: &Theme) -> Div {
    div().h_px().w_full().bg(theme.hairline)
}

/// Renders a crisp scannable QR code on a quiet white mat.
pub fn qr_canvas(theme: &Theme, payload: &str, size_px: f32) -> Div {
    let Ok(code) = qrcode::QrCode::new(payload.as_bytes()) else {
        return div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(size_px))
            .rounded(px(RADIUS_MD))
            .bg(theme.muted)
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child("QR unavailable");
    };
    let width = code.width();
    let module_px = ((size_px - 24.0) / width.max(1) as f32).floor().max(2.0);
    let colors = code.to_colors();

    let mut rows = div().flex().flex_col().flex_none();
    for y in 0..width {
        let mut row = div().flex().flex_row().flex_none();
        for x in 0..width {
            let dark = matches!(colors[y * width + x], qrcode::Color::Dark);
            row = row.child(div().size(px(module_px)).bg(if dark {
                gpui::rgb(0x09090b)
            } else {
                gpui::rgb(0xffffff)
            }));
        }
        rows = rows.child(row);
    }

    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .p(px(12.0))
        .rounded(px(RADIUS_XL))
        .bg(gpui::rgb(0xffffff))
        .border_1()
        .border_color(theme.hairline)
        .child(rows)
}
