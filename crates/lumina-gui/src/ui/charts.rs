//! The drawings of the interface: the tunnel gauge, the traffic trace
//! and the mark of the product.

use gpui::canvas;
use gpui::div;
use gpui::point;
use gpui::prelude::*;
use gpui::px;
use gpui::App;
use gpui::Hsla;
use gpui::PathBuilder;
use gpui::Pixels;
use gpui::Window;
use std::f32::consts::TAU;

use crate::theme::Theme;
use crate::ui::icons::Icon;
use crate::ui::kit::icon;

/// Turns a colour of the theme into the colour the renderer takes.
fn hsla(color: gpui::Rgba) -> Hsla {
    color.into()
}

/// The circle of the mark: the ring, the open side and the core.
pub fn lumina_mark(theme: &Theme, size: f32) -> impl IntoElement {
    let foreground = theme.foreground;
    div().flex_none().size(px(size)).child(canvas(
        move |bounds, _window, _cx| bounds,
        move |bounds, _state, window, _cx| {
            let scale = bounds.size.width.as_f32() / 32.0;
            let center = point(
                px(bounds.origin.x.as_f32() + bounds.size.width.as_f32() / 2.0),
                px(bounds.origin.y.as_f32() + bounds.size.height.as_f32() / 2.0),
            );

            let ring = circle_points(center, 12.5 * scale, 96);
            let mut ring_path = PathBuilder::stroke(px(1.25 * scale));
            ring_path.add_polygon(&ring, true);
            if let Ok(path) = ring_path.build() {
                window.paint_path(path, hsla(foreground.opacity(0.28)));
            }

            let mut arc = Vec::new();
            for step in 0..=48 {
                let angle = -TAU / 4.0 + TAU / 2.0 * (step as f32 / 48.0);
                arc.push(point(
                    px(center.x.as_f32() + 12.5 * scale * angle.cos()),
                    px(center.y.as_f32() + 12.5 * scale * angle.sin()),
                ));
            }
            let mut arc_path = PathBuilder::stroke(px(1.6 * scale));
            arc_path.add_polygon(&arc, false);
            if let Ok(path) = arc_path.build() {
                window.paint_path(path, hsla(foreground.opacity(0.85)));
            }

            let core = circle_points(center, 4.0 * scale, 48);
            let mut core_path = PathBuilder::fill();
            core_path.add_polygon(&core, true);
            if let Ok(path) = core_path.build() {
                window.paint_path(path, hsla(foreground));
            }
        },
    ))
}

/// The points of a circle.
fn circle_points(
    center: gpui::Point<Pixels>,
    radius: f32,
    steps: usize,
) -> Vec<gpui::Point<Pixels>> {
    (0..steps)
        .map(|step| {
            let angle = TAU * (step as f32) / (steps as f32);
            point(
                px(center.x.as_f32() + radius * angle.cos()),
                px(center.y.as_f32() + radius * angle.sin()),
            )
        })
        .collect()
}

/// The tunnel gauge: the one control that opens or closes the tunnel.
pub fn tunnel_gauge(
    theme: &Theme,
    status: &str,
    size: f32,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let arc_color = theme.status_color(status);
    let hairline_strong = theme.hairline_strong;
    let hairline = theme.hairline;
    let connected = status == "connected";
    let error = status == "error";

    let (disc_background, disc_border, power_color) = if connected {
        (
            theme.success_soft,
            theme.success.opacity(0.45),
            theme.success,
        )
    } else if error {
        (theme.danger_soft, theme.danger.opacity(0.45), theme.danger)
    } else if status == "connecting" || status == "disconnecting" {
        (
            theme.warning_soft,
            theme.warning.opacity(0.45),
            theme.warning,
        )
    } else {
        (theme.card, theme.hairline, theme.muted_foreground)
    };

    let disc = 136.0;
    let offset = (size - disc) / 2.0;

    div()
        .id(crate::ui::kit::next_id())
        .flex_none()
        .relative()
        .size(px(size))
        .cursor_pointer()
        .child(
            canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _state, window, _cx| {
                    let scale = bounds.size.width.as_f32() / 200.0;
                    let side = bounds.size.width.as_f32().min(bounds.size.height.as_f32());
                    let center = point(
                        px(bounds.origin.x.as_f32() + bounds.size.width.as_f32() / 2.0),
                        px(bounds.origin.y.as_f32() + bounds.size.height.as_f32() / 2.0),
                    );
                    let _ = side;

                    // The engraved tick ring.
                    let ticks = circle_points(center, 93.0 * scale, 240);
                    let mut tick_path = PathBuilder::stroke(px(2.0 * scale))
                        .dash_array(&[px(0.5 * scale), px(8.25 * scale)]);
                    tick_path.add_polygon(&ticks, true);
                    if let Ok(path) = tick_path.build() {
                        window.paint_path(path, hsla(hairline_strong.opacity(0.7)));
                    }

                    // The state arc.
                    let arc = circle_points(center, 78.0 * scale, 160);
                    let mut arc_path =
                        PathBuilder::stroke(px(if connected { 3.0 } else { 2.0 } * scale));
                    arc_path.add_polygon(&arc, true);
                    if let Ok(path) = arc_path.build() {
                        window.paint_path(path, hsla(arc_color));
                    }

                    // The inner bevel.
                    let bevel = circle_points(center, 64.0 * scale, 128);
                    let mut bevel_path = PathBuilder::stroke(px(1.0 * scale));
                    bevel_path.add_polygon(&bevel, true);
                    if let Ok(path) = bevel_path.build() {
                        window.paint_path(path, hsla(hairline));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size(px(size)),
        )
        .child(
            div()
                .absolute()
                .top(px(offset))
                .left(px(offset))
                .size(px(disc))
                .rounded_full()
                .border_1()
                .border_color(disc_border)
                .bg(disc_background)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::Power, 32.0, power_color)),
        )
        .on_click(on_click)
}

/// The live traffic trace of the last samples.
pub fn throughput_chart(theme: &Theme, down: &[f64], up: &[f64], height: f32) -> impl IntoElement {
    let down_series = down.to_vec();
    let up_series = up.to_vec();
    let hairline = theme.hairline;
    let primary = theme.primary_strong;
    let muted = theme.muted_foreground;

    div().flex_none().w_full().h(px(height)).child(canvas(
        move |bounds, _window, _cx| bounds,
        move |bounds, _state, window, _cx| {
            let width = bounds.size.width.as_f32();
            let chart_height = bounds.size.height.as_f32();
            if width <= 0.0 || chart_height <= 0.0 {
                return;
            }
            let left = bounds.origin.x.as_f32();
            let top = bounds.origin.y.as_f32();

            // The grid.
            for ratio in [0.25, 0.5, 0.75] {
                let y = top + chart_height * ratio;
                let mut line = PathBuilder::stroke(px(1.0));
                line.move_to(point(px(left), px(y)));
                line.line_to(point(px(left + width), px(y)));
                if let Ok(path) = line.build() {
                    window.paint_path(path, hsla(hairline));
                }
            }

            let mut down_series = down_series;
            if down_series.len() < 2 {
                let v = down_series.first().copied().unwrap_or(0.0);
                down_series = vec![v, v];
            }
            let mut up_series = up_series;
            if up_series.len() < 2 {
                let v = up_series.first().copied().unwrap_or(0.0);
                up_series = vec![v, v];
            }

            let peak = down_series
                .iter()
                .chain(up_series.iter())
                .copied()
                .fold(1024.0_f64, f64::max);

            let points = |series: &[f64]| -> Vec<gpui::Point<Pixels>> {
                let step = if series.len() > 1 {
                    width / (series.len() - 1) as f32
                } else {
                    width
                };
                series
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        let x = left + step * index as f32;
                        let ratio = (value / peak).clamp(0.0, 1.0) as f32;
                        let y = top + chart_height - ratio * (chart_height - 4.0) - 2.0;
                        point(px(x), px(y))
                    })
                    .collect()
            };

            let paint_trace = |pts: &[gpui::Point<Pixels>], width_px: f32, color: gpui::Rgba, dashed: bool, window: &mut gpui::Window| {
                if pts.len() < 2 {
                    return;
                }
                let mut builder = PathBuilder::stroke(px(width_px));
                if dashed {
                    builder = builder.dash_array(&[px(3.0), px(3.0)]);
                }
                builder.move_to(pts[0]);
                for &pt in &pts[1..] {
                    builder.line_to(pt);
                }
                if let Ok(path) = builder.build() {
                    window.paint_path(path, hsla(color));
                }
            };

            let down_points = points(&down_series);
            let up_points = points(&up_series);

            if down_points.len() > 1 {
                // The area under the trace.
                let mut area = down_points.clone();
                area.push(point(px(left + width), px(top + chart_height)));
                area.push(point(px(left), px(top + chart_height)));
                let mut area_path = PathBuilder::fill();
                area_path.add_polygon(&area, true);
                if let Ok(path) = area_path.build() {
                    window.paint_path(path, hsla(primary.opacity(0.1)));
                }
                paint_trace(&down_points, 2.0, primary, false, window);
            }

            if up_points.len() > 1 {
                paint_trace(&up_points, 1.25, muted, true, window);
            }
        },
    )
    .size_full())
}
