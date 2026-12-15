//! The page that watches a website from the outside.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use chrono::Timelike;

use gpui::div;
use gpui::prelude::*;
use gpui::{px, App, Div, Entity, Window};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::app::store::Store;
use crate::theme::{Theme, FONT_MONO};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    button, button_with_icon, card, checkbox, icon, page_header, select_field, text_field,
    ButtonSize, ButtonVariant, SelectOption,
};

/// How long the page keeps the answers of the service.
const FRESH: Duration = Duration::from_secs(2);

/// How many days of checks the service keeps.
const RETENTION_DAYS: i64 = 167;

/// The ways the history can be read.
const RESOLUTIONS: [(&str, &str); 3] = [
    ("daily", "Daily"),
    ("hourly", "Hourly"),
    ("minutely", "Minutely"),
];

/// The settings of the monitor.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct MonitorConfig {
    url: String,
    interval: u32,
    setup_ids: Vec<String>,
}

/// What the monitor is doing now.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct MonitorSnapshot {
    config: MonitorConfig,
    mode: String,
    checking: bool,
    next_at: Option<i64>,
    error: Option<String>,
    history_id: i64,
    last_at: Option<i64>,
}

/// The checks of every setup.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct MonitorHistory {
    history_id: i64,
    series: BTreeMap<String, BTreeMap<i64, MonitorBucket>>,
}

/// What happened in one period.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct MonitorBucket {
    success: u32,
    http_errors: u32,
    unreachable: u32,
    offline: u32,
    skipped: u32,
    check_errors: u32,
    latency_count: u32,
    latency_total_ms: u64,
    min_latency_ms: Option<u32>,
    max_latency_ms: Option<u32>,
    unobserved_ms: i64,
    last_error: Option<String>,
}

/// The state the page keeps between the frames.
#[derive(Default)]
struct Local {
    /// The state of the monitor, and when it was read.
    snapshot: Option<(Instant, Option<MonitorSnapshot>)>,
    /// True while a snapshot request is in flight.
    snapshot_loading: bool,
    /// The history of the checks, and the bounds it was asked for.
    history: Option<(Instant, String, Option<MonitorHistory>)>,
    /// Key of history request currently in flight.
    history_loading: Option<String>,
    /// Selected timestamp bucket per setup ID for inspection.
    selected_bucket: HashMap<String, i64>,
    /// The way the history is read.
    resolution: String,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// The colour of one square of the history.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Healthy,
    Mixed,
    Degraded,
    Failed,
    Gap,
    Empty,
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let narrow = window.viewport_size().width < px(1080.0);
    let stack_cards = window.viewport_size().width < px(1160.0);
    let (setups, url, focus) = {
        let state = store.read(cx);
        (
            state
                .bootstrap
                .as_ref()
                .map(|state| state.setups.clone())
                .unwrap_or_default(),
            state.page.monitor_url.clone(),
            state.focus.monitor_url.clone(),
        )
    };

    // What the monitor is doing, and what it checked (non-blocking cached + async refresh).
    let snapshot = ask_snapshot(store, cx);
    let resolution = LOCAL.with(|local| local.borrow().resolution.clone());
    let resolution = if resolution.is_empty() {
        "daily".to_string()
    } else {
        resolution
    };
    let now = chrono::Utc::now().timestamp_millis();
    let edges = edges(&resolution, now);
    let website = snapshot
        .as_ref()
        .map(|snapshot| snapshot.config.url.clone())
        .unwrap_or_default();
    let selected = snapshot
        .as_ref()
        .map(|snapshot| snapshot.config.setup_ids.clone())
        .unwrap_or_default();
    let history = ask_history(store, &website, &edges, cx);
    refresh(store, cx);

    let mode = snapshot
        .as_ref()
        .map(|snapshot| snapshot.mode.clone())
        .unwrap_or_default();
    let checking = snapshot
        .as_ref()
        .map(|snapshot| snapshot.checking)
        .unwrap_or(false);
    let failure = snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.error.clone())
        .filter(|message| !message.is_empty());

    // The header.
    let header = page_header(
        theme,
        "Monitoring",
        Some("Website availability and response times by Setup.".to_string()),
        Some(monitor_badge(theme, &mode)),
    );

    // The card that holds the settings.
    let mut card = div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(14.0))
        .bg(theme.card)
        .border_1()
        .border_color(theme.hairline)
        .overflow_hidden();

    let mut halves = if narrow {
        div().flex().flex_col().w_full()
    } else {
        div().flex().w_full()
    };

    // The left half: the website and the interval.
    let mut left = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .flex_1()
        .min_w_0()
        .px_5()
        .py_5();
    if narrow {
        left = left.border_b_1().border_color(theme.hairline);
    } else {
        left = left.border_r_1().border_color(theme.hairline);
    }

    left = left.child(
        div()
            .text_size(px(13.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child("Website URL"),
    );

    let shown_url = if url.is_empty() {
        website.clone()
    } else {
        url.clone()
    };
    let url_store = store.clone();
    left = left.child(text_field(
        theme,
        &shown_url,
        "https://example.com",
        &focus,
        move |next, _window, cx| {
            url_store.update(cx, |store, cx| {
                store.page.monitor_url = next;
                cx.notify();
            });
        },
    ));

    let open_interval = store.read(cx).page.open_menu.as_deref() == Some("interval");
    let mut row = div().flex().flex_wrap().items_center().gap(px(10.0));
    row = row.child(interval_field(theme, store, &snapshot, open_interval));

    let config = MonitorConfig {
        url: shown_url.clone(),
        interval: snapshot
            .as_ref()
            .map(|snapshot| snapshot.config.interval)
            .unwrap_or(60),
        setup_ids: selected.clone(),
    };
    if mode != "idle" {
        let stop_store = store.clone();
        row = row.child(button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Default,
            Some(Icon::Square),
            "Stop monitoring",
            move |_event, _window, cx| {
                ask_command(stop_store.clone(), "stop", None, cx);
            },
        ));
    } else {
        let start_store = store.clone();
        let start_config = config.clone();
        row = row.child(button_with_icon(
            theme,
            ButtonVariant::Default,
            ButtonSize::Default,
            Some(Icon::Play),
            "Start monitoring",
            move |_event, _window, cx| {
                ask_command(start_store.clone(), "start", Some(start_config.clone()), cx);
            },
        ));
        let check_store = store.clone();
        let check_config = config.clone();
        row = row.child(button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::Default,
            None,
            "Check once",
            move |_event, _window, cx| {
                ask_command(check_store.clone(), "check", Some(check_config.clone()), cx);
            },
        ));
    }
    left = left.child(row);

    left = left.child(
        div()
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child("Checks follow each Setup's HTTP routing. Monitoring runs with the window closed and resumes when the background service starts."),
    );

    // The right half: the setups that are watched.
    let mut right = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .px_5()
        .py_5();
    if narrow {
        right = right.w_full();
    } else {
        right = right.w(px(360.0)).flex_none();
    }

    let mut heading = div().flex().items_center().justify_between().gap_2();
    heading = heading.child(
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Setups"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.muted_foreground)
                    .child(format!("{} selected", selected.len())),
            ),
    );
    let running = setups
        .iter()
        .filter(|setup| setup.status == lumina_core::models::ConnectionStatus::Connected)
        .map(|setup| setup.setup.id.clone())
        .collect::<Vec<_>>();
    let select_store = store.clone();
    heading = heading.child(button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::Small,
        "Select running",
        move |_event, _window, cx| {
            let mut next = current_config(&select_store, cx);
            next.setup_ids = running.clone();
            ask_command(select_store.clone(), "configure", Some(next), cx);
        },
    ));
    right = right.child(heading);

    if setups.is_empty() {
        right = right.child(
            div()
                .py_2()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("Create a Setup to begin monitoring."),
        );
    } else {
        let mut list = div()
            .id(crate::ui::kit::next_id())
            .max_h(px(128.0))
            .overflow_y_scroll()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.hairline);
        for setup in &setups {
            let checked = selected.contains(&setup.setup.id);
            let running = setup.status == lumina_core::models::ConnectionStatus::Connected;
            let id = setup.setup.id.clone();
            let mut ids = selected.clone();
            ids.retain(|item| item != &id);
            if !checked {
                ids.push(id.clone());
            }
            let toggle_store = store.clone();
            let mut row = div()
                .id(crate::ui::kit::next_id())
                .flex()
                .items_center()
                .gap(px(10.0))
                .w_full()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(theme.hairline)
                .cursor_pointer()
                .hover(|style| style.bg(theme.muted))
                .on_click(move |_event, _window, cx| {
                    let mut next = current_config(&toggle_store, cx);
                    next.setup_ids = ids.clone();
                    ask_command(toggle_store.clone(), "configure", Some(next), cx);
                });
            row = row.child(div().child(checkbox(theme, checked)));
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(setup.setup.name.clone()),
            );
            row = row.child(
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(if running {
                        theme.success
                    } else {
                        theme.muted_foreground
                    })
                    .child(if running { "Running" } else { "Offline" }),
            );
            list = list.child(row);
        }
        right = right.child(list);
    }

    halves = halves.child(left).child(right);
    card = card.child(halves);

    // The foot of the card.
    let mut footer = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(16.0))
        .gap_y(px(4.0))
        .min_h(px(40.0))
        .w_full()
        .border_t_1()
        .border_color(theme.hairline)
        .bg(theme.field)
        .px_5()
        .py_2()
        .text_size(px(12.0))
        .text_color(theme.muted_foreground);
    if checking {
        footer = footer
            .child(icon(Icon::Radio, 14.0, theme.muted_foreground))
            .child("Checking website…");
    } else if mode != "idle" {
        if let Some(next_at) = snapshot.as_ref().and_then(|snapshot| snapshot.next_at) {
            footer = footer
                .child(icon(Icon::Clock3, 14.0, theme.muted_foreground))
                .child(format!("Next check at {}", clock_label(next_at)));
        }
    } else if snapshot.is_some() && failure.is_none() {
        footer = footer
            .child(icon(Icon::Check, 14.0, theme.muted_foreground))
            .child("Settings saved");
    } else if snapshot.is_none() && failure.is_none() {
        footer = footer.child("Loading monitoring settings…");
    }
    if let Some(failure) = &failure {
        footer = footer.child(div().text_color(theme.danger).child(failure.clone()));
    }
    card = card.child(footer);

    // The activity of the checks.
    let mut activity = div().flex().flex_col().gap(px(12.0)).w_full();
    let mut activity_head = div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_between()
        .gap_3();
    activity_head = activity_head.child(
        div()
            .font_family(crate::theme::FONT_SANS)
            .text_size(px(18.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child("Check activity"),
    );
    let mut group = div().flex().items_center().gap(px(2.0));
    for (value, label) in RESOLUTIONS {
        let selected = resolution == value;
        let resolution_store = store.clone();
        group = group.child(resolution_button(
            theme,
            label,
            selected,
            move |_event, _window, cx| {
                LOCAL.with(|local| local.borrow_mut().resolution = value.to_string());
                resolution_store.update(cx, |_store, cx| cx.notify());
            },
        ));
    }
    activity_head = activity_head.child(group);
    activity = activity.child(activity_head);

    // The legend.
    let mut legend = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2();
    let mut marks = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(12.0))
        .gap_y(px(6.0))
        .text_size(px(12.0))
        .text_color(theme.muted_foreground);
    for (tone, label) in [
        (Tone::Healthy, "All passed"),
        (Tone::Mixed, "Mostly passed"),
        (Tone::Degraded, "Mostly failed"),
        (Tone::Failed, "All failed"),
        (Tone::Gap, "No observation"),
        (Tone::Empty, "No checks"),
    ] {
        marks = marks.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(square(theme, tone, 10.0))
                .child(label),
        );
    }
    legend = legend.child(marks);
    legend = legend.child(
        div()
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child(format!("{} days retained · Local time", RETENTION_DAYS)),
    );
    activity = activity.child(legend);

    // One card per setup.
    if website.is_empty() || selected.is_empty() {
        activity = activity.child(empty_activity(theme));
    } else {
        let mut cards = div().flex().flex_col().gap(px(12.0)).w_full();
        for id in &selected {
            let name = setups
                .iter()
                .find(|setup| &setup.setup.id == id)
                .map(|setup| setup.setup.name.clone())
                .unwrap_or_else(|| "Removed Setup".to_string());
            let series = history
                .as_ref()
                .and_then(|history| history.series.get(id))
                .cloned()
                .unwrap_or_default();
            cards = cards.child(setup_card(
                store,
                theme,
                id,
                &name,
                &series,
                &edges,
                now,
                stack_cards,
            ));
        }
        activity = activity.child(cards);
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
                    .gap(px(28.0))
                    .w_full()
                    .max_w(px(1152.0))
                    .mx_auto()
                    .child(card)
                    .child(activity),
            ),
    )
}

/// The badge that says what the monitor is doing.
fn monitor_badge(theme: &Theme, mode: &str) -> Div {
    let (label, color) = match mode {
        "repeat" => ("Monitoring", theme.success),
        "once" => ("Checking once", theme.warning),
        _ => ("Paused", theme.muted_foreground),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(theme.hairline)
        .px(px(10.0))
        .py(px(4.0))
        .text_size(px(12.0))
        .text_color(theme.foreground)
        .child(div().size(px(6.0)).rounded_full().bg(color))
        .child(label.to_string())
}

/// The field that picks how often the website is checked.
fn interval_field(
    theme: &Theme,
    store: &Entity<Store>,
    snapshot: &Option<MonitorSnapshot>,
    open: bool,
) -> impl IntoElement {
    let intervals = [15u32, 30, 60, 120, 300];
    let options: Vec<SelectOption> = intervals
        .iter()
        .map(|seconds| SelectOption::new(seconds.to_string(), interval_label(*seconds)))
        .collect();
    let current = snapshot
        .as_ref()
        .map(|snapshot| snapshot.config.interval)
        .unwrap_or(60);
    let label = interval_label(current);
    let interval_store = store.clone();
    let pick_store = store.clone();
    select_field(
        theme,
        &label,
        &options,
        open,
        move |_event, _window, cx| {
            interval_store.update(cx, |store, cx| {
                let is_open = store.page.open_menu.as_deref() == Some("interval");
                store.page.open_menu = if is_open {
                    None
                } else {
                    Some("interval".to_string())
                };
                cx.notify();
            });
        },
        move |value, _window, cx| {
            let seconds = value.parse::<u32>().unwrap_or(60);
            let mut config = current_config(&pick_store, cx);
            config.interval = seconds;
            pick_store.update(cx, |store, cx| {
                store.page.open_menu = None;
                cx.notify();
            });
            ask_command(pick_store.clone(), "configure", Some(config), cx);
        },
    )
}

/// The name of an interval.
fn interval_label(seconds: u32) -> String {
    if seconds < 60 {
        format!("Every {} seconds", seconds)
    } else {
        format!("Every {} min", seconds / 60)
    }
}

/// One of the ways the history can be read.
fn resolution_button(
    theme: &Theme,
    label: &str,
    selected: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(crate::ui::kit::next_id())
        .flex()
        .flex_none()
        .items_center()
        .h(px(32.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(if selected {
            theme.input
        } else {
            theme.hairline
        })
        .bg(if selected {
            gpui::Hsla::from(theme.muted)
        } else {
            gpui::transparent_black()
        })
        .text_size(px(13.0))
        .text_color(theme.foreground)
        .cursor_pointer()
        .child(label.to_string())
        .on_click(on_click)
}

/// The place where no check has been made yet.
fn empty_activity(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .justify_center()
        .gap(px(8.0))
        .min_h(px(128.0))
        .w_full()
        .rounded(px(8.0))
        .border_1()
        .border_dashed()
        .border_color(theme.hairline)
        .px_5()
        .py_6()
        .child(icon(Icon::Activity, 20.0, theme.muted_foreground))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child("No check activity yet"),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("Enter a website and select the Setups you want to compare."),
        )
}

/// One card per setup, with the history of its checks.
#[allow(clippy::too_many_arguments)]
fn setup_card(
    store: &Entity<Store>,
    theme: &Theme,
    setup_id: &str,
    name: &str,
    series: &BTreeMap<i64, MonitorBucket>,
    edges: &[i64],
    now: i64,
    stacked: bool,
) -> Div {
    let mut card = card(theme).gap(px(12.0));
    card = card.child(
        div()
            .font_family(crate::theme::FONT_SANS)
            .text_size(px(16.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(name.to_string()),
    );

    let starts: Vec<i64> = edges[..edges.len().saturating_sub(1)].to_vec();
    let default_active = series
        .keys()
        .next_back()
        .copied()
        .unwrap_or_else(|| starts.last().copied().unwrap_or_default());
    let active = LOCAL.with(|l| {
        l.borrow()
            .selected_bucket
            .get(setup_id)
            .copied()
            .filter(|t| starts.contains(t))
            .unwrap_or(default_active)
    });

    let mut heat_wrap = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .flex_1()
        .min_w_0();

    if let (Some(&first_ts), Some(&last_ts)) = (starts.first(), starts.last()) {
        let short_date = |ts: i64| -> String {
            chrono::DateTime::from_timestamp_millis(ts)
                .map(|m| {
                    m.with_timezone(&chrono::Local)
                        .format("%b %d")
                        .to_string()
                        .replace(" 0", " ")
                })
                .unwrap_or_else(|| "-".to_string())
        };
        heat_wrap = heat_wrap.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .child(short_date(first_ts))
                .child(short_date(last_ts)),
        );
    }

    let step = 7usize;
    let mut cols_row = div().flex().items_start().gap(px(5.0)).w_full();
    for chunk in starts.chunks(step) {
        let mut col = div().flex().flex_col().gap(px(5.0));
        for &ts in chunk {
            let selected_sq = ts == active;
            let sid = setup_id.to_string();
            let s_sq = store.clone();
            col = col.child(
                square(theme, tone_of(series.get(&ts)), 15.0)
                    .when(selected_sq, |el| el.border_color(theme.foreground))
                    .cursor_pointer()
                    .id(crate::ui::kit::next_id())
                    .on_click(move |_, _, cx| {
                        LOCAL.with(|l| {
                            l.borrow_mut().selected_bucket.insert(sid.clone(), ts);
                        });
                        s_sq.update(cx, |_, cx| cx.notify());
                    }),
            );
        }
        cols_row = cols_row.child(col);
    }
    let heat = heat_wrap.child(cols_row);

    let index = starts
        .iter()
        .position(|start| *start == active)
        .unwrap_or_else(|| starts.len().saturating_sub(1));
    let end = edges
        .get(index + 1)
        .copied()
        .unwrap_or_else(|| active + 86_400_000);

    let mut row = if stacked {
        div().flex().flex_col().gap(px(12.0)).w_full()
    } else {
        div().flex().items_start().gap(px(16.0)).w_full()
    };
    row = row.child(heat);
    row = row.child(statistics(
        theme,
        active,
        end,
        series.get(&active),
        end > now,
        stacked,
    ));
    card = card.child(row);
    card
}

/// The panel that carries the numbers of one period.
fn statistics(
    theme: &Theme,
    start: i64,
    end: i64,
    bucket: Option<&MonitorBucket>,
    recent: bool,
    full_width: bool,
) -> Div {
    let mut panel = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .rounded(px(8.0))
        .bg(theme.field)
        .px_3()
        .py(px(10.0));
    if full_width {
        panel = panel.w_full();
    } else {
        panel = panel.w(px(400.0)).flex_none();
    }

    let mut head = div().flex().flex_wrap().justify_between().gap_x(px(16.0));
    head = head.child(
        div()
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child(range_label(start, end)),
    );
    if recent {
        head = head.child(
            div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("In progress"),
        );
    }
    panel = panel.child(head);

    match bucket {
        Some(bucket) => {
            let numbers = div()
                .grid()
                .grid_cols(if full_width { 2 } else { 4 })
                .gap(px(10.0))
                .child(number(theme, "Success rate", success_rate(bucket)))
                .child(number(theme, "Avg latency", average_latency(bucket)))
                .child(number(theme, "Fastest", latency(bucket.min_latency_ms)))
                .child(number(theme, "Slowest", latency(bucket.max_latency_ms)));
            panel = panel.child(numbers);
            panel = panel.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.muted_foreground)
                    .child(counts_line(bucket)),
            );
            if let Some(error) = &bucket.last_error {
                panel = panel.child(
                    div()
                        .truncate()
                        .text_size(px(12.0))
                        .text_color(theme.muted_foreground)
                        .child(format!("Last issue {}", error)),
                );
            }
        }
        None => {
            panel = panel.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.muted_foreground)
                    .child("No checks recorded in this period."),
            );
        }
    }
    panel
}

/// One of the numbers of a period.
fn number(theme: &Theme, label: &str, value: String) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(14.0))
                .whitespace_nowrap()
                .text_color(theme.foreground)
                .child(value),
        )
}

/// One square of the history.
fn square(theme: &Theme, tone: Tone, size: f32) -> Div {
    let (background, border, dashed) = match tone {
        Tone::Healthy => (theme.success, theme.hairline, false),
        Tone::Mixed => (theme.success.opacity(0.5), theme.hairline, false),
        Tone::Degraded => (theme.warning.opacity(0.75), theme.hairline, false),
        Tone::Failed => (theme.danger.opacity(0.75), theme.hairline, false),
        Tone::Gap => (theme.muted, theme.muted_foreground.opacity(0.7), true),
        Tone::Empty => (theme.muted.opacity(0.45), theme.hairline, false),
    };
    let mut square = div()
        .flex_none()
        .size(px(size))
        .rounded(px(2.0))
        .border_1()
        .border_color(border)
        .bg(background);
    if dashed {
        square = square.border_dashed();
    }
    square
}

/// The tone of one square of the history.
fn tone_of(bucket: Option<&MonitorBucket>) -> Tone {
    let Some(bucket) = bucket else {
        return Tone::Empty;
    };
    let checks = measured(bucket);
    if checks == 0 {
        return Tone::Gap;
    }
    if bucket.success == checks {
        return Tone::Healthy;
    }
    if bucket.success == 0 {
        return Tone::Failed;
    }
    if bucket.success * 2 >= checks {
        Tone::Mixed
    } else {
        Tone::Degraded
    }
}

/// How many checks were made.
fn measured(bucket: &MonitorBucket) -> u32 {
    bucket.success + bucket.http_errors + bucket.unreachable + bucket.offline
}

/// The share of the checks that passed.
fn success_rate(bucket: &MonitorBucket) -> String {
    let checks = measured(bucket);
    if checks == 0 {
        return "—".to_string();
    }
    format!("{:.1}%", bucket.success as f64 / checks as f64 * 100.0)
}

/// The time a check took on average.
fn average_latency(bucket: &MonitorBucket) -> String {
    if bucket.latency_count == 0 {
        return "—".to_string();
    }
    let average = bucket.latency_total_ms as f64 / bucket.latency_count as f64;
    format!("{:.3} ms", average)
}

/// A measured time.
fn latency(value: Option<u32>) -> String {
    match value {
        Some(value) => format!("{} ms", thousands(value as u64)),
        None => "—".to_string(),
    }
}

/// The counts of one period.
fn counts_line(bucket: &MonitorBucket) -> String {
    let mut parts: Vec<String> = Vec::new();
    if bucket.success > 0 {
        parts.push(format!("Passed {}", thousands(bucket.success as u64)));
    }
    if bucket.http_errors > 0 {
        parts.push(format!(
            "HTTP errors {}",
            thousands(bucket.http_errors as u64)
        ));
    }
    if bucket.unreachable > 0 {
        parts.push(format!(
            "Unreachable {}",
            thousands(bucket.unreachable as u64)
        ));
    }
    if bucket.offline > 0 {
        parts.push(format!(
            "Setup offline {}",
            thousands(bucket.offline as u64)
        ));
    }
    if bucket.skipped > 0 {
        parts.push(format!("Skipped {}", thousands(bucket.skipped as u64)));
    }
    if bucket.check_errors > 0 {
        parts.push(format!(
            "Check errors {}",
            thousands(bucket.check_errors as u64)
        ));
    }
    if bucket.unobserved_ms > 0 {
        parts.push(format!("Monitoring gap {}", missed(bucket.unobserved_ms)));
    }
    parts.join(" · ")
}

/// How long the monitor was not watching.
fn missed(milliseconds: i64) -> String {
    const MINUTE: i64 = 60_000;
    if milliseconds < MINUTE {
        let seconds = (milliseconds as f64 / 1000.0).round() as i64;
        return format!("{} sec", seconds.max(1));
    }
    let minutes = (milliseconds as f64 / MINUTE as f64).round() as i64;
    let hours = minutes / 60;
    if hours > 0 {
        let rest = minutes % 60;
        if rest > 0 {
            format!("{} hr {} min", hours, rest)
        } else {
            format!("{} hr", hours)
        }
    } else {
        format!("{} min", minutes)
    }
}

/// A number with the marks a person reads.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(character);
    }
    out
}

/// The day a moment falls on.
fn day_label(timestamp: i64) -> String {
    let Some(moment) = chrono::DateTime::from_timestamp_millis(timestamp) else {
        return "-".to_string();
    };
    moment
        .with_timezone(&chrono::Local)
        .format("%b %d, %Y")
        .to_string()
        .replace(" 0", " ")
}

/// The period between two moments.
fn range_label(start: i64, end: i64) -> String {
    let first = day_label(start);
    let last = day_label(end - 1);
    if first == last {
        first
    } else {
        format!("{} – {}", first, last)
    }
}

/// The time of day a moment falls on.
fn clock_label(timestamp: i64) -> String {
    let Some(moment) = chrono::DateTime::from_timestamp_millis(timestamp) else {
        return "-".to_string();
    };
    let text = moment
        .with_timezone(&chrono::Local)
        .format("%I:%M:%S %p")
        .to_string();
    text.strip_prefix('0').unwrap_or(&text).to_string()
}

/// The borders of the periods the history is read in.
fn edges(resolution: &str, now: i64) -> Vec<i64> {
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;

    match resolution {
        "hourly" => {
            let step = HOUR;
            let count = 168;
            let local = chrono::DateTime::from_timestamp_millis(now)
                .map(|moment| moment.with_timezone(&chrono::Local))
                .unwrap_or_else(chrono::Local::now);
            let end = now
                - i64::from(local.minute()) * MINUTE
                - i64::from(local.second()) * 1000
                - i64::from(local.timestamp_subsec_millis())
                + step;
            (0..=count)
                .map(|index| end - (count - index) as i64 * step)
                .collect()
        }
        "minutely" => {
            let step = MINUTE;
            let count = 168;
            let local = chrono::DateTime::from_timestamp_millis(now)
                .map(|moment| moment.with_timezone(&chrono::Local))
                .unwrap_or_else(chrono::Local::now);
            let end =
                now - i64::from(local.second()) * 1000 - i64::from(local.timestamp_subsec_millis())
                    + step;
            (0..=count)
                .map(|index| end - (count - index) as i64 * step)
                .collect()
        }
        _ => {
            let start_of_day = |timestamp: i64| -> i64 {
                let local = chrono::DateTime::from_timestamp_millis(timestamp)
                    .map(|moment| moment.with_timezone(&chrono::Local))
                    .unwrap_or_else(chrono::Local::now);
                local
                    .date_naive()
                    .and_hms_opt(0, 0, 0)
                    .and_then(|midnight| midnight.and_local_timezone(chrono::Local).single())
                    .map(|midnight| midnight.timestamp_millis())
                    .unwrap_or(timestamp)
            };
            let last = start_of_day(now);
            let first = start_of_day(now - RETENTION_DAYS * DAY);
            let mut edges = vec![first];
            let mut edge = first;
            while edge <= last {
                edge += DAY;
                edges.push(edge);
            }
            edges
        }
    }
}

/// Reads what the monitor is doing without blocking the UI thread.
fn ask_snapshot(store: &Entity<Store>, cx: &mut App) -> Option<MonitorSnapshot> {
    let (cached, due) = LOCAL.with(|local| {
        let mut local = local.borrow_mut();
        let snap = local.snapshot.as_ref().and_then(|(_, s)| s.clone());
        let stale = local
            .snapshot
            .as_ref()
            .map(|(at, _)| at.elapsed() >= FRESH)
            .unwrap_or(true);
        let due = stale && !local.snapshot_loading;
        if due {
            local.snapshot_loading = true;
        }
        (snap, due)
    });

    if due {
        store.update(cx, |store, cx| {
            store.fetch::<MonitorSnapshot, _>(
                "website_monitor",
                json!({ "action": "get" }),
                |store, answer| {
                    if !answer.config.url.is_empty() && store.page.monitor_url.is_empty() {
                        store.page.monitor_url = answer.config.url.clone();
                    }
                    LOCAL.with(|local| {
                        let mut local = local.borrow_mut();
                        local.snapshot = Some((Instant::now(), Some(answer)));
                        local.snapshot_loading = false;
                    });
                },
                cx,
            );
        });
    }

    cached
}

/// Reads the checks of every setup without blocking the UI thread.
fn ask_history(
    store: &Entity<Store>,
    website: &str,
    edges: &[i64],
    cx: &mut App,
) -> Option<MonitorHistory> {
    if website.is_empty() {
        return None;
    }
    let key = format!(
        "{}|{}|{}|{}",
        website,
        edges.len(),
        edges.first().copied().unwrap_or_default(),
        edges.last().copied().unwrap_or_default()
    );
    let (cached, due) = LOCAL.with(|local| {
        let mut local = local.borrow_mut();
        let val = local.history.as_ref().and_then(|(_, k, h)| {
            if k == &key {
                h.clone()
            } else {
                None
            }
        });
        let stale = local
            .history
            .as_ref()
            .map(|(at, k, _)| k != &key || at.elapsed() >= FRESH)
            .unwrap_or(true);
        let in_flight = local.history_loading.as_deref() == Some(key.as_str());
        let due = stale && !in_flight;
        if due {
            local.history_loading = Some(key.clone());
        }
        (val, due)
    });

    if due {
        let website = website.to_string();
        let edges = edges.to_vec();
        let key_done = key.clone();
        store.update(cx, move |store, cx| {
            store.fetch::<MonitorHistory, _>(
                "website_monitor",
                json!({
                    "action": "history",
                    "history": { "website": website, "edges": edges }
                }),
                move |_store, answer| {
                    LOCAL.with(|local| {
                        let mut local = local.borrow_mut();
                        local.history = Some((Instant::now(), key_done, Some(answer)));
                        local.history_loading = None;
                    });
                },
                cx,
            );
        });
    }

    cached
}

/// The settings the page would send to the monitor.
fn current_config(store: &Entity<Store>, cx: &mut App) -> MonitorConfig {
    let snapshot = LOCAL
        .with(|local| local.borrow().snapshot.clone())
        .and_then(|(_, snapshot)| snapshot);
    let typed = store.read(cx).page.monitor_url.clone();
    let url = if typed.is_empty() {
        snapshot
            .as_ref()
            .map(|snapshot| snapshot.config.url.clone())
            .unwrap_or_default()
    } else {
        typed
    };
    MonitorConfig {
        url,
        interval: snapshot
            .as_ref()
            .map(|snapshot| snapshot.config.interval)
            .unwrap_or(60),
        setup_ids: snapshot
            .as_ref()
            .map(|snapshot| snapshot.config.setup_ids.clone())
            .unwrap_or_default(),
    }
}

/// Runs one command of the monitor asynchronously.
fn ask_command(store: Entity<Store>, action: &str, config: Option<MonitorConfig>, cx: &mut App) {
    let args = match config {
        Some(config) => json!({ "action": action, "config": config }),
        None => json!({ "action": action }),
    };
    store.update(cx, |store, cx| {
        store.fetch::<MonitorSnapshot, _>(
            "website_monitor",
            args,
            |_store, answer| {
                LOCAL.with(|local| {
                    let mut local = local.borrow_mut();
                    local.snapshot = Some((Instant::now(), Some(answer)));
                    local.snapshot_loading = false;
                    local.history = None;
                    local.history_loading = None;
                });
            },
            cx,
        );
    });
}

/// Keeps the state of the monitor fresh.
fn refresh(store: &Entity<Store>, cx: &mut App) {
    let _ = (store, cx);
}
