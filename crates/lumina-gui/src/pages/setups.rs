//! Interactive node-graph editor for proxy setups, groups, routers,
//! multi-hop chains, DNS, balancers, and frames.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{
    canvas, div, point, prelude::*, px, App, ClipboardItem, Context, Div, Entity, Hsla,
    PathBuilder, Window,
};
use lumina_core::graph::{
    BalancerStrategy, GraphBranch, GraphEdge, GraphEdgeKind, GraphNode, GraphNodeData,
    GraphRouteRule, RoutingGraph, SubscriptionSelectionMode,
};
use lumina_core::models::{
    ConnectionStatus, GroupKind, GroupView, Profile, RegionPreset, RuleMatchType, Setup, SetupView,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::app::format::{display_name, format_speed, protocol_label};
use crate::app::store::{Store, ToastKind};
use crate::pages::setups_inspector::{render_config_modal, render_inspector};
use crate::theme::{Theme, FONT_MONO, RADIUS_LG, RADIUS_MD, RADIUS_SM, RADIUS_XL};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    badge, button, button_with_icon, empty_state, icon, icon_button, next_id, BadgeVariant,
    ButtonSize, ButtonVariant,
};

const CARD_W: f32 = 232.0;
const HEAD_H: f32 = 52.0;
const ROW_H: f32 = 28.0;
const GRID_STEP: f32 = 20.0;
const SNAP_GRID: f64 = 16.0;

#[derive(Clone, Debug)]
enum DragAction {
    None,
    Pan {
        start_mx: f32,
        start_my: f32,
        orig_pan_x: f32,
        orig_pan_y: f32,
    },
    Node {
        id: String,
        start_mx: f32,
        start_my: f32,
        orig_wx: f64,
        orig_wy: f64,
        moved: bool,
    },
    ResizeFrame {
        id: String,
        start_mx: f32,
        start_my: f32,
        orig_w: f64,
        orig_h: f64,
    },
    Wire {
        from_node: String,
        from_handle: String,
        from_is_out: bool,
        is_member: bool,
        cur_wx: f32,
        cur_wy: f32,
        is_drag: bool,
    },
}

impl Default for DragAction {
    fn default() -> Self {
        Self::None
    }
}

struct CanvasLocal {
    pan_x: f32,
    pan_y: f32,
    zoom: f32,
    initialized_fit: bool,
    viewport: (f32, f32, f32, f32),
    selected_node_id: Option<String>,
    selected_edge_id: Option<String>,
    drag: DragAction,
    preview_pos: Option<(String, f64, f64)>,
    preview_size: Option<(String, f64, f64)>,
    hover_socket: Option<(String, String)>,
    history_past: Vec<RoutingGraph>,
    history_future: Vec<RoutingGraph>,
    live_overlay: bool,
    show_minimap: bool,
    open_menu: Option<String>,
    context_screen: (f32, f32),
    context_world: (f64, f64),
    confirm_reset: bool,
}

impl Default for CanvasLocal {
    fn default() -> Self {
        Self {
            pan_x: 48.0,
            pan_y: 48.0,
            zoom: 1.0,
            initialized_fit: false,
            viewport: (264.0, 128.0, 960.0, 580.0),
            selected_node_id: None,
            selected_edge_id: None,
            drag: DragAction::None,
            preview_pos: None,
            preview_size: None,
            hover_socket: None,
            history_past: Vec::new(),
            history_future: Vec::new(),
            live_overlay: true,
            show_minimap: true,
            open_menu: None,
            context_screen: (120.0, 120.0),
            context_world: (120.0, 120.0),
            confirm_reset: false,
        }
    }
}

thread_local! {
    static CANVAS: RefCell<CanvasLocal> = RefCell::new(CanvasLocal::default());
}

/// Persists graph to daemon and records Undo history.
fn commit_graph(store: &mut Store, graph: RoutingGraph, apply: bool, cx: &mut Context<Store>) {
    if let Some(prev) = store.bootstrap.as_ref().map(|b| b.graph.clone()) {
        CANVAS.with(|c| {
            let mut c = c.borrow_mut();
            c.history_past.push(prev);
            if c.history_past.len() > 40 {
                c.history_past.remove(0);
            }
            c.history_future.clear();
        });
    }
    save_graph_raw(store, graph, apply, cx);
}

fn save_graph_raw(store: &mut Store, graph: RoutingGraph, apply: bool, cx: &mut Context<Store>) {
    let value = serde_json::to_value(&graph).unwrap_or(Value::Null);
    if let Some(bs) = &mut store.bootstrap {
        bs.graph = graph;
    }
    store.command::<Value>("save_graph", json!({ "graph": value, "apply": apply }), cx);
}

/// Draws the interactive Setups graph page.
pub fn render(store: &Entity<Store>, theme: &Theme, _window: &mut Window, cx: &mut App) -> Div {
    let bootstrap = store.read(cx).bootstrap.clone();
    let traffic = store.read(cx).traffic.clone();
    let graph = bootstrap
        .as_ref()
        .map(|s| s.graph.clone())
        .unwrap_or_default();
    let setups = bootstrap
        .as_ref()
        .map(|s| s.setups.clone())
        .unwrap_or_default();
    let profiles = bootstrap
        .as_ref()
        .map(|s| s.profiles.clone())
        .unwrap_or_default();
    let groups = bootstrap
        .as_ref()
        .map(|s| s.groups.clone())
        .unwrap_or_default();
    let warp_ready = bootstrap
        .as_ref()
        .map(|s| s.settings.warp_config.is_some())
        .unwrap_or(false);

    let shapes: HashMap<String, Shape> = graph
        .nodes
        .iter()
        .map(|n| (n.id.clone(), shape_of(n, &setups, &profiles, &groups, warp_ready)))
        .collect();

    // Auto-fit once when first visiting or when viewport has never been framed.
    CANVAS.with(|c| {
        let mut c = c.borrow_mut();
        if !c.initialized_fit && !graph.nodes.is_empty() {
            let vp_w = c.viewport.2.max(640.0);
            let vp_h = c.viewport.3.max(420.0);
            fit_bounds(&graph, &shapes, vp_w, vp_h, &mut c);
            c.initialized_fit = true;
        }
    });

    let (
        pan_x,
        pan_y,
        zoom,
        selected_node_id,
        selected_edge_id,
        drag_state,
        preview_pos,
        preview_size,
        hover_socket,
        can_undo,
        can_redo,
        live_overlay,
        show_minimap,
        open_menu,
        context_screen,
        context_world,
        confirm_reset,
    ) = CANVAS.with(|c| {
        let c = c.borrow();
        (
            c.pan_x,
            c.pan_y,
            c.zoom,
            c.selected_node_id.clone(),
            c.selected_edge_id.clone(),
            c.drag.clone(),
            c.preview_pos.clone(),
            c.preview_size.clone(),
            c.hover_socket.clone(),
            !c.history_past.is_empty(),
            !c.history_future.is_empty(),
            c.live_overlay,
            c.show_minimap,
            c.open_menu.clone(),
            c.context_screen,
            c.context_world,
            c.confirm_reset,
        )
    });

    let collapsed_frames: HashSet<String> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.data {
            GraphNodeData::Frame { collapsed: true, .. } => Some(n.id.clone()),
            _ => None,
        })
        .collect();

    // Effective world positions (respecting parent frame + active drag preview).
    let raw_by_id: HashMap<String, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.clone(), n)).collect();
    let mut world_places: HashMap<String, (f32, f32)> = HashMap::new();
    for node in &graph.nodes {
        let (wx, wy) = effective_world_pos(node, &raw_by_id, preview_pos.as_ref());
        world_places.insert(node.id.clone(), (wx as f32, wy as f32));
    }

    // Frame sizes (respecting resize drag preview).
    let mut frame_sizes: HashMap<String, (f32, f32)> = HashMap::new();
    for node in &graph.nodes {
        if let GraphNodeData::Frame { collapsed, .. } = &node.data {
            let (mut fw, mut fh) = (
                node.width.unwrap_or(560.0) as f32,
                node.height.unwrap_or(320.0) as f32,
            );
            if let Some((pid, pw, ph)) = &preview_size {
                if pid == &node.id {
                    fw = *pw as f32;
                    fh = *ph as f32;
                }
            }
            if *collapsed {
                fw = 250.0;
                fh = 48.0;
            }
            frame_sizes.insert(node.id.clone(), (fw, fh));
        }
    }

    let hidden_nodes: HashSet<String> = graph
        .nodes
        .iter()
        .filter(|n| {
            n.parent_id
                .as_ref()
                .map(|pid| collapsed_frames.contains(pid))
                .unwrap_or(false)
        })
        .map(|n| n.id.clone())
        .collect();

    let problems = check_graph(&graph, &setups, &profiles, &groups);
    let errors = problems.iter().filter(|p| p.severity == "error").count();
    let warnings = problems.len() - errors;
    let problem_nodes: HashMap<String, bool> = {
        let mut map = HashMap::new();
        for p in &problems {
            if let Some(nid) = &p.node_id {
                let e = map.entry(nid.clone()).or_insert(false);
                if p.severity == "error" {
                    *e = true;
                }
            }
        }
        map
    };

    let live = if live_overlay {
        live_nodes(&graph, &setups)
    } else {
        HashSet::new()
    };
    let wiring = wiring_of(&graph);

    // Top toolbar
    let (mark, word, tone) = if errors > 0 {
        (Icon::AlertCircle, format!("{errors} error(s)"), theme.danger)
    } else if warnings > 0 {
        (
            Icon::AlertCircle,
            format!("{warnings} warning(s)"),
            theme.warning,
        )
    } else {
        (Icon::ShieldCheck, "Graph valid".to_string(), theme.success)
    };

    let mut tools = div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .border_b_1()
        .border_color(theme.hairline)
        .bg(theme.canvas);

    let s_prob = store.clone();
    tools = tools.child(
        div()
            .id("graph-problems-btn")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .h(px(32.0))
            .px_3()
            .rounded(px(RADIUS_MD))
            .bg(theme.panel)
            .border_1()
            .border_color(theme.hairline)
            .cursor_pointer()
            .hover(|s| s.border_color(theme.hairline_strong))
            .child(icon(mark, 14.0, tone))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(word),
            )
            .on_click(move |_, _, cx| {
                toggle_menu("problems");
                s_prob.update(cx, |_, cx| cx.notify());
            }),
    );

    let s_add = store.clone();
    tools = tools.child(split_button(
        theme,
        Icon::Plus,
        "Add node",
        Icon::ChevronDown,
        move |_, _, cx| {
            toggle_menu("add");
            s_add.update(cx, |_, cx| cx.notify());
        },
    ));

    let s_tpl = store.clone();
    tools = tools.child(split_button(
        theme,
        Icon::Workflow,
        "Templates",
        Icon::ChevronDown,
        move |_, _, cx| {
            toggle_menu("templates");
            s_tpl.update(cx, |_, cx| cx.notify());
        },
    ));

    let s_more = store.clone();
    tools = tools.child(split_button(
        theme,
        Icon::MoreHorizontal,
        "More",
        Icon::ChevronDown,
        move |_, _, cx| {
            toggle_menu("more");
            s_more.update(cx, |_, cx| cx.notify());
        },
    ));

    let running_count = setups
        .iter()
        .filter(|s| s.status == ConnectionStatus::Connected)
        .count();
    let s_apply = store.clone();
    let g_apply = graph.clone();

    tools = tools
        .child(div().flex_1())
        .when(live_overlay && traffic.down_speed + traffic.up_speed > 0, |row| {
            row.child(badge(
                theme,
                BadgeVariant::Success,
                format!(
                    "Live ↓ {} · ↑ {}",
                    format_speed(traffic.down_speed as f64),
                    format_speed(traffic.up_speed as f64)
                ),
            ))
        })
        .child(badge(
            theme,
            if running_count > 0 {
                BadgeVariant::Success
            } else {
                BadgeVariant::Neutral
            },
            format!("{running_count}/{} setups active", setups.len()),
        ))
        .child(button_with_icon(
            theme,
            ButtonVariant::Default,
            ButtonSize::Small,
            Some(Icon::Check),
            "Apply & Save",
            move |_, _, cx| {
                let g = g_apply.clone();
                s_apply.update(cx, |s, cx| {
                    save_graph_raw(s, g, true, cx);
                    s.toast_auto("Graph saved & applied".to_string(), ToastKind::Success, cx);
                });
            },
        ));

    // Socket world centers for both wire drawing and mouse drop hit-testing
    let socket_positions = compute_socket_world_centers(&graph, &shapes, &world_places, &hidden_nodes);

    // Canvas viewport layers
    let dots = dot_field(theme, pan_x, pan_y, zoom);
    let edge_layer = wires_layer(
        theme,
        &graph,
        &socket_positions,
        &hidden_nodes,
        &live,
        selected_edge_id.as_deref(),
        &drag_state,
        pan_x,
        pan_y,
        zoom,
    );

    // Interactive viewport handlers (wheel zoom, pan drag, wire drop, edge pick, context menu)
    let g_down = graph.clone();
    let sp_down = socket_positions.clone();
    let hid_vp = hidden_nodes.clone();
    let g_move = graph.clone();
    let sp_move = socket_positions.clone();
    let g_up = graph.clone();
    let sp_up = socket_positions.clone();
    let raw_by_id_owned: HashMap<String, GraphNode> =
        graph.nodes.iter().map(|n| (n.id.clone(), n.clone())).collect();
    let frame_sizes_vp = frame_sizes.clone();
    let s_wheel = store.clone();
    let s_mdown = store.clone();
    let s_rdown = store.clone();
    let s_mmove = store.clone();
    let s_mup = store.clone();
    let s_key = store.clone();
    let g_key = graph.clone();

    let mut stage = div()
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .bg(theme.canvas)
        .child(dots)
        .child(edge_layer)
        .id("setup-canvas-viewport")
        .on_scroll(move |event, _, cx| {
            let (vp_x, vp_y, _, _) = CANVAS.with(|c| c.borrow().viewport);
            let lx = f32::from(event.position.x) - vp_x;
            let ly = f32::from(event.position.y) - vp_y;
            let dy = match event.delta {
                gpui::ScrollDelta::Lines(p) => p.y,
                gpui::ScrollDelta::Pixels(p) => f32::from(p.y) / 48.0,
            };
            if dy.abs() < 0.001 {
                return;
            }
            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                let old_z = c.zoom;
                let factor = (1.0 + dy * 0.12).clamp(0.75, 1.35);
                let new_z = (old_z * factor).clamp(0.45, 1.6);
                c.pan_x = lx - (lx - c.pan_x) * (new_z / old_z);
                c.pan_y = ly - (ly - c.pan_y) * (new_z / old_z);
                c.zoom = new_z;
            });
            s_wheel.update(cx, |_, cx| cx.notify());
        })
        .on_mouse_down(gpui::MouseButton::Right, move |event, _, cx| {
            let (vp_x, vp_y, pan_x, pan_y, zoom) = CANVAS.with(|c| {
                let c = c.borrow();
                (c.viewport.0, c.viewport.1, c.pan_x, c.pan_y, c.zoom)
            });
            let lx = f32::from(event.position.x) - vp_x;
            let ly = f32::from(event.position.y) - vp_y;
            let wx = ((lx - pan_x) / zoom) as f64;
            let wy = ((ly - pan_y) / zoom) as f64;
            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                c.open_menu = Some("context".to_string());
                c.context_screen = (lx, ly);
                c.context_world = (snap(wx), snap(wy));
            });
            s_rdown.update(cx, |_, cx| cx.notify());
        })
        .on_mouse_down(gpui::MouseButton::Left, move |event, _, cx| {
            let mx = f32::from(event.position.x);
            let my = f32::from(event.position.y);
            let (vp_x, vp_y, pan_x, pan_y, zoom) = CANVAS.with(|c| {
                let c = c.borrow();
                (c.viewport.0, c.viewport.1, c.pan_x, c.pan_y, c.zoom)
            });
            let wx = (mx - vp_x - pan_x) / zoom;
            let wy = (my - vp_y - pan_y) / zoom;

            // Check if clicking near an edge Bezier curve.
            let hit_edge = hit_test_edge(&g_down, &sp_down, &hid_vp, wx, wy, 12.0 / zoom);
            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                c.open_menu = None;
                c.confirm_reset = false;
                if let Some(eid) = hit_edge {
                    c.selected_edge_id = Some(eid);
                    c.selected_node_id = None;
                    c.drag = DragAction::None;
                } else {
                    c.selected_edge_id = None;
                    c.drag = DragAction::Pan {
                        start_mx: mx,
                        start_my: my,
                        orig_pan_x: pan_x,
                        orig_pan_y: pan_y,
                    };
                }
            });
            s_mdown.update(cx, |_, cx| cx.notify());
        })
        .on_mouse_move(move |event, _, cx| {
            let mx = f32::from(event.position.x);
            let my = f32::from(event.position.y);
            let changed = CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                let (vp_x, vp_y, _, _) = c.viewport;
                let zoom = c.zoom;
                let pan_x = c.pan_x;
                let pan_y = c.pan_y;
                match c.drag.clone() {
                    DragAction::None => false,
                    DragAction::Pan {
                        start_mx,
                        start_my,
                        orig_pan_x,
                        orig_pan_y,
                    } => {
                        c.pan_x = orig_pan_x + (mx - start_mx);
                        c.pan_y = orig_pan_y + (my - start_my);
                        true
                    }
                    DragAction::Node {
                        id,
                        start_mx,
                        start_my,
                        orig_wx,
                        orig_wy,
                        ..
                    } => {
                        let dx = (mx - start_mx) as f64 / zoom as f64;
                        let dy = (my - start_my) as f64 / zoom as f64;
                        let moved = (mx - start_mx).hypot(my - start_my) > 3.0;
                        c.preview_pos = Some((id.clone(), orig_wx + dx, orig_wy + dy));
                        c.drag = DragAction::Node {
                            id,
                            start_mx,
                            start_my,
                            orig_wx,
                            orig_wy,
                            moved,
                        };
                        true
                    }
                    DragAction::ResizeFrame {
                        id,
                        start_mx,
                        start_my,
                        orig_w,
                        orig_h,
                    } => {
                        let dw = (mx - start_mx) as f64 / zoom as f64;
                        let dh = (my - start_my) as f64 / zoom as f64;
                        c.preview_size =
                            Some((id, (orig_w + dw).max(320.0), (orig_h + dh).max(200.0)));
                        true
                    }
                    DragAction::Wire {
                        from_node,
                        from_handle,
                        from_is_out,
                        is_member,
                        ..
                    } => {
                        let wx = (mx - vp_x - pan_x) / zoom;
                        let wy = (my - vp_y - pan_y) / zoom;
                        c.drag = DragAction::Wire {
                            from_node: from_node.clone(),
                            from_handle: from_handle.clone(),
                            from_is_out,
                            is_member,
                            cur_wx: wx,
                            cur_wy: wy,
                            is_drag: true,
                        };
                        c.hover_socket = find_snap_socket(
                            &g_move,
                            &sp_move,
                            &from_node,
                            &from_handle,
                            from_is_out,
                            wx,
                            wy,
                            28.0 / zoom,
                        );
                        true
                    }
                }
            });
            if changed {
                s_mmove.update(cx, |_, cx| cx.notify());
            }
        })
        .on_mouse_up(gpui::MouseButton::Left, move |event, _, cx| {
            let mx = f32::from(event.position.x);
            let my = f32::from(event.position.y);
            let action = CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                let act = std::mem::take(&mut c.drag);
                act
            });

            match action {
                DragAction::None | DragAction::Pan { .. } => {}
                DragAction::Node { id, moved, .. } => {
                    let preview = CANVAS.with(|c| c.borrow_mut().preview_pos.take());
                    if !moved {
                        CANVAS.with(|c| {
                            let mut c = c.borrow_mut();
                            c.selected_node_id = Some(id);
                            c.selected_edge_id = None;
                        });
                        s_mup.update(cx, |_, cx| cx.notify());
                        return;
                    }
                    if let Some((pid, wx, wy)) = preview {
                        if pid == id {
                            let snapped_x = snap(wx);
                            let snapped_y = snap(wy);
                            let mut next = g_up.clone();
                            let is_frame = raw_by_id_owned
                                .get(&id)
                                .map(|n| matches!(n.data, GraphNodeData::Frame { .. }))
                                .unwrap_or(false);
                            let enclosing_frame = if !is_frame {
                                find_enclosing_frame(
                                    &next,
                                    &frame_sizes_vp,
                                    snapped_x + (CARD_W as f64 * 0.5),
                                    snapped_y + 40.0,
                                )
                            } else {
                                None
                            };

                            if let Some(node) = next.nodes.iter_mut().find(|n| n.id == id) {
                                if let Some((fid, fx, fy)) = enclosing_frame {
                                    node.parent_id = Some(fid);
                                    node.x = snap(snapped_x - fx);
                                    node.y = snap(snapped_y - fy);
                                } else {
                                    node.parent_id = None;
                                    node.x = snapped_x;
                                    node.y = snapped_y;
                                }
                            }
                            s_mup.update(cx, |s, cx| commit_graph(s, next, false, cx));
                            return;
                        }
                    }
                }
                DragAction::ResizeFrame { id, .. } => {
                    let size = CANVAS.with(|c| c.borrow_mut().preview_size.take());
                    if let Some((sid, w, h)) = size {
                        if sid == id {
                            let mut next = g_up.clone();
                            if let Some(node) = next.nodes.iter_mut().find(|n| n.id == id) {
                                node.width = Some(snap(w).max(320.0));
                                node.height = Some(snap(h).max(200.0));
                            }
                            s_mup.update(cx, |s, cx| commit_graph(s, next, false, cx));
                            return;
                        }
                    }
                }
                DragAction::Wire {
                    from_node,
                    from_handle,
                    from_is_out,
                    is_drag,
                    ..
                } => {
                    let (vp_x, vp_y, pan_x, pan_y, zoom) = CANVAS.with(|c| {
                        let c = c.borrow();
                        (c.viewport.0, c.viewport.1, c.pan_x, c.pan_y, c.zoom)
                    });
                    let wx = (mx - vp_x - pan_x) / zoom;
                    let wy = (my - vp_y - pan_y) / zoom;
                    let snap_target = find_snap_socket(
                        &g_up,
                        &sp_up,
                        &from_node,
                        &from_handle,
                        from_is_out,
                        wx,
                        wy,
                        28.0 / zoom,
                    );
                    if let Some((to_node, to_handle)) = snap_target {
                        CANVAS.with(|c| c.borrow_mut().hover_socket = None);
                        let (src, src_h, dst, dst_h) = if from_is_out {
                            (from_node, from_handle, to_node, to_handle)
                        } else {
                            (to_node, to_handle, from_node, from_handle)
                        };
                        let kind = if src_h == "pool" || dst_h == "members" {
                            GraphEdgeKind::Member
                        } else {
                            GraphEdgeKind::Traffic
                        };
                        let mut next = g_up.clone();
                        next.edges.push(GraphEdge {
                            id: unique_id("e"),
                            source: src,
                            source_handle: src_h,
                            target: dst,
                            target_handle: dst_h,
                            kind,
                        });
                        s_mup.update(cx, |s, cx| commit_graph(s, next, false, cx));
                        return;
                    } else if !is_drag {
                        // Keep pending wire if user clicked a socket without dragging.
                        CANVAS.with(|c| {
                            c.borrow_mut().drag = DragAction::Wire {
                                from_node,
                                from_handle,
                                from_is_out,
                                is_member: false,
                                cur_wx: wx,
                                cur_wy: wy,
                                is_drag: false,
                            };
                        });
                        return;
                    }
                    CANVAS.with(|c| c.borrow_mut().hover_socket = None);
                    s_mup.update(cx, |_, cx| cx.notify());
                }
            }
        })
        .on_key_down(move |event, _, cx| {
            let key = event.keystroke.key.as_str();
            let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
            if ctrl && (key == "z" || key == "Z") {
                if event.keystroke.modifiers.shift {
                    redo_graph(&s_key, cx);
                } else {
                    undo_graph(&s_key, cx);
                }
                return;
            }
            if ctrl && (key == "y" || key == "Y") {
                redo_graph(&s_key, cx);
                return;
            }
            if key == "delete" || key == "backspace" {
                let (sel_edge, sel_node) = CANVAS.with(|c| {
                    let c = c.borrow();
                    (c.selected_edge_id.clone(), c.selected_node_id.clone())
                });
                if let Some(eid) = sel_edge {
                    let mut next = g_key.clone();
                    next.edges.retain(|e| e.id != eid);
                    CANVAS.with(|c| c.borrow_mut().selected_edge_id = None);
                    s_key.update(cx, |s, cx| commit_graph(s, next, false, cx));
                } else if let Some(nid) = sel_node {
                    let is_setup = g_key
                        .nodes
                        .iter()
                        .find(|n| n.id == nid)
                        .map(|n| matches!(n.data, GraphNodeData::Setup { .. }))
                        .unwrap_or(false);
                    if !is_setup {
                        let mut next = g_key.clone();
                        next.nodes.retain(|n| n.id != nid);
                        next.edges.retain(|e| e.source != nid && e.target != nid);
                        CANVAS.with(|c| c.borrow_mut().selected_node_id = None);
                        s_key.update(cx, |s, cx| commit_graph(s, next, false, cx));
                    }
                }
            }
        });

    // Empty state CTA when canvas has no nodes
    if graph.nodes.is_empty() {
        let s_pop = store.clone();
        stage = stage.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .rounded(px(RADIUS_XL))
                        .border_1()
                        .border_color(theme.hairline)
                        .bg(theme.card)
                        .p_6()
                        .child(empty_state(
                            theme,
                            "No routing nodes on canvas yet",
                            "Load your existing setups onto the canvas or pick a starter template.",
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(button_with_icon(
                                    theme,
                                    ButtonVariant::Default,
                                    ButtonSize::Small,
                                    Some(Icon::Workflow),
                                    "Load setups onto canvas",
                                    move |_, _, cx| {
                                        s_pop.update(cx, |s, cx| populate_missing_setups(s, cx));
                                    },
                                )),
                        ),
                ),
        );
    }

    // Layer 1: Frames (rendered behind cards)
    for node in &graph.nodes {
        let GraphNodeData::Frame {
            label,
            note,
            tone,
            collapsed,
        } = &node.data
        else {
            continue;
        };
        let (wx, wy) = world_places.get(&node.id).copied().unwrap_or((node.x as f32, node.y as f32));
        let (fw, fh) = frame_sizes.get(&node.id).copied().unwrap_or((560.0, 320.0));
        let selected = selected_node_id.as_deref() == Some(node.id.as_str());
        let child_count = graph
            .nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(node.id.as_str()))
            .count();

        let sx = wx * zoom + pan_x;
        let sy = wy * zoom + pan_y;
        let sw = fw * zoom;
        let sh = fh * zoom;

        let border = if selected {
            theme.primary_strong
        } else {
            match tone.as_deref() {
                Some("primary") => theme.primary.opacity(0.65),
                Some("success") => theme.success.opacity(0.65),
                Some("warning") => theme.warning.opacity(0.65),
                _ => theme.hairline_strong,
            }
        };
        let fill = match tone.as_deref() {
            Some("primary") => theme.primary_soft.opacity(0.18),
            Some("success") => theme.success_soft.opacity(0.18),
            Some("warning") => theme.warning_soft.opacity(0.18),
            _ => theme.panel.opacity(0.45),
        };

        let nid_drag = node.id.clone();
        let ox = node.x;
        let oy = node.y;
        let s_fdrag = store.clone();

        let nid_col = node.id.clone();
        let g_col = graph.clone();
        let s_col = store.clone();

        let nid_res = node.id.clone();
        let s_res = store.clone();

        let mut frame_el = div()
            .absolute()
            .left(px(sx))
            .top(px(sy))
            .w(px(sw))
            .h(px(sh))
            .rounded(px(RADIUS_XL))
            .border_1()
            .border_color(border)
            .bg(fill)
            .flex()
            .flex_col()
            .justify_between()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px(px(12.0 * zoom.clamp(0.75, 1.15)))
                    .py(px(8.0 * zoom.clamp(0.75, 1.15)))
                    .border_b_1()
                    .border_color(border.opacity(0.5))
                    .cursor_grab()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.5 * zoom.clamp(0.8, 1.2)))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child(label.clone()),
                            )
                            .when_some(note.clone(), |d, n| {
                                d.child(
                                    div()
                                        .truncate()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.5 * zoom.clamp(0.8, 1.15)))
                                        .text_color(theme.muted_foreground)
                                        .child(n),
                                )
                            })
                            .child(badge(
                                theme,
                                BadgeVariant::Neutral,
                                format!("{child_count}"),
                            )),
                    )
                    .child(icon_button(
                        theme,
                        ButtonVariant::Ghost,
                        ButtonSize::IconSmall,
                        if *collapsed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        move |_, _, cx| {
                            cx.stop_propagation();
                            let mut next = g_col.clone();
                            if let Some(f) = next.nodes.iter_mut().find(|n| n.id == nid_col) {
                                if let GraphNodeData::Frame { collapsed, .. } = &mut f.data {
                                    *collapsed = !*collapsed;
                                }
                            }
                            s_col.update(cx, |s, cx| commit_graph(s, next, false, cx));
                        },
                    ))
                    .id(next_id())
                    .on_mouse_down(gpui::MouseButton::Left, move |event, _, cx| {
                        cx.stop_propagation();
                        CANVAS.with(|c| {
                            let mut c = c.borrow_mut();
                            c.drag = DragAction::Node {
                                id: nid_drag.clone(),
                                start_mx: f32::from(event.position.x),
                                start_my: f32::from(event.position.y),
                                orig_wx: ox,
                                orig_wy: oy,
                                moved: false,
                            };
                        });
                        s_fdrag.update(cx, |_, cx| cx.notify());
                    }),
            );

        if !*collapsed {
            frame_el = frame_el.child(
                div()
                    .flex()
                    .justify_end()
                    .p_1()
                    .child(
                        div()
                            .size(px(14.0))
                            .rounded(px(3.0))
                            .bg(theme.hairline_strong)
                            .cursor_nwse_resize()
                            .id(next_id())
                            .on_mouse_down(gpui::MouseButton::Left, move |event, _, cx| {
                                cx.stop_propagation();
                                CANVAS.with(|c| {
                                    let mut c = c.borrow_mut();
                                    c.drag = DragAction::ResizeFrame {
                                        id: nid_res.clone(),
                                        start_mx: f32::from(event.position.x),
                                        start_my: f32::from(event.position.y),
                                        orig_w: fw as f64,
                                        orig_h: fh as f64,
                                    };
                                });
                                s_res.update(cx, |_, cx| cx.notify());
                            }),
                    ),
            );
        }

        stage = stage.child(frame_el);
    }

    // Layer 2: Regular node cards
    for node in &graph.nodes {
        if matches!(node.data, GraphNodeData::Frame { .. }) || hidden_nodes.contains(&node.id) {
            continue;
        }
        let Some(shape) = shapes.get(&node.id) else {
            continue;
        };
        let (wx, wy) = world_places
            .get(&node.id)
            .copied()
            .unwrap_or((node.x as f32, node.y as f32));
        let is_selected = selected_node_id.as_deref() == Some(node.id.as_str());
        let is_live = live.contains(&node.id);
        let err_state = problem_nodes.get(&node.id).copied();

        let sx = wx * zoom + pan_x;
        let sy = wy * zoom + pan_y;

        stage = stage.child(node_card(
            store,
            theme,
            node,
            wx as f64,
            wy as f64,
            sx,
            sy,
            zoom,
            shape,
            &setups,
            &profiles,
            &groups,
            warp_ready,
            &wiring,
            hover_socket.as_ref(),
            is_selected,
            is_live,
            err_state,
        ));
    }

    // Selected edge floating disconnect pill
    if let Some(eid) = selected_edge_id {
        if let Some(edge) = graph.edges.iter().find(|e| e.id == eid) {
            let s_disc = store.clone();
            let g_disc = graph.clone();
            let eid_rm = edge.id.clone();
            stage = stage.child(
                div()
                    .absolute()
                    .top(px(12.0))
                    .left(px(14.0))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(theme.warning)
                    .bg(theme.elevated)
                    .px_3()
                    .py_1()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.foreground)
                            .child(format!(
                                "Selected wire ({} -> {})",
                                edge.source_handle, edge.target_handle
                            )),
                    )
                    .child(button_with_icon(
                        theme,
                        ButtonVariant::Destructive,
                        ButtonSize::ExtraSmall,
                        Some(Icon::Trash2),
                        "Disconnect",
                        move |_, _, cx| {
                            let mut next = g_disc.clone();
                            next.edges.retain(|e| e.id != eid_rm);
                            CANVAS.with(|c| c.borrow_mut().selected_edge_id = None);
                            s_disc.update(cx, |s, cx| commit_graph(s, next, false, cx));
                        },
                    )),
            );
        }
    }

    // MiniMap + Bottom tools
    if show_minimap && !graph.nodes.is_empty() {
        stage = stage.child(minimap_overlay(
            store,
            theme,
            &graph,
            &world_places,
            &shapes,
            &frame_sizes,
            pan_x,
            pan_y,
            zoom,
        ));
    }

    stage = stage.child(bottom_tools(
        store,
        theme,
        &graph,
        &shapes,
        zoom,
        can_undo,
        can_redo,
        live_overlay,
        show_minimap,
        confirm_reset,
    ));

    // Toolbar & Context dropdown menus
    if let Some(kind) = open_menu {
        let menu = match kind.as_str() {
            "problems" => problems_menu(store, theme, &problems, &world_places)
                .absolute()
                .left(px(14.0))
                .top(px(8.0)),
            "add" => add_node_menu(store, theme, None)
                .absolute()
                .left(px(164.0))
                .top(px(8.0)),
            "templates" => templates_menu(store, theme, &profiles, &groups)
                .absolute()
                .left(px(300.0))
                .top(px(8.0)),
            "more" => more_menu(store, theme, &graph)
                .absolute()
                .left(px(440.0))
                .top(px(8.0)),
            "context" => context_menu(store, theme, &graph, &shapes, context_world)
                .absolute()
                .left(px(context_screen.0.max(8.0)))
                .top(px(context_screen.1.max(8.0))),
            _ => div(),
        };
        stage = stage.child(menu);
    }

    // Right-hand Inspector when a node is selected
    let inspector = selected_node_id.and_then(|sel_id| {
        render_inspector(
            store,
            theme,
            bootstrap.as_ref()?,
            &graph,
            &sel_id,
            |_, cx| {
                CANVAS.with(|c| c.borrow_mut().selected_node_id = None);
                cx.notify();
            },
            move |jump_id, _, cx| {
                CANVAS.with(|c| c.borrow_mut().selected_node_id = Some(jump_id));
                cx.notify();
            },
            commit_graph,
            cx,
        )
    });

    let mut content_row = div()
        .relative()
        .flex()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(stage);
    if let Some(panel) = inspector {
        content_row = content_row.child(panel);
    }

    let mut page = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(crate::ui::kit::page_header(
            theme,
            "Setups",
            Some(
                "Drag nodes, wire sockets, resize frames, zoom with scroll wheel, and configure each node."
                    .to_string(),
            ),
            None,
        ))
        .child(tools)
        .child(content_row);

    if let Some(modal) = render_config_modal(store, theme) {
        page = page.child(modal);
    }
    page
}

fn toggle_menu(name: &str) {
    CANVAS.with(|c| {
        let mut c = c.borrow_mut();
        c.open_menu = if c.open_menu.as_deref() == Some(name) {
            None
        } else {
            Some(name.to_string())
        };
    });
}

fn snap(v: f64) -> f64 {
    (v / SNAP_GRID).round() * SNAP_GRID
}

fn effective_world_pos(
    node: &GraphNode,
    raw_by_id: &HashMap<String, &GraphNode>,
    preview_pos: Option<&(String, f64, f64)>,
) -> (f64, f64) {
    if let Some((pid, wx, wy)) = preview_pos {
        if pid == &node.id {
            return (*wx, *wy);
        }
    }
    let mut x = node.x;
    let mut y = node.y;
    if let Some(parent_id) = &node.parent_id {
        if let Some(parent) = raw_by_id.get(parent_id) {
            let (px_off, py_off) = effective_world_pos(parent, raw_by_id, preview_pos);
            x += px_off;
            y += py_off;
        }
    }
    (x, y)
}

fn find_enclosing_frame(
    graph: &RoutingGraph,
    frame_sizes: &HashMap<String, (f32, f32)>,
    cx_world: f64,
    cy_world: f64,
) -> Option<(String, f64, f64)> {
    for node in &graph.nodes {
        if let GraphNodeData::Frame { collapsed: false, .. } = &node.data {
            let (fw, fh) = frame_sizes
                .get(&node.id)
                .map(|(w, h)| (*w as f64, *h as f64))
                .unwrap_or((560.0, 320.0));
            if cx_world >= node.x
                && cx_world <= node.x + fw
                && cy_world >= node.y
                && cy_world <= node.y + fh
            {
                return Some((node.id.clone(), node.x, node.y));
            }
        }
    }
    None
}

fn undo_graph(store: &Entity<Store>, cx: &mut App) {
    let prev = CANVAS.with(|c| {
        let mut c = c.borrow_mut();
        let prev = c.history_past.pop()?;
        Some(prev)
    });
    if let Some(prev) = prev {
        store.update(cx, |s, cx| {
            if let Some(cur) = s.bootstrap.as_ref().map(|b| b.graph.clone()) {
                CANVAS.with(|c| c.borrow_mut().history_future.push(cur));
            }
            save_graph_raw(s, prev, false, cx);
        });
    }
}

fn redo_graph(store: &Entity<Store>, cx: &mut App) {
    let next = CANVAS.with(|c| c.borrow_mut().history_future.pop());
    if let Some(next) = next {
        store.update(cx, |s, cx| {
            if let Some(cur) = s.bootstrap.as_ref().map(|b| b.graph.clone()) {
                CANVAS.with(|c| c.borrow_mut().history_past.push(cur));
            }
            save_graph_raw(s, next, false, cx);
        });
    }
}

fn fit_bounds(
    graph: &RoutingGraph,
    shapes: &HashMap<String, Shape>,
    vp_w: f32,
    vp_h: f32,
    c: &mut CanvasLocal,
) {
    let raw_by_id: HashMap<String, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.clone(), n)).collect();
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for node in &graph.nodes {
        let (wx, wy) = effective_world_pos(node, &raw_by_id, None);
        let (w, h) = match &node.data {
            GraphNodeData::Frame { collapsed, .. } => {
                if *collapsed {
                    (250.0, 48.0)
                } else {
                    (
                        node.width.unwrap_or(560.0) as f32,
                        node.height.unwrap_or(320.0) as f32,
                    )
                }
            }
            _ => (
                CARD_W,
                shapes.get(&node.id).map(|s| s.height).unwrap_or(140.0),
            ),
        };
        min_x = min_x.min(wx as f32);
        min_y = min_y.min(wy as f32);
        max_x = max_x.max(wx as f32 + w);
        max_y = max_y.max(wy as f32 + h);
    }

    if !min_x.is_finite() {
        c.zoom = 1.0;
        c.pan_x = 48.0;
        c.pan_y = 48.0;
        return;
    }

    let span_w = (max_x - min_x).max(160.0);
    let span_h = (max_y - min_y).max(120.0);
    let pad_x = 64.0;
    let pad_top = 28.0;
    let pad_bottom = 148.0;
    let zoom = ((vp_w - pad_x) / span_w)
        .min((vp_h - pad_top - pad_bottom) / span_h)
        .clamp(0.42, 1.05);
    c.zoom = zoom;
    c.pan_x = (vp_w - span_w * zoom) * 0.5 - min_x * zoom;
    c.pan_y = pad_top + ((vp_h - pad_top - pad_bottom) - span_h * zoom) * 0.5 - min_y * zoom;
}

/// Computes exact world coordinates `(x, y)` of every input & output socket.
fn compute_socket_world_centers(
    graph: &RoutingGraph,
    shapes: &HashMap<String, Shape>,
    world_places: &HashMap<String, (f32, f32)>,
    hidden: &HashSet<String>,
) -> HashMap<(String, String, bool), (f32, f32)> {
    let mut map = HashMap::new();
    for node in &graph.nodes {
        if hidden.contains(&node.id) {
            continue;
        }
        let Some((nx, ny)) = world_places.get(&node.id).copied() else {
            continue;
        };
        let Some(shape) = shapes.get(&node.id) else {
            continue;
        };
        for (i, row) in shape.rows.iter().enumerate() {
            let sy = ny + HEAD_H + shape.body_h + i as f32 * ROW_H + ROW_H * 0.5;
            if let Some(left) = &row.left {
                map.insert((node.id.clone(), left.id.clone(), false), (nx, sy));
            }
            if let Some(right) = &row.right {
                map.insert((node.id.clone(), right.id.clone(), true), (nx + CARD_W, sy));
            }
        }
    }
    map
}

fn is_valid_connection(
    graph: &RoutingGraph,
    src_id: &str,
    src_handle: &str,
    dst_id: &str,
    dst_handle: &str,
) -> bool {
    if src_id == dst_id {
        return false;
    }
    let Some(src) = graph.nodes.iter().find(|n| n.id == src_id) else {
        return false;
    };
    let Some(dst) = graph.nodes.iter().find(|n| n.id == dst_id) else {
        return false;
    };
    if matches!(src.data, GraphNodeData::Frame { .. })
        || matches!(dst.data, GraphNodeData::Frame { .. })
    {
        return false;
    }
    if graph.edges.iter().any(|e| {
        e.source == src_id
            && e.source_handle == src_handle
            && e.target == dst_id
            && e.target_handle == dst_handle
    }) {
        return false;
    }

    let is_member = src_handle == "pool" || dst_handle == "members";
    if is_member {
        return src_handle == "pool"
            && dst_handle == "members"
            && matches!(dst.data, GraphNodeData::Group { .. })
            && !matches!(
                src.data,
                GraphNodeData::Setup { .. }
                    | GraphNodeData::Router { .. }
                    | GraphNodeData::Balancer { .. }
            );
    }

    if dst_handle != "in"
        || matches!(
            dst.data,
            GraphNodeData::Setup { .. } | GraphNodeData::Subscription { .. }
        )
        || matches!(src.data, GraphNodeData::Subscription { .. })
    {
        return false;
    }

    if !matches!(src.data, GraphNodeData::Balancer { .. }) {
        let eff = if src_handle.is_empty() { "out" } else { src_handle };
        let wired = graph.edges.iter().any(|e| {
            e.kind == GraphEdgeKind::Traffic
                && e.source == src_id
                && (if e.source_handle.is_empty() {
                    "out"
                } else {
                    e.source_handle.as_str()
                }) == eff
        });
        if wired {
            return false;
        }
    }

    true
}

#[allow(clippy::too_many_arguments)]
fn find_snap_socket(
    graph: &RoutingGraph,
    socket_positions: &HashMap<(String, String, bool), (f32, f32)>,
    from_node: &str,
    from_handle: &str,
    from_is_out: bool,
    wx: f32,
    wy: f32,
    radius_world: f32,
) -> Option<(String, String)> {
    let mut best: Option<(f32, String, String)> = None;
    for ((nid, hid, is_out), (sx, sy)) in socket_positions {
        if *is_out == from_is_out {
            continue;
        }
        let valid = if from_is_out {
            is_valid_connection(graph, from_node, from_handle, nid, hid)
        } else {
            is_valid_connection(graph, nid, hid, from_node, from_handle)
        };
        if !valid {
            continue;
        }
        let dist = (*sx - wx).hypot(*sy - wy);
        if dist <= radius_world && best.as_ref().map(|b| dist < b.0).unwrap_or(true) {
            best = Some((dist, nid.clone(), hid.clone()));
        }
    }
    best.map(|(_, nid, hid)| (nid, hid))
}

fn hit_test_edge(
    graph: &RoutingGraph,
    socket_positions: &HashMap<(String, String, bool), (f32, f32)>,
    hidden: &HashSet<String>,
    wx: f32,
    wy: f32,
    threshold: f32,
) -> Option<String> {
    let mut closest: Option<(f32, String)> = None;
    for edge in &graph.edges {
        if hidden.contains(&edge.source) || hidden.contains(&edge.target) {
            continue;
        }
        let src_h = if edge.source_handle.is_empty() {
            "out"
        } else {
            edge.source_handle.as_str()
        };
        let dst_h = if edge.target_handle.is_empty() {
            "in"
        } else {
            edge.target_handle.as_str()
        };
        let Some((sx, sy)) = socket_positions
            .get(&(edge.source.clone(), src_h.to_string(), true))
            .copied()
        else {
            continue;
        };
        let Some((tx, ty)) = socket_positions
            .get(&(edge.target.clone(), dst_h.to_string(), false))
            .copied()
        else {
            continue;
        };

        let bend = ((tx - sx).abs() * 0.5).clamp(48.0, 160.0);
        let c1x = sx + bend;
        let c1y = sy;
        let c2x = tx - bend;
        let c2y = ty;

        for step in 0..=16 {
            let t = step as f32 / 16.0;
            let mt = 1.0 - t;
            let bx = mt * mt * mt * sx
                + 3.0 * mt * mt * t * c1x
                + 3.0 * mt * t * t * c2x
                + t * t * t * tx;
            let by = mt * mt * mt * sy
                + 3.0 * mt * mt * t * c1y
                + 3.0 * mt * t * t * c2y
                + t * t * t * ty;
            let d = (bx - wx).hypot(by - wy);
            if d <= threshold && closest.as_ref().map(|c| d < c.0).unwrap_or(true) {
                closest = Some((d, edge.id.clone()));
            }
        }
    }
    closest.map(|(_, id)| id)
}

/// Dotted canvas backdrop that tracks pan & zoom and records viewport bounds.
fn dot_field(theme: &Theme, pan_x: f32, pan_y: f32, zoom: f32) -> impl IntoElement {
    let dot_color = gpui::Hsla::from(theme.hairline_strong.opacity(0.65));
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _cx| {
            CANVAS.with(|c| {
                c.borrow_mut().viewport = (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                );
            });
            let step = (GRID_STEP * zoom).max(8.0);
            let ox = bounds.origin.x;
            let oy = bounds.origin.y;
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let off_x = pan_x.rem_euclid(step);
            let off_y = pan_y.rem_euclid(step);
            let r = (1.15 * zoom.clamp(0.7, 1.3)).max(0.8);
            let mut x = off_x;
            while x < width {
                let mut y = off_y;
                while y < height {
                    let mut dot = PathBuilder::fill();
                    dot.move_to(point(ox + px(x), oy + px(y - r)));
                    dot.line_to(point(ox + px(x + r), oy + px(y)));
                    dot.line_to(point(ox + px(x), oy + px(y + r)));
                    dot.line_to(point(ox + px(x - r), oy + px(y)));
                    dot.close();
                    if let Ok(path) = dot.build() {
                        window.paint_path(path, dot_color);
                    }
                    y += step;
                }
                x += step;
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Cubic Bezier edges + live connecting preview wire.
#[allow(clippy::too_many_arguments)]
fn wires_layer(
    theme: &Theme,
    graph: &RoutingGraph,
    socket_positions: &HashMap<(String, String, bool), (f32, f32)>,
    hidden: &HashSet<String>,
    live: &HashSet<String>,
    selected_edge_id: Option<&str>,
    drag: &DragAction,
    pan_x: f32,
    pan_y: f32,
    zoom: f32,
) -> impl IntoElement {
    let graph = graph.clone();
    let socket_positions = socket_positions.clone();
    let hidden = hidden.clone();
    let live = live.clone();
    let selected_edge_id = selected_edge_id.map(String::from);
    let drag = drag.clone();
    let theme = *theme;

    canvas(
        |_, _, _| {},
        move |bounds, (), window, _cx| {
            let ox = bounds.origin.x;
            let oy = bounds.origin.y;
            let to_screen = |wx: f32, wy: f32| {
                point(ox + px(wx * zoom + pan_x), oy + px(wy * zoom + pan_y))
            };

            for edge in &graph.edges {
                if hidden.contains(&edge.source) || hidden.contains(&edge.target) {
                    continue;
                }
                let src_h = if edge.source_handle.is_empty() {
                    "out"
                } else {
                    edge.source_handle.as_str()
                };
                let dst_h = if edge.target_handle.is_empty() {
                    "in"
                } else {
                    edge.target_handle.as_str()
                };
                let Some((sx, sy)) = socket_positions
                    .get(&(edge.source.clone(), src_h.to_string(), true))
                    .copied()
                else {
                    continue;
                };
                let Some((tx, ty)) = socket_positions
                    .get(&(edge.target.clone(), dst_h.to_string(), false))
                    .copied()
                else {
                    continue;
                };

                let bend = ((tx - sx).abs() * 0.5).clamp(48.0, 160.0);
                let start = to_screen(sx, sy);
                let c1 = to_screen(sx + bend, sy);
                let c2 = to_screen(tx - bend, ty);
                let end = to_screen(tx, ty);

                let selected = selected_edge_id.as_deref() == Some(edge.id.as_str());
                let is_live = live.contains(&edge.source) && live.contains(&edge.target);
                let color: Hsla = if selected {
                    theme.warning.into()
                } else if is_live {
                    theme.success.into()
                } else if edge.kind == GraphEdgeKind::Member {
                    theme.muted_foreground.opacity(0.65).into()
                } else {
                    theme.primary_strong.opacity(0.85).into()
                };
                let width = if selected {
                    3.2
                } else if edge.kind == GraphEdgeKind::Member {
                    1.6
                } else {
                    2.2
                } * zoom.clamp(0.75, 1.25);

                let mut stroke = PathBuilder::stroke(px(width));
                stroke.move_to(start);
                stroke.cubic_bezier_to(end, c1, c2);
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, color);
                }
            }

            if let DragAction::Wire {
                from_node,
                from_handle,
                from_is_out,
                cur_wx,
                cur_wy,
                ..
            } = &drag
            {
                if let Some((fx, fy)) = socket_positions
                    .get(&(from_node.clone(), from_handle.clone(), *from_is_out))
                    .copied()
                {
                    let (sx, sy, tx, ty) = if *from_is_out {
                        (fx, fy, *cur_wx, *cur_wy)
                    } else {
                        (*cur_wx, *cur_wy, fx, fy)
                    };
                    let bend = ((tx - sx).abs() * 0.5).clamp(40.0, 140.0);
                    let mut stroke = PathBuilder::stroke(px(2.4));
                    stroke.move_to(to_screen(sx, sy));
                    stroke.cubic_bezier_to(
                        to_screen(tx, ty),
                        to_screen(sx + bend, sy),
                        to_screen(tx - bend, ty),
                    );
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, Hsla::from(theme.primary_strong));
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

struct Shape {
    mark: Icon,
    role: String,
    title: String,
    badge: NodeBadge,
    body_h: f32,
    height: f32,
    rows: Vec<SocketRow>,
}

enum NodeBadge {
    None,
    Status(String),
    Pill(BadgeVariant, String),
}

struct SocketRow {
    left: Option<Socket>,
    right: Option<Socket>,
}

struct Socket {
    id: String,
    label: String,
    member: bool,
}

impl Socket {
    fn traffic(id: &str, label: &str) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            member: false,
        }
    }
    fn member(id: &str, label: &str) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            member: true,
        }
    }
}

fn socket_rows(node: &GraphNode) -> Vec<SocketRow> {
    match &node.data {
        GraphNodeData::Setup { .. } => vec![SocketRow {
            left: None,
            right: Some(Socket::traffic("out", "Traffic out")),
        }],
        GraphNodeData::Group { .. } => vec![
            SocketRow {
                left: Some(Socket::traffic("in", "In")),
                right: Some(Socket::traffic("next", "Chain")),
            },
            SocketRow {
                left: Some(Socket::member("members", "Members")),
                right: Some(Socket::member("pool", "Pool")),
            },
        ],
        GraphNodeData::Subscription { .. } => vec![SocketRow {
            left: None,
            right: Some(Socket::member("pool", "Pool")),
        }],
        GraphNodeData::Server { .. } | GraphNodeData::Warp { .. } => vec![
            SocketRow {
                left: Some(Socket::traffic("in", "In")),
                right: Some(Socket::traffic("next", "Chain")),
            },
            SocketRow {
                left: None,
                right: Some(Socket::member("pool", "Pool")),
            },
        ],
        GraphNodeData::Router { branches, .. } => {
            let mut rows = vec![
                SocketRow {
                    left: Some(Socket::traffic("in", "In")),
                    right: Some(Socket::traffic("default", "Default")),
                },
                SocketRow {
                    left: None,
                    right: Some(Socket::member("direct", "Direct")),
                },
            ];
            for br in branches {
                rows.push(SocketRow {
                    left: None,
                    right: Some(Socket::traffic(&format!("branch:{}", br.id), &br.label)),
                });
            }
            rows
        }
        GraphNodeData::Balancer { .. } => vec![SocketRow {
            left: Some(Socket::traffic("in", "In")),
            right: Some(Socket::traffic("out", "Outputs")),
        }],
        GraphNodeData::Block { .. } => vec![SocketRow {
            left: Some(Socket::traffic("in", "In")),
            right: None,
        }],
        GraphNodeData::Dns { .. } => vec![SocketRow {
            left: Some(Socket::traffic("in", "In")),
            right: Some(Socket::traffic("out", "Out")),
        }],
        GraphNodeData::Frame { .. } => Vec::new(),
    }
}

fn shape_of(
    node: &GraphNode,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
    warp_ready: bool,
) -> Shape {
    let (mark, role, title, badge, body_h) = match &node.data {
        GraphNodeData::Setup {
            setup_id, label, ..
        } => {
            let setup = setups.iter().find(|s| &s.setup.id == setup_id);
            let st = setup
                .map(|s| crate::app::format::status_str(&s.status).to_string())
                .unwrap_or_else(|| "disconnected".to_string());
            let title = label
                .clone()
                .filter(|s| !s.is_empty())
                .or_else(|| setup.map(|s| s.setup.name.clone()))
                .unwrap_or_else(|| "Input".to_string());
            (
                Icon::Network,
                "Input endpoint".to_string(),
                title,
                NodeBadge::Status(st),
                102.0,
            )
        }
        GraphNodeData::Group {
            group_id,
            name,
            group_kind,
            ..
        } => {
            let view = group_id
                .as_ref()
                .and_then(|id| groups.iter().find(|g| &g.group.id == id));
            let title = if name.is_empty() {
                view.map(|v| v.group.name.clone())
                    .unwrap_or_else(|| "Group".to_string())
            } else {
                name.clone()
            };
            let kind_lbl = match group_kind {
                GroupKind::Select => "Fixed server",
                GroupKind::Fallback => "Fallback",
                GroupKind::UrlTest => "Fastest",
            };
            (
                Icon::Users,
                "Group".to_string(),
                title,
                NodeBadge::Pill(BadgeVariant::Neutral, kind_lbl.to_string()),
                50.0,
            )
        }
        GraphNodeData::Subscription { profile_id, .. } => {
            let profile = profiles.iter().find(|p| &p.id == profile_id);
            let title = profile
                .map(|p| display_name(&p.name))
                .unwrap_or_else(|| "Select profile".to_string());
            let bh = if profile.map(|p| p.url.is_some()).unwrap_or(false) {
                58.0
            } else {
                38.0
            };
            (
                Icon::FolderSync,
                "Profile".to_string(),
                title,
                NodeBadge::Pill(BadgeVariant::Neutral, "Pool".to_string()),
                bh,
            )
        }
        GraphNodeData::Server {
            profile_id, label, ..
        } => {
            let profile = profiles.iter().find(|p| &p.id == profile_id);
            let title = label
                .clone()
                .or_else(|| profile.and_then(|p| p.nodes.first().map(|n| display_name(&n.name))))
                .unwrap_or_else(|| "Single config".to_string());
            (
                Icon::Server,
                "Single config".to_string(),
                title,
                NodeBadge::None,
                42.0,
            )
        }
        GraphNodeData::Warp { label, .. } => (
            Icon::ShieldCheck,
            "WARP hop".to_string(),
            label
                .clone()
                .unwrap_or_else(|| "Cloudflare WARP".to_string()),
            NodeBadge::Pill(
                if warp_ready {
                    BadgeVariant::Success
                } else {
                    BadgeVariant::Neutral
                },
                if warp_ready { "Ready" } else { "Setup" }.to_string(),
            ),
            42.0,
        ),
        GraphNodeData::Router {
            label,
            region_preset,
            ..
        } => (
            Icon::Route,
            "Router".to_string(),
            label.clone().unwrap_or_else(|| "Routing split".to_string()),
            NodeBadge::Pill(BadgeVariant::Neutral, region_word(*region_preset)),
            42.0,
        ),
        GraphNodeData::Balancer {
            label, strategy, ..
        } => (
            Icon::Waypoints,
            "Balancer".to_string(),
            label.clone().unwrap_or_else(|| "Balancer".to_string()),
            NodeBadge::Pill(BadgeVariant::Neutral, strategy_word(*strategy)),
            44.0,
        ),
        GraphNodeData::Block { label, response } => (
            Icon::Ban,
            "Sinkhole".to_string(),
            label.clone().unwrap_or_else(|| "Block".to_string()),
            NodeBadge::Pill(
                BadgeVariant::Neutral,
                if response.as_deref() == Some("drop") {
                    "Drop"
                } else {
                    "Reject"
                }
                .to_string(),
            ),
            44.0,
        ),
        GraphNodeData::Dns { label, fake_ip, .. } => (
            Icon::Globe,
            "DNS".to_string(),
            label.clone().unwrap_or_else(|| "Custom DNS".to_string()),
            if *fake_ip {
                NodeBadge::Pill(BadgeVariant::Primary, "Fake-IP".to_string())
            } else {
                NodeBadge::None
            },
            50.0,
        ),
        GraphNodeData::Frame { label, .. } => (
            Icon::Workflow,
            "Frame".to_string(),
            label.clone(),
            NodeBadge::None,
            34.0,
        ),
    };
    let rows = socket_rows(node);
    Shape {
        mark,
        role,
        title,
        badge,
        body_h,
        height: HEAD_H + body_h + rows.len() as f32 * ROW_H,
        rows,
    }
}

fn region_word(preset: RegionPreset) -> String {
    match preset {
        RegionPreset::Global => "global",
        RegionPreset::BypassLan => "bypassLan",
        RegionPreset::Iran => "iran",
        RegionPreset::China => "china",
        RegionPreset::Russia => "russia",
    }
    .to_string()
}

fn strategy_word(strategy: BalancerStrategy) -> String {
    match strategy {
        BalancerStrategy::RoundRobin => "Round-robin",
        BalancerStrategy::Fallback => "Fallback",
        BalancerStrategy::LeastPing => "Least ping",
        BalancerStrategy::LeastLoad => "Least load",
        BalancerStrategy::Random => "Random",
    }
    .to_string()
}

struct Wiring {
    incoming: HashSet<(String, String)>,
    outgoing: HashSet<(String, String)>,
}

fn wiring_of(graph: &RoutingGraph) -> Wiring {
    let mut incoming = HashSet::new();
    let mut outgoing = HashSet::new();
    for e in &graph.edges {
        outgoing.insert((e.source.clone(), e.source_handle.clone()));
        incoming.insert((e.target.clone(), e.target_handle.clone()));
    }
    Wiring { incoming, outgoing }
}

fn live_nodes(graph: &RoutingGraph, setups: &[SetupView]) -> HashSet<String> {
    let connected: HashSet<&str> = setups
        .iter()
        .filter(|s| s.status == ConnectionStatus::Connected)
        .map(|s| s.setup.id.as_str())
        .collect();
    let mut active = HashSet::new();
    let mut queue = Vec::new();
    for node in &graph.nodes {
        if let GraphNodeData::Setup { setup_id, .. } = &node.data {
            if connected.contains(setup_id.as_str()) {
                active.insert(node.id.clone());
                queue.push(node.id.clone());
            }
        }
    }
    while let Some(id) = queue.pop() {
        for e in &graph.edges {
            if e.source == id && active.insert(e.target.clone()) {
                queue.push(e.target.clone());
            }
            if e.kind == GraphEdgeKind::Member && e.target == id && active.insert(e.source.clone()) {
                queue.push(e.source.clone());
            }
        }
    }
    active
}

#[allow(clippy::too_many_arguments)]
fn node_card(
    store: &Entity<Store>,
    theme: &Theme,
    node: &GraphNode,
    world_x: f64,
    world_y: f64,
    screen_x: f32,
    screen_y: f32,
    zoom: f32,
    shape: &Shape,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
    warp_ready: bool,
    wiring: &Wiring,
    hover_socket: Option<&(String, String)>,
    selected: bool,
    is_live: bool,
    err_state: Option<bool>,
) -> gpui::Stateful<Div> {
    let z = zoom;
    let w = CARD_W * z;
    let h = shape.height * z;
    let head_h = HEAD_H * z;
    let body_h = shape.body_h * z;
    let row_h = ROW_H * z;
    let font_s = z.clamp(0.72, 1.25);

    let border = if selected {
        theme.primary_strong
    } else if err_state == Some(true) {
        theme.danger
    } else if err_state == Some(false) {
        theme.warning
    } else if is_live {
        theme.success
    } else {
        theme.hairline_strong
    };

    let nid_drag = node.id.clone();
    let s_drag = store.clone();

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.0 * z))
        .h(px(head_h))
        .px(px(10.0 * z))
        .border_b_1()
        .border_color(theme.hairline)
        .cursor_grab()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0 * z))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.0 * z))
                        .rounded(px(7.0 * z))
                        .bg(theme.primary_soft)
                        .child(icon(shape.mark, 14.0 * font_s, theme.primary_strong)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(9.5 * font_s))
                                .text_color(theme.muted_foreground)
                                .child(shape.role.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.0 * font_s))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(shape.title.clone()),
                        ),
                ),
        )
        .child(match &shape.badge {
            NodeBadge::None => div(),
            NodeBadge::Status(st) => {
                let col = theme.status_color(st);
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .rounded_full()
                    .bg(col.opacity(0.14))
                    .px(px(6.0))
                    .py(px(2.0))
                    .text_size(px(9.5 * font_s))
                    .text_color(col)
                    .child(div().size(px(5.0)).rounded_full().bg(col))
                    .child(crate::app::format::status_label(st))
            }
            NodeBadge::Pill(variant, text) => badge(theme, *variant, text.clone()),
        });

    let summary = node_body_summary(store, theme, node, setups, profiles, groups, warp_ready, z, font_s)
        .h(px(body_h))
        .px(px(10.0 * z))
        .py(px(4.0 * z))
        .flex()
        .flex_col()
        .justify_center()
        .overflow_hidden();

    let mut rows_col = div().flex().flex_col();
    for row in &shape.rows {
        let mut r = div()
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .h(px(row_h))
            .px(px(10.0 * z))
            .border_t_1()
            .border_color(theme.hairline);

        if let Some(left) = &row.left {
            let wired = wiring.incoming.contains(&(node.id.clone(), left.id.clone()));
            let hovered = hover_socket == Some(&(node.id.clone(), left.id.clone()));
            r = r.child(socket_chip(
                store,
                theme,
                &node.id,
                left,
                false,
                wired,
                hovered,
                font_s,
            ));
        } else {
            r = r.child(div());
        }

        if let Some(right) = &row.right {
            let wired = wiring.outgoing.contains(&(node.id.clone(), right.id.clone()));
            let hovered = hover_socket == Some(&(node.id.clone(), right.id.clone()));
            r = r.child(socket_chip(
                store,
                theme,
                &node.id,
                right,
                true,
                wired,
                hovered,
                font_s,
            ));
        }

        rows_col = rows_col.child(r);
    }

    let orig_rx = node.x;
    let orig_ry = node.y;
    let _ = (world_x, world_y);

    div()
        .absolute()
        .left(px(screen_x))
        .top(px(screen_y))
        .w(px(w))
        .h(px(h))
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(border)
        .bg(theme.card)
        .shadow_sm()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(header)
        .child(summary)
        .child(rows_col)
        .id(next_id())
        .on_mouse_down(gpui::MouseButton::Left, move |event, _, cx| {
            cx.stop_propagation();
            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                c.open_menu = None;
                c.drag = DragAction::Node {
                    id: nid_drag.clone(),
                    start_mx: f32::from(event.position.x),
                    start_my: f32::from(event.position.y),
                    orig_wx: orig_rx,
                    orig_wy: orig_ry,
                    moved: false,
                };
            });
            s_drag.update(cx, |_, cx| cx.notify());
        })
}

#[allow(clippy::too_many_arguments)]
fn socket_chip(
    store: &Entity<Store>,
    theme: &Theme,
    node_id: &str,
    socket: &Socket,
    is_output: bool,
    wired: bool,
    hovered: bool,
    font_s: f32,
) -> gpui::Stateful<Div> {
    let base_color = if socket.member {
        theme.muted_foreground
    } else {
        theme.primary_strong
    };
    let dot_bg = if hovered {
        theme.warning
    } else if wired {
        theme.success
    } else {
        base_color
    };

    let nid = node_id.to_string();
    let hid = socket.id.clone();
    let is_mem = socket.member;
    let s_sock = store.clone();

    let dot = div()
        .flex_none()
        .size(px(if hovered { 12.0 } else { 9.0 }))
        .rounded_full()
        .border_2()
        .border_color(if hovered { theme.foreground } else { theme.card })
        .bg(dot_bg);

    let lbl = div()
        .truncate()
        .text_size(px(10.5 * font_s))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(if wired { theme.foreground } else { base_color })
        .child(socket.label.clone());

    let mut row = div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .hover(|s| s.bg(theme.accent))
        .cursor_pointer();
    if is_output {
        row = row.child(lbl).child(dot);
    } else {
        row = row.child(dot).child(lbl);
    }

    row.id(next_id())
        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            let maybe_complete = CANVAS.with(|c| {
                let c = c.borrow();
                if let DragAction::Wire {
                    from_node,
                    from_handle,
                    from_is_out,
                    ..
                } = &c.drag
                {
                    if *from_is_out != is_output && from_node != &nid {
                        return Some((from_node.clone(), from_handle.clone(), *from_is_out));
                    }
                }
                None
            });

            if let Some((from_node, from_handle, from_is_out)) = maybe_complete {
                let (src, sh, dst, dh) = if from_is_out {
                    (from_node, from_handle, nid.clone(), hid.clone())
                } else {
                    (nid.clone(), hid.clone(), from_node, from_handle)
                };
                s_sock.update(cx, |s, cx| {
                    let Some(bs) = &s.bootstrap else { return };
                    if is_valid_connection(&bs.graph, &src, &sh, &dst, &dh) {
                        let mut next = bs.graph.clone();
                        let kind = if sh == "pool" || dh == "members" {
                            GraphEdgeKind::Member
                        } else {
                            GraphEdgeKind::Traffic
                        };
                        next.edges.push(GraphEdge {
                            id: unique_id("e"),
                            source: src,
                            source_handle: sh,
                            target: dst,
                            target_handle: dh,
                            kind,
                        });
                        CANVAS.with(|c| {
                            let mut c = c.borrow_mut();
                            c.drag = DragAction::None;
                            c.hover_socket = None;
                        });
                        commit_graph(s, next, false, cx);
                    }
                });
                return;
            }

            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                c.drag = DragAction::Wire {
                    from_node: nid.clone(),
                    from_handle: hid.clone(),
                    from_is_out: is_output,
                    is_member: is_mem,
                    cur_wx: 0.0,
                    cur_wy: 0.0,
                    is_drag: false,
                };
            });
            s_sock.update(cx, |_, cx| cx.notify());
        })
}

#[allow(clippy::too_many_arguments)]
fn node_body_summary(
    store: &Entity<Store>,
    theme: &Theme,
    node: &GraphNode,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
    warp_ready: bool,
    zoom: f32,
    font_s: f32,
) -> Div {
    match &node.data {
        GraphNodeData::Setup {
            setup_id,
            listen_host,
            mixed_port,
            http_port,
            ..
        } => {
            let sv = setups.iter().find(|s| &s.setup.id == setup_id);
            let host = listen_host
                .as_deref()
                .or_else(|| sv.map(|s| s.setup.listen_host.as_str()))
                .unwrap_or("127.0.0.1");
            let mp = mixed_port
                .or_else(|| sv.map(|s| s.setup.mixed_port))
                .unwrap_or(12334);
            let hp = http_port
                .or_else(|| sv.map(|s| s.setup.http_port))
                .unwrap_or(12335);
            let running = sv
                .map(|s| s.status == ConnectionStatus::Connected)
                .unwrap_or(false);
            let sid = setup_id.clone();
            let s_tog = store.clone();
            let btn_h = (22.0 * zoom).clamp(14.0, 26.0);

            div()
                .gap(px((2.5 * zoom).max(1.0)))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0 * font_s))
                        .text_color(theme.foreground)
                        .truncate()
                        .child(format!("SOCKS {host}:{mp}")),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0 * font_s))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(format!("HTTP {host}:{hp}")),
                )
                .child(
                    div()
                        .pt(px((2.0 * zoom).max(1.0)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .id(next_id())
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(4.0 * zoom))
                                .h(px(btn_h))
                                .px(px((8.0 * zoom).max(5.0)))
                                .rounded(px(RADIUS_SM))
                                .border_1()
                                .border_color(if running { theme.border } else { theme.primary })
                                .bg(if running {
                                    theme.background
                                } else {
                                    theme.primary
                                })
                                .text_size(px((10.5 * zoom).clamp(8.5, 12.0)))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(if running {
                                    theme.foreground
                                } else {
                                    theme.primary_foreground
                                })
                                .cursor_pointer()
                                .child(icon(
                                    if running { Icon::Square } else { Icon::Play },
                                    (11.0 * zoom).clamp(8.0, 12.0),
                                    if running {
                                        theme.foreground
                                    } else {
                                        theme.primary_foreground
                                    },
                                ))
                                .child(if running { "Stop" } else { "Start" })
                                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    s_tog.update(cx, |s, cx| {
                                        s.command::<Value>(
                                            if running {
                                                "disconnect_setup"
                                            } else {
                                                "connect_setup"
                                            },
                                            json!({ "setupId": sid }),
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .when_some(sv.filter(|s| s.setup.default), |r, _| {
                            r.child(badge(theme, BadgeVariant::Primary, "Default"))
                        }),
                )
        }
        GraphNodeData::Group { group_id, .. } => {
            let view = group_id
                .as_ref()
                .and_then(|id| groups.iter().find(|g| &g.group.id == id));
            let text = match view {
                Some(v) => format!("{} member servers", v.servers.len()),
                None => "Unbound group (wire Pool -> Members)".to_string(),
            };
            div().child(
                div()
                    .text_size(px(11.0 * font_s))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(text),
            )
        }
        GraphNodeData::Subscription { profile_id, .. } => {
            let prof = profiles.iter().find(|p| &p.id == profile_id);
            let sub = match prof {
                Some(p) => format!("{} servers loaded", p.nodes.len()),
                None => "Pick a profile in Inspector".to_string(),
            };
            div().child(
                div()
                    .text_size(px(11.0 * font_s))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(sub),
            )
        }
        GraphNodeData::Server {
            profile_id,
            fingerprint,
            ..
        } => {
            let srv = profiles
                .iter()
                .find(|p| &p.id == profile_id)
                .and_then(|p| {
                    p.nodes.iter().find(|n| {
                        format!(
                            "{}://{}:{}",
                            protocol_label(&n.protocol).to_lowercase(),
                            n.server,
                            n.port
                        ) == *fingerprint
                    })
                });
            let txt = srv
                .map(|n| format!("{}:{}", n.server, n.port))
                .unwrap_or_else(|| "Select server in Inspector".to_string());
            div().child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.5 * font_s))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(txt),
            )
        }
        GraphNodeData::Warp {
            endpoint_host,
            endpoint_port,
            ..
        } => {
            let ep = match (endpoint_host, endpoint_port) {
                (Some(h), Some(p)) => format!("{h}:{p}"),
                _ if warp_ready => "Account ready".to_string(),
                _ => "Click to configure".to_string(),
            };
            div().child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.5 * font_s))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(ep),
            )
        }
        GraphNodeData::Router { rules, branches, .. } => div().child(
            div()
                .text_size(px(11.0 * font_s))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(format!(
                    "{} rule(s) · {} branch(es)",
                    rules.len(),
                    branches.len()
                )),
        ),
        GraphNodeData::Balancer {
            interval_secs,
            tolerance_ms,
            ..
        } => div().child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.5 * font_s))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(format!(
                    "{}s · ±{}ms",
                    interval_secs.unwrap_or(300),
                    tolerance_ms.unwrap_or(50)
                )),
        ),
        GraphNodeData::Block { response, .. } => div().child(
            div()
                .text_size(px(11.0 * font_s))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(format!(
                    "Action: {}",
                    response.as_deref().unwrap_or("reject")
                )),
        ),
        GraphNodeData::Dns {
            remote_dns,
            direct_dns,
            ..
        } => div().gap(px(2.0)).child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.0 * font_s))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(format!(
                    "{} / {}",
                    remote_dns.as_deref().unwrap_or("1.1.1.1"),
                    direct_dns.as_deref().unwrap_or("direct")
                )),
        ),
        GraphNodeData::Frame { .. } => div(),
    }
}

#[allow(clippy::too_many_arguments)]
fn minimap_overlay(
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    world_places: &HashMap<String, (f32, f32)>,
    shapes: &HashMap<String, Shape>,
    frame_sizes: &HashMap<String, (f32, f32)>,
    pan_x: f32,
    pan_y: f32,
    zoom: f32,
) -> gpui::Stateful<Div> {
    let w = 168.0_f32;
    let h = 112.0_f32;

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for node in &graph.nodes {
        let Some((wx, wy)) = world_places.get(&node.id).copied() else {
            continue;
        };
        let (nw, nh) = if matches!(node.data, GraphNodeData::Frame { .. }) {
            frame_sizes.get(&node.id).copied().unwrap_or((560.0, 320.0))
        } else {
            (CARD_W, shapes.get(&node.id).map(|s| s.height).unwrap_or(140.0))
        };
        min_x = min_x.min(wx);
        min_y = min_y.min(wy);
        max_x = max_x.max(wx + nw);
        max_y = max_y.max(wy + nh);
    }

    if !min_x.is_finite() {
        min_x = 0.0;
        min_y = 0.0;
        max_x = 800.0;
        max_y = 600.0;
    }

    let pad = 80.0;
    min_x -= pad;
    min_y -= pad;
    max_x += pad;
    max_y += pad;
    let span_w = (max_x - min_x).max(200.0);
    let span_h = (max_y - min_y).max(160.0);
    let scale = (w / span_w).min(h / span_h);

    let mut box_el = div()
        .absolute()
        .left(px(14.0))
        .bottom(px(16.0))
        .w(px(w))
        .h(px(h))
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(theme.hairline_strong)
        .bg(theme.elevated.opacity(0.92))
        .overflow_hidden()
        .cursor_pointer();

    for node in &graph.nodes {
        let Some((wx, wy)) = world_places.get(&node.id).copied() else {
            continue;
        };
        let is_frame = matches!(node.data, GraphNodeData::Frame { .. });
        let (nw, nh) = if is_frame {
            frame_sizes.get(&node.id).copied().unwrap_or((560.0, 320.0))
        } else {
            (CARD_W, shapes.get(&node.id).map(|s| s.height).unwrap_or(140.0))
        };
        box_el = box_el.child(
            div()
                .absolute()
                .left(px((wx - min_x) * scale))
                .top(px((wy - min_y) * scale))
                .w(px((nw * scale).max(4.0)))
                .h(px((nh * scale).max(3.0)))
                .rounded(px(2.0))
                .bg(if is_frame {
                    theme.muted.opacity(0.55)
                } else {
                    theme.primary_strong.opacity(0.75)
                }),
        );
    }

    // Viewport rectangle indicator
    let (_, _, vp_w, vp_h) = CANVAS.with(|c| c.borrow().viewport);
    let view_wx = -pan_x / zoom;
    let view_wy = -pan_y / zoom;
    let view_ww = vp_w / zoom;
    let view_wh = vp_h / zoom;
    box_el = box_el.child(
        div()
            .absolute()
            .left(px(((view_wx - min_x) * scale).clamp(0.0, w - 12.0)))
            .top(px(((view_wy - min_y) * scale).clamp(0.0, h - 10.0)))
            .w(px((view_ww * scale).clamp(12.0, w)))
            .h(px((view_wh * scale).clamp(10.0, h)))
            .border_1()
            .border_color(theme.foreground.opacity(0.6)),
    );

    let s_jump = store.clone();
    box_el.id(next_id()).on_mouse_down(gpui::MouseButton::Left, move |event, _, cx| {
        cx.stop_propagation();
        let (vp_x, vp_y, vp_w, vp_h) = CANVAS.with(|c| c.borrow().viewport);
        let mm_left = vp_x + 14.0;
        let mm_top = vp_y + vp_h - 16.0 - h;
        let rx = f32::from(event.position.x) - mm_left;
        let ry = f32::from(event.position.y) - mm_top;
        let target_wx = min_x + rx / scale;
        let target_wy = min_y + ry / scale;
        CANVAS.with(|c| {
            let mut c = c.borrow_mut();
            c.pan_x = vp_w * 0.5 - target_wx * c.zoom;
            c.pan_y = vp_h * 0.5 - target_wy * c.zoom;
        });
        s_jump.update(cx, |_, cx| cx.notify());
    })
}

#[allow(clippy::too_many_arguments)]
fn bottom_tools(
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    shapes: &HashMap<String, Shape>,
    zoom: f32,
    can_undo: bool,
    can_redo: bool,
    live_overlay: bool,
    show_minimap: bool,
    confirm_reset: bool,
) -> Div {
    let mut pill = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .p_1()
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(theme.hairline_strong)
        .bg(theme.card)
        .shadow_md();

    let s_undo = store.clone();
    pill = pill.child(icon_button(
        theme,
        if can_undo {
            ButtonVariant::Ghost
        } else {
            ButtonVariant::Ghost
        },
        ButtonSize::IconSmall,
        Icon::ChevronLeft,
        move |_, _, cx| {
            if can_undo {
                undo_graph(&s_undo, cx);
            }
        },
    ));

    let s_redo = store.clone();
    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::ChevronRight,
        move |_, _, cx| {
            if can_redo {
                redo_graph(&s_redo, cx);
            }
        },
    ));

    // Zoom controls
    let s_zout = store.clone();
    let s_z100 = store.clone();
    let s_zin = store.clone();
    let s_fit = store.clone();
    let g_fit = graph.clone();
    let shapes_fit: HashMap<String, (f32, f32)> = shapes
        .iter()
        .map(|(k, v)| (k.clone(), (CARD_W, v.height)))
        .collect();

    pill = pill
        .child(button(
            theme,
            ButtonVariant::Ghost,
            ButtonSize::ExtraSmall,
            "-",
            move |_, _, cx| {
                CANVAS.with(|c| {
                    let mut c = c.borrow_mut();
                    c.zoom = (c.zoom - 0.15).clamp(0.45, 1.6);
                });
                s_zout.update(cx, |_, cx| cx.notify());
            },
        ))
        .child(
            div()
                .id(next_id())
                .px_2()
                .h(px(28.0))
                .flex()
                .items_center()
                .rounded(px(RADIUS_SM))
                .font_family(FONT_MONO)
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .hover(|s| s.bg(theme.accent))
                .cursor_pointer()
                .child(format!("{}%", (zoom * 100.0).round() as i32))
                .on_click(move |_, _, cx| {
                    CANVAS.with(|c| {
                        let mut c = c.borrow_mut();
                        c.zoom = 1.0;
                    });
                    s_z100.update(cx, |_, cx| cx.notify());
                }),
        )
        .child(button(
            theme,
            ButtonVariant::Ghost,
            ButtonSize::ExtraSmall,
            "+",
            move |_, _, cx| {
                CANVAS.with(|c| {
                    let mut c = c.borrow_mut();
                    c.zoom = (c.zoom + 0.15).clamp(0.45, 1.6);
                });
                s_zin.update(cx, |_, cx| cx.notify());
            },
        ))
        .child(button(
            theme,
            ButtonVariant::Outline,
            ButtonSize::ExtraSmall,
            "Fit",
            move |_, _, cx| {
                CANVAS.with(|c| {
                    let mut c = c.borrow_mut();
                    let vp_w = c.viewport.2.max(640.0);
                    let vp_h = c.viewport.3.max(420.0);
                    // Recompute fit using lightweight size map
                    let mut min_x = f32::INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    let by_id: HashMap<String, &GraphNode> =
                        g_fit.nodes.iter().map(|n| (n.id.clone(), n)).collect();
                    for node in &g_fit.nodes {
                        let (wx, wy) = effective_world_pos(node, &by_id, None);
                        let (w, h) = if matches!(node.data, GraphNodeData::Frame { .. }) {
                            (
                                node.width.unwrap_or(560.0) as f32,
                                node.height.unwrap_or(320.0) as f32,
                            )
                        } else {
                            shapes_fit.get(&node.id).copied().unwrap_or((CARD_W, 140.0))
                        };
                        min_x = min_x.min(wx as f32);
                        min_y = min_y.min(wy as f32);
                        max_x = max_x.max(wx as f32 + w);
                        max_y = max_y.max(wy as f32 + h);
                    }
                    if min_x.is_finite() {
                        let sw = (max_x - min_x).max(160.0);
                        let sh = (max_y - min_y).max(120.0);
                        let z = ((vp_w - 64.0) / sw).min((vp_h - 64.0) / sh).clamp(0.45, 1.1);
                        c.zoom = z;
                        c.pan_x = (vp_w - sw * z) * 0.5 - min_x * z;
                        c.pan_y = (vp_h - sh * z) * 0.5 - min_y * z;
                    }
                });
                s_fit.update(cx, |_, cx| cx.notify());
            },
        ));

    // Auto-layout
    let s_lay = store.clone();
    let g_lay = graph.clone();
    pill = pill.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::ExtraSmall,
        Some(Icon::Waypoints),
        "Auto-layout",
        move |_, _, cx| {
            let next = auto_layout(&g_lay);
            CANVAS.with(|c| c.borrow_mut().initialized_fit = false);
            s_lay.update(cx, |s, cx| commit_graph(s, next, false, cx));
        },
    ));

    // Live overlay toggle
    let s_live = store.clone();
    pill = pill.child(icon_button(
        theme,
        if live_overlay {
            ButtonVariant::Secondary
        } else {
            ButtonVariant::Ghost
        },
        ButtonSize::IconSmall,
        Icon::Activity,
        move |_, _, cx| {
            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                c.live_overlay = !c.live_overlay;
            });
            s_live.update(cx, |_, cx| cx.notify());
        },
    ));

    // MiniMap toggle
    let s_mm = store.clone();
    pill = pill.child(icon_button(
        theme,
        if show_minimap {
            ButtonVariant::Secondary
        } else {
            ButtonVariant::Ghost
        },
        ButtonSize::IconSmall,
        Icon::Monitor,
        move |_, _, cx| {
            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                c.show_minimap = !c.show_minimap;
            });
            s_mm.update(cx, |_, cx| cx.notify());
        },
    ));

    // Refresh
    let s_ref = store.clone();
    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::RefreshCw,
        move |_, _, cx| {
            s_ref.update(cx, |s, cx| s.refresh(cx));
        },
    ));

    // Two-click Reset guard
    let s_rst = store.clone();
    pill = pill.child(button_with_icon(
        theme,
        if confirm_reset {
            ButtonVariant::Destructive
        } else {
            ButtonVariant::Outline
        },
        ButtonSize::ExtraSmall,
        Some(Icon::RotateCw),
        if confirm_reset {
            "Confirm reset?"
        } else {
            "Reset"
        },
        move |_, _, cx| {
            let confirmed = CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                if c.confirm_reset {
                    c.confirm_reset = false;
                    true
                } else {
                    c.confirm_reset = true;
                    false
                }
            });
            if confirmed {
                CANVAS.with(|c| {
                    let mut c = c.borrow_mut();
                    c.selected_node_id = None;
                    c.selected_edge_id = None;
                    c.initialized_fit = false;
                });
                s_rst.update(cx, |s, cx| s.command::<Value>("reset_graph", json!({}), cx));
            } else {
                s_rst.update(cx, |_, cx| cx.notify());
            }
        },
    ));

    pill.absolute().right(px(16.0)).bottom(px(16.0))
}

fn split_button(
    theme: &Theme,
    mark: Icon,
    label: &str,
    trailing: Icon,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    div()
        .id(next_id())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(RADIUS_MD))
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .text_size(px(12.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(|s| s.bg(theme.muted))
        .child(icon(mark, 15.0, theme.foreground))
        .child(label.to_string())
        .child(icon(trailing, 14.0, theme.muted_foreground))
        .on_click(on_click)
}

fn menu_item(
    theme: &Theme,
    mark: Option<Icon>,
    label: &str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let mut row = div()
        .id(next_id())
        .flex()
        .items_center()
        .gap_2()
        .min_h(px(30.0))
        .px_2()
        .py_1()
        .rounded(px(RADIUS_SM))
        .text_size(px(12.0))
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(|s| s.bg(theme.accent));
    if let Some(mark) = mark {
        row = row.child(icon(mark, 14.0, theme.muted_foreground));
    }
    row.child(div().flex_1().min_w_0().truncate().child(label.to_string()))
        .on_click(on_click)
}

fn menu_panel(theme: &Theme, items: Vec<gpui::Stateful<Div>>, width: f32) -> Div {
    let mut panel = div()
        .flex()
        .flex_col()
        .w(px(width))
        .p_1()
        .rounded(px(RADIUS_MD))
        .bg(theme.elevated)
        .border_1()
        .border_color(theme.hairline_strong)
        .shadow_lg();
    for item in items {
        panel = panel.child(item);
    }
    panel
}

fn problems_menu(
    store: &Entity<Store>,
    theme: &Theme,
    problems: &[Problem],
    world_places: &HashMap<String, (f32, f32)>,
) -> Div {
    if problems.is_empty() {
        return menu_panel(
            theme,
            vec![menu_item(theme, Some(Icon::ShieldCheck), "All wired paths are valid", |_, _, _| {})],
            260.0,
        );
    }
    let mut items = Vec::new();
    for prob in problems.iter().take(12) {
        let s_jump = store.clone();
        let nid = prob.node_id.clone();
        let pos = nid.as_ref().and_then(|id| world_places.get(id).copied());
        items.push(menu_item(
            theme,
            Some(Icon::AlertCircle),
            &prob.message,
            move |_, _, cx| {
                CANVAS.with(|c| {
                    let mut c = c.borrow_mut();
                    c.open_menu = None;
                    if let Some(id) = nid.clone() {
                        c.selected_node_id = Some(id);
                    }
                    if let Some((wx, wy)) = pos {
                        let (_, _, vp_w, vp_h) = c.viewport;
                        c.pan_x = vp_w * 0.45 - (wx + CARD_W * 0.5) * c.zoom;
                        c.pan_y = vp_h * 0.45 - (wy + 80.0) * c.zoom;
                    }
                });
                s_jump.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    menu_panel(theme, items, 300.0)
}

fn add_node_menu(
    store: &Entity<Store>,
    theme: &Theme,
    spot_override: Option<(f64, f64)>,
) -> Div {
    let mut items = Vec::new();

    let s = store.clone();
    items.push(menu_item(theme, Some(Icon::Network), "Setup (input endpoint)", move |_, _, cx| {
        CANVAS.with(|c| c.borrow_mut().open_menu = None);
        let spot = spot_override;
        run::<Setup, _>(
            &s,
            "create_setup",
            json!({ "name": "New Input", "mixedPort": 12442, "httpPort": 12443 }),
            move |store, setup, cx| {
                let mut graph = store
                    .bootstrap
                    .as_ref()
                    .map(|b| b.graph.clone())
                    .unwrap_or_default();
                let (x, y) = spot.unwrap_or_else(|| free_spot(&graph));
                let nid = unique_id("setup");
                graph.nodes.push(GraphNode {
                    id: nid.clone(),
                    x,
                    y,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: setup.id.clone(),
                        label: Some(setup.name),
                        listen_host: Some(setup.listen_host),
                        mixed_port: Some(setup.mixed_port),
                        http_port: Some(setup.http_port),
                    },
                });
                CANVAS.with(|c| c.borrow_mut().selected_node_id = Some(nid));
                commit_graph(store, graph, false, cx);
            },
            cx,
        );
    }));

    for (icon_m, lbl, make) in [
        (
            Icon::Users,
            "Group (pool selector)",
            (|_: &Store| GraphNodeData::Group {
                group_id: None,
                name: "New Group".to_string(),
                group_kind: GroupKind::UrlTest,
                active_fingerprint: None,
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::FolderSync,
            "Profile / Subscription",
            (|s: &Store| GraphNodeData::Subscription {
                profile_id: s
                    .bootstrap
                    .as_ref()
                    .and_then(|b| b.profiles.first().map(|p| p.id.clone()))
                    .unwrap_or_default(),
                selection_mode: SubscriptionSelectionMode::Auto,
                active_node_id: None,
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::Server,
            "Single Server",
            (|s: &Store| GraphNodeData::Server {
                profile_id: s
                    .bootstrap
                    .as_ref()
                    .and_then(|b| b.profiles.first().map(|p| p.id.clone()))
                    .unwrap_or_default(),
                fingerprint: String::new(),
                label: Some("Single Server".to_string()),
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::ShieldCheck,
            "Cloudflare WARP hop",
            (|_: &Store| GraphNodeData::Warp {
                label: Some("Cloudflare WARP".to_string()),
                endpoint_host: None,
                endpoint_port: None,
                mtu: None,
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::Route,
            "Router (split rules)",
            (|_: &Store| GraphNodeData::Router {
                label: Some("Router".to_string()),
                region_preset: RegionPreset::BypassLan,
                bypass_lan: true,
                rules: Vec::new(),
                branches: Vec::new(),
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::Waypoints,
            "Balancer",
            (|_: &Store| GraphNodeData::Balancer {
                label: Some("Balancer".to_string()),
                strategy: BalancerStrategy::RoundRobin,
                interval_secs: None,
                tolerance_ms: None,
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::Globe,
            "DNS (Custom / Fake-IP)",
            (|_: &Store| GraphNodeData::Dns {
                label: Some("Custom DNS".to_string()),
                remote_dns: Some("https://1.1.1.1/dns-query".to_string()),
                direct_dns: Some("1.1.1.1".to_string()),
                fake_ip: false,
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::Ban,
            "Block / Sinkhole",
            (|_: &Store| GraphNodeData::Block {
                label: Some("Sinkhole Block".to_string()),
                response: Some("reject".to_string()),
            }) as fn(&Store) -> GraphNodeData,
        ),
        (
            Icon::Workflow,
            "Frame (group box)",
            (|_: &Store| GraphNodeData::Frame {
                label: "Routing Group".to_string(),
                note: None,
                tone: Some("neutral".to_string()),
                collapsed: false,
            }) as fn(&Store) -> GraphNodeData,
        ),
    ] {
        let s_add = store.clone();
        items.push(menu_item(theme, Some(icon_m), lbl, move |_, _, cx| {
            CANVAS.with(|c| c.borrow_mut().open_menu = None);
            s_add.update(cx, |s, cx| {
                let mut graph = s
                    .bootstrap
                    .as_ref()
                    .map(|b| b.graph.clone())
                    .unwrap_or_default();
                let data = make(s);
                let is_frame = matches!(data, GraphNodeData::Frame { .. });
                let (x, y) = spot_override.unwrap_or_else(|| free_spot(&graph));
                let nid = unique_id(if is_frame { "frame" } else { "node" });
                graph.nodes.push(GraphNode {
                    id: nid.clone(),
                    x,
                    y,
                    width: if is_frame { Some(560.0) } else { None },
                    height: if is_frame { Some(320.0) } else { None },
                    parent_id: None,
                    data,
                });
                CANVAS.with(|c| c.borrow_mut().selected_node_id = Some(nid));
                commit_graph(s, graph, false, cx);
            });
        }));
    }

    menu_panel(theme, items, 232.0)
}

fn templates_menu(
    store: &Entity<Store>,
    theme: &Theme,
    profiles: &[Profile],
    groups: &[GroupView],
) -> Div {
    let mut items = Vec::new();
    for (key, lbl, mark) in [
        (
            "streaming",
            "Streaming Unblocker (Router + Sub + WARP)",
            Icon::Route,
        ),
        ("doubleHop", "Double-Hop Privacy", Icon::ShieldCheck),
        ("failover", "Failover Multi-Sub", Icon::Waypoints),
        ("adblockDns", "Ad-Block + Split DNS", Icon::Ban),
    ] {
        let s_tpl = store.clone();
        let profs = profiles.to_vec();
        let grps = groups.to_vec();
        let key_s = key.to_string();
        items.push(menu_item(theme, Some(mark), lbl, move |_, _, cx| {
            CANVAS.with(|c| c.borrow_mut().open_menu = None);
            apply_template(&s_tpl, &key_s, profs.clone(), grps.clone(), cx);
        }));
    }
    menu_panel(theme, items, 290.0)
}

fn more_menu(store: &Entity<Store>, theme: &Theme, graph: &RoutingGraph) -> Div {
    let mut items = Vec::new();

    let s_pop = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Workflow),
        "Load missing setups onto canvas",
        move |_, _, cx| {
            CANVAS.with(|c| c.borrow_mut().open_menu = None);
            s_pop.update(cx, |s, cx| populate_missing_setups(s, cx));
        },
    ));

    let g_copy = graph.clone();
    let s_copy = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Copy),
        "Copy graph JSON",
        move |_, _, cx| {
            CANVAS.with(|c| c.borrow_mut().open_menu = None);
            let txt = serde_json::to_string_pretty(&g_copy).unwrap_or_default();
            cx.write_to_clipboard(ClipboardItem::new_string(txt));
            s_copy.update(cx, |s, cx| {
                s.toast_auto("Graph JSON copied".to_string(), ToastKind::Success, cx);
            });
        },
    ));

    let g_exp = graph.clone();
    let s_exp = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Download),
        "Export graph JSON...",
        move |_, _, cx| {
            CANVAS.with(|c| c.borrow_mut().open_menu = None);
            let dir = dirs::download_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let rx = cx.prompt_for_new_path(&dir, Some("lumina-graph.json"));
            let json_txt = serde_json::to_string_pretty(&g_exp).unwrap_or_default();
            let s_done = s_exp.clone();
            cx.spawn(async move |cx| {
                if let Ok(Ok(Some(path))) = rx.await {
                    let res = std::fs::write(&path, json_txt);
                    let _ = s_done.update(cx, |s, cx| match res {
                        Ok(_) => s.toast_auto("Graph exported".to_string(), ToastKind::Success, cx),
                        Err(e) => s.toast_auto(format!("Export failed: {e}"), ToastKind::Error, cx),
                    });
                }
            })
            .detach();
        },
    ));

    let s_imp = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Upload),
        "Import graph JSON...",
        move |_, _, cx| {
            CANVAS.with(|c| c.borrow_mut().open_menu = None);
            let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Select exported graph JSON".into()),
            });
            let s_done = s_imp.clone();
            cx.spawn(async move |cx| {
                if let Ok(Ok(Some(mut paths))) = rx.await {
                    let Some(path) = paths.pop() else { return };
                    let text = std::fs::read_to_string(&path);
                    let _ = s_done.update(cx, |s, cx| match text {
                        Ok(body) => match serde_json::from_str::<RoutingGraph>(&body) {
                            Ok(parsed) => {
                                CANVAS.with(|c| c.borrow_mut().initialized_fit = false);
                                commit_graph(s, parsed, false, cx);
                                s.toast_auto("Graph imported".to_string(), ToastKind::Success, cx);
                            }
                            Err(e) => {
                                s.toast_auto(format!("Invalid graph JSON: {e}"), ToastKind::Error, cx)
                            }
                        },
                        Err(e) => s.toast_auto(format!("Read error: {e}"), ToastKind::Error, cx),
                    });
                }
            })
            .detach();
        },
    ));

    menu_panel(theme, items, 240.0)
}

fn context_menu(
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    shapes: &HashMap<String, Shape>,
    spot_world: (f64, f64),
) -> Div {
    let mut items = Vec::new();
    // Nested quick actions + Add node items at context world point
    let s_lay = store.clone();
    let g_lay = graph.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Waypoints),
        "Auto-layout graph",
        move |_, _, cx| {
            CANVAS.with(|c| c.borrow_mut().open_menu = None);
            let next = auto_layout(&g_lay);
            s_lay.update(cx, |s, cx| commit_graph(s, next, false, cx));
        },
    ));
    let s_fit = store.clone();
    let g_fit = graph.clone();
    let shapes_f: HashMap<String, (f32, f32)> = shapes
        .iter()
        .map(|(k, v)| (k.clone(), (CARD_W, v.height)))
        .collect();
    items.push(menu_item(
        theme,
        Some(Icon::Monitor),
        "Fit graph to view",
        move |_, _, cx| {
            CANVAS.with(|c| {
                let mut c = c.borrow_mut();
                c.open_menu = None;
                let vp_w = c.viewport.2.max(640.0);
                let vp_h = c.viewport.3.max(420.0);
                let by_id: HashMap<String, &GraphNode> =
                    g_fit.nodes.iter().map(|n| (n.id.clone(), n)).collect();
                let mut min_x = f32::INFINITY;
                let mut min_y = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                let mut max_y = f32::NEG_INFINITY;
                for n in &g_fit.nodes {
                    let (wx, wy) = effective_world_pos(n, &by_id, None);
                    let (w, h) = shapes_f.get(&n.id).copied().unwrap_or((CARD_W, 140.0));
                    min_x = min_x.min(wx as f32);
                    min_y = min_y.min(wy as f32);
                    max_x = max_x.max(wx as f32 + w);
                    max_y = max_y.max(wy as f32 + h);
                }
                if min_x.is_finite() {
                    let sw = (max_x - min_x).max(160.0);
                    let sh = (max_y - min_y).max(120.0);
                    let z = ((vp_w - 64.0) / sw).min((vp_h - 64.0) / sh).clamp(0.45, 1.1);
                    c.zoom = z;
                    c.pan_x = (vp_w - sw * z) * 0.5 - min_x * z;
                    c.pan_y = (vp_h - sh * z) * 0.5 - min_y * z;
                }
            });
            s_fit.update(cx, |_, cx| cx.notify());
        },
    ));

    let add_panel = add_node_menu(store, theme, Some(spot_world));
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(menu_panel(theme, items, 232.0))
        .child(add_panel)
}

struct Problem {
    severity: &'static str,
    node_id: Option<String>,
    message: String,
}

fn check_graph(
    graph: &RoutingGraph,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
) -> Vec<Problem> {
    let mut list = Vec::new();
    let setups_by_id: HashSet<&str> = setups.iter().map(|s| s.setup.id.as_str()).collect();
    let profiles_by_id: HashSet<&str> = profiles.iter().map(|p| p.id.as_str()).collect();
    let groups_by_id: HashSet<&str> = groups.iter().map(|g| g.group.id.as_str()).collect();

    for node in &graph.nodes {
        match &node.data {
            GraphNodeData::Setup { setup_id, .. } => {
                if !setups_by_id.contains(setup_id.as_str()) {
                    list.push(Problem {
                        severity: "error",
                        node_id: Some(node.id.clone()),
                        message: "Setup node references deleted setup".to_string(),
                    });
                }
                if !graph
                    .edges
                    .iter()
                    .any(|e| e.source == node.id && e.kind == GraphEdgeKind::Traffic)
                {
                    list.push(Problem {
                        severity: "warning",
                        node_id: Some(node.id.clone()),
                        message: "Setup has no outgoing traffic wire".to_string(),
                    });
                }
            }
            GraphNodeData::Subscription { profile_id, .. }
            | GraphNodeData::Server { profile_id, .. } => {
                if !profiles_by_id.contains(profile_id.as_str()) {
                    list.push(Problem {
                        severity: "error",
                        node_id: Some(node.id.clone()),
                        message: "Node references missing profile".to_string(),
                    });
                }
            }
            GraphNodeData::Group {
                group_id: Some(gid),
                ..
            } => {
                if !groups_by_id.contains(gid.as_str()) {
                    list.push(Problem {
                        severity: "warning",
                        node_id: Some(node.id.clone()),
                        message: "Group ID no longer exists in store".to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    list
}

fn populate_missing_setups(store: &mut Store, cx: &mut Context<Store>) {
    let Some(bs) = &store.bootstrap else { return };
    let mut graph = bs.graph.clone();
    let existing_setup_ids: HashSet<String> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.data {
            GraphNodeData::Setup { setup_id, .. } => Some(setup_id.clone()),
            _ => None,
        })
        .collect();

    let mut y = free_spot(&graph).1;
    let first_prof = bs.profiles.first().map(|p| p.id.clone()).unwrap_or_default();
    let first_grp = bs.groups.first().map(|g| g.group.id.clone());

    for sv in &bs.setups {
        if existing_setup_ids.contains(&sv.setup.id) {
            continue;
        }
        let sid = unique_id("setup");
        let gid = unique_id("group");
        let pid = unique_id("sub");
        graph.nodes.push(GraphNode {
            id: sid.clone(),
            x: 64.0,
            y,
            width: None,
            height: None,
            parent_id: None,
            data: GraphNodeData::Setup {
                setup_id: sv.setup.id.clone(),
                label: Some(sv.setup.name.clone()),
                listen_host: Some(sv.setup.listen_host.clone()),
                mixed_port: Some(sv.setup.mixed_port),
                http_port: Some(sv.setup.http_port),
            },
        });
        graph.nodes.push(GraphNode {
            id: gid.clone(),
            x: 380.0,
            y,
            width: None,
            height: None,
            parent_id: None,
            data: GraphNodeData::Group {
                group_id: first_grp.clone(),
                name: sv.active_group_name.clone().unwrap_or_else(|| "Auto".to_string()),
                group_kind: GroupKind::UrlTest,
                active_fingerprint: None,
            },
        });
        graph.nodes.push(GraphNode {
            id: pid.clone(),
            x: 700.0,
            y,
            width: None,
            height: None,
            parent_id: None,
            data: GraphNodeData::Subscription {
                profile_id: first_prof.clone(),
                selection_mode: SubscriptionSelectionMode::Auto,
                active_node_id: None,
            },
        });
        graph.edges.push(GraphEdge {
            id: unique_id("e"),
            source: sid,
            source_handle: "out".to_string(),
            target: gid.clone(),
            target_handle: "in".to_string(),
            kind: GraphEdgeKind::Traffic,
        });
        graph.edges.push(GraphEdge {
            id: unique_id("e"),
            source: pid,
            source_handle: "pool".to_string(),
            target: gid,
            target_handle: "members".to_string(),
            kind: GraphEdgeKind::Member,
        });
        y += 260.0;
    }

    commit_graph(store, graph, false, cx);
}

fn free_spot(graph: &RoutingGraph) -> (f64, f64) {
    let lowest = graph
        .nodes
        .iter()
        .filter(|n| n.parent_id.is_none())
        .map(|n| n.y)
        .fold(48.0_f64, |acc, y| acc.max(y));
    (64.0, snap(lowest + 220.0))
}

fn unique_id(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    format!("{prefix}-{:x}-{count}", ts & 0xffff_ffff)
}

fn run<T, F>(store: &Entity<Store>, cmd: &str, args: Value, then: F, cx: &mut App)
where
    T: DeserializeOwned + Send + 'static,
    F: FnOnce(&mut Store, T, &mut Context<Store>) + Send + 'static,
{
    let client = store.read(cx).client.clone();
    let entity = store.clone();
    let cmd = cmd.to_string();
    cx.spawn(async move |cx| {
        let answer = cx
            .background_executor()
            .spawn(async move { client.command::<T>(&cmd, args) })
            .await;
        entity.update(cx, |store, cx| {
            if let Ok(answer) = answer {
                then(store, answer, cx);
            }
            store.refresh(cx);
            cx.notify();
        });
    })
    .detach();
}

/// Sugiyama-style topological layout respecting frames and member pools.
fn auto_layout(graph: &RoutingGraph) -> RoutingGraph {
    let mut next = graph.clone();
    // Detach frames temporarily or lay out non-frame nodes, then resize enclosing frames!
    let mut depth: HashMap<String, usize> = HashMap::new();
    for _ in 0..=graph.nodes.len() {
        let mut changed = false;
        for edge in &graph.edges {
            if edge.kind == GraphEdgeKind::Traffic {
                let d = depth.get(&edge.source).copied().unwrap_or(0) + 1;
                if depth.get(&edge.target).copied().unwrap_or(0) < d {
                    depth.insert(edge.target.clone(), d);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    // Member source nodes sit right below or one step after their target group
    for edge in &graph.edges {
        if edge.kind == GraphEdgeKind::Member {
            let td = depth.get(&edge.target).copied().unwrap_or(1);
            depth.entry(edge.source.clone()).or_insert(td);
        }
    }

    let mut rows: HashMap<usize, usize> = HashMap::new();
    let mut non_frame: Vec<GraphNode> = next
        .nodes
        .iter()
        .filter(|n| !matches!(n.data, GraphNodeData::Frame { .. }))
        .cloned()
        .collect();
    non_frame.sort_by(|a, b| {
        let da = depth.get(&a.id).copied().unwrap_or(0);
        let db = depth.get(&b.id).copied().unwrap_or(0);
        da.cmp(&db)
            .then_with(|| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut world_pos: HashMap<String, (f64, f64)> = HashMap::new();
    for n in &non_frame {
        let lvl = depth.get(&n.id).copied().unwrap_or(0);
        let row = rows.entry(lvl).or_insert(0);
        let wx = lvl as f64 * 320.0 + 64.0;
        let wy = *row as f64 * 230.0 + 64.0;
        *row += 1;
        world_pos.insert(n.id.clone(), (wx, wy));
    }

    // Reposition frames to wrap their children, then compute child relative coordinates
    let frame_ids: Vec<String> = next
        .nodes
        .iter()
        .filter(|n| matches!(n.data, GraphNodeData::Frame { .. }))
        .map(|n| n.id.clone())
        .collect();
    for fid in &frame_ids {
        let children: Vec<(f64, f64)> = next
            .nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(fid.as_str()))
            .filter_map(|n| world_pos.get(&n.id).copied())
            .collect();
        if children.is_empty() {
            continue;
        }
        let min_x = children.iter().map(|c| c.0).fold(f64::INFINITY, f64::min) - 32.0;
        let min_y = children.iter().map(|c| c.1).fold(f64::INFINITY, f64::min) - 48.0;
        let max_x =
            children.iter().map(|c| c.0).fold(f64::NEG_INFINITY, f64::max) + CARD_W as f64 + 32.0;
        let max_y =
            children.iter().map(|c| c.1).fold(f64::NEG_INFINITY, f64::max) + 210.0 + 32.0;
        if let Some(frame) = next.nodes.iter_mut().find(|n| &n.id == fid) {
            frame.x = snap(min_x);
            frame.y = snap(min_y);
            frame.width = Some(snap((max_x - min_x).max(360.0)));
            frame.height = Some(snap((max_y - min_y).max(240.0)));
        }
    }

    let frame_origins: HashMap<String, (f64, f64)> = next
        .nodes
        .iter()
        .filter(|n| matches!(n.data, GraphNodeData::Frame { .. }))
        .map(|n| (n.id.clone(), (n.x, n.y)))
        .collect();

    for n in &mut next.nodes {
        if matches!(n.data, GraphNodeData::Frame { .. }) {
            continue;
        }
        if let Some((wx, wy)) = world_pos.get(&n.id).copied() {
            if let Some((fx, fy)) = n.parent_id.as_ref().and_then(|pid| frame_origins.get(pid)) {
                n.x = snap(wx - fx);
                n.y = snap(wy - fy);
            } else {
                n.x = snap(wx);
                n.y = snap(wy);
            }
        }
    }

    next
}

fn apply_template(
    store: &Entity<Store>,
    template: &str,
    profiles: Vec<Profile>,
    groups: Vec<GroupView>,
    cx: &mut App,
) {
    let label = match template {
        "streaming" => "Streaming Unblocker",
        "doubleHop" => "Double-Hop Privacy",
        "failover" => "Failover Multi-Sub",
        _ => "Ad-Block + Split DNS",
    }
    .to_string();
    let port = 12440 + profiles.len() as u16 * 2;
    let template = template.to_string();

    run::<Setup, _>(
        store,
        "create_setup",
        json!({ "name": label, "mixedPort": port, "httpPort": port + 1 }),
        move |store, setup, cx| {
            let mut graph = store
                .bootstrap
                .as_ref()
                .map(|b| b.graph.clone())
                .unwrap_or_default();
            let profile_id = profiles.first().map(|p| p.id.clone()).unwrap_or_default();
            let second_profile_id = profiles
                .get(1)
                .map(|p| p.id.clone())
                .unwrap_or_else(|| profile_id.clone());
            let group_id = groups.first().map(|g| g.group.id.clone());
            let group_name = groups
                .first()
                .map(|g| g.group.name.clone())
                .unwrap_or_else(|| "Auto Fastest".to_string());

            let (_, base_y) = free_spot(&graph);
            let frame = unique_id("frame");
            let setup_node = unique_id("setup");
            let mut nodes = vec![
                GraphNode {
                    id: frame.clone(),
                    x: 64.0,
                    y: base_y,
                    width: Some(1240.0),
                    height: Some(520.0),
                    parent_id: None,
                    data: GraphNodeData::Frame {
                        label: label.clone(),
                        note: Some(format!("SOCKS :{}", setup.mixed_port)),
                        tone: Some("primary".to_string()),
                        collapsed: false,
                    },
                },
                GraphNode {
                    id: setup_node.clone(),
                    x: 32.0,
                    y: 64.0,
                    width: None,
                    height: None,
                    parent_id: Some(frame.clone()),
                    data: GraphNodeData::Setup {
                        setup_id: setup.id.clone(),
                        label: Some(label.clone()),
                        listen_host: Some(setup.listen_host.clone()),
                        mixed_port: Some(setup.mixed_port),
                        http_port: Some(setup.http_port),
                    },
                },
            ];
            let mut edges = Vec::new();
            let mut push_edge =
                |from: &str, from_handle: &str, to: &str, to_handle: &str, kind| {
                    edges.push(GraphEdge {
                        id: unique_id("e"),
                        source: from.to_string(),
                        source_handle: from_handle.to_string(),
                        target: to.to_string(),
                        target_handle: to_handle.to_string(),
                        kind,
                    });
                };

            match template.as_str() {
                "streaming" => {
                    let router = unique_id("router");
                    let group = unique_id("group");
                    let subscription = unique_id("sub");
                    let warp = unique_id("warp");
                    nodes.push(GraphNode {
                        id: router.clone(),
                        x: 340.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Router {
                            label: Some("Bypass LAN".to_string()),
                            region_preset: RegionPreset::BypassLan,
                            bypass_lan: true,
                            rules: Vec::new(),
                            branches: Vec::new(),
                        },
                    });
                    nodes.push(GraphNode {
                        id: group.clone(),
                        x: 660.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Group {
                            group_id: group_id.clone(),
                            name: group_name.clone(),
                            group_kind: GroupKind::UrlTest,
                            active_fingerprint: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: subscription.clone(),
                        x: 660.0,
                        y: 270.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Subscription {
                            profile_id: profile_id.clone(),
                            selection_mode: SubscriptionSelectionMode::Auto,
                            active_node_id: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: warp.clone(),
                        x: 960.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Warp {
                            label: Some("Cloudflare WARP".to_string()),
                            endpoint_host: None,
                            endpoint_port: None,
                            mtu: None,
                        },
                    });
                    push_edge(&setup_node, "out", &router, "in", GraphEdgeKind::Traffic);
                    push_edge(&router, "default", &group, "in", GraphEdgeKind::Traffic);
                    push_edge(&subscription, "pool", &group, "members", GraphEdgeKind::Member);
                    push_edge(&group, "next", &warp, "in", GraphEdgeKind::Traffic);
                }
                "doubleHop" => {
                    let group = unique_id("group");
                    let sub = unique_id("sub");
                    let warp = unique_id("warp");
                    nodes.push(GraphNode {
                        id: group.clone(),
                        x: 340.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Group {
                            group_id: group_id.clone(),
                            name: "Entry Group".to_string(),
                            group_kind: GroupKind::UrlTest,
                            active_fingerprint: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: sub.clone(),
                        x: 340.0,
                        y: 270.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Subscription {
                            profile_id: profile_id.clone(),
                            selection_mode: SubscriptionSelectionMode::Auto,
                            active_node_id: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: warp.clone(),
                        x: 680.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Warp {
                            label: Some("Exit WARP".to_string()),
                            endpoint_host: None,
                            endpoint_port: None,
                            mtu: None,
                        },
                    });
                    push_edge(&setup_node, "out", &group, "in", GraphEdgeKind::Traffic);
                    push_edge(&sub, "pool", &group, "members", GraphEdgeKind::Member);
                    push_edge(&group, "next", &warp, "in", GraphEdgeKind::Traffic);
                }
                "failover" => {
                    let bal = unique_id("bal");
                    let g1 = unique_id("group");
                    let g2 = unique_id("group");
                    let s1 = unique_id("sub");
                    let s2 = unique_id("sub");
                    nodes.push(GraphNode {
                        id: bal.clone(),
                        x: 340.0,
                        y: 120.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Balancer {
                            label: Some("Failover".to_string()),
                            strategy: BalancerStrategy::Fallback,
                            interval_secs: Some(120),
                            tolerance_ms: Some(50),
                        },
                    });
                    nodes.push(GraphNode {
                        id: g1.clone(),
                        x: 660.0,
                        y: 48.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Group {
                            group_id: group_id.clone(),
                            name: "Primary Pool".to_string(),
                            group_kind: GroupKind::UrlTest,
                            active_fingerprint: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: g2.clone(),
                        x: 660.0,
                        y: 260.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Group {
                            group_id: None,
                            name: "Backup Pool".to_string(),
                            group_kind: GroupKind::UrlTest,
                            active_fingerprint: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: s1.clone(),
                        x: 960.0,
                        y: 48.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Subscription {
                            profile_id: profile_id.clone(),
                            selection_mode: SubscriptionSelectionMode::Auto,
                            active_node_id: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: s2.clone(),
                        x: 960.0,
                        y: 260.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Subscription {
                            profile_id: second_profile_id,
                            selection_mode: SubscriptionSelectionMode::Auto,
                            active_node_id: None,
                        },
                    });
                    push_edge(&setup_node, "out", &bal, "in", GraphEdgeKind::Traffic);
                    push_edge(&bal, "out", &g1, "in", GraphEdgeKind::Traffic);
                    push_edge(&bal, "out", &g2, "in", GraphEdgeKind::Traffic);
                    push_edge(&s1, "pool", &g1, "members", GraphEdgeKind::Member);
                    push_edge(&s2, "pool", &g2, "members", GraphEdgeKind::Member);
                }
                _ => {
                    let dns = unique_id("dns");
                    let router = unique_id("router");
                    let block = unique_id("block");
                    let group = unique_id("group");
                    let subscription = unique_id("sub");
                    nodes.push(GraphNode {
                        id: dns.clone(),
                        x: 320.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Dns {
                            label: Some("Fake-IP DNS".to_string()),
                            remote_dns: Some("https://1.1.1.1/dns-query".to_string()),
                            direct_dns: Some("1.1.1.1".to_string()),
                            fake_ip: true,
                        },
                    });
                    nodes.push(GraphNode {
                        id: router.clone(),
                        x: 620.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Router {
                            label: Some("Ad Filter".to_string()),
                            region_preset: RegionPreset::BypassLan,
                            bypass_lan: true,
                            branches: vec![GraphBranch {
                                id: "ads".to_string(),
                                label: "Ads".to_string(),
                            }],
                            rules: vec![GraphRouteRule {
                                id: unique_id("rule"),
                                enabled: true,
                                match_type: RuleMatchType::DomainSuffix,
                                value: "doubleclick.net".to_string(),
                                target: "ads".to_string(),
                                note: Some("Block ads".to_string()),
                            }],
                        },
                    });
                    nodes.push(GraphNode {
                        id: block.clone(),
                        x: 940.0,
                        y: 260.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Block {
                            label: Some("Sinkhole".to_string()),
                            response: Some("reject".to_string()),
                        },
                    });
                    nodes.push(GraphNode {
                        id: group.clone(),
                        x: 940.0,
                        y: 48.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Group {
                            group_id: group_id.clone(),
                            name: group_name.clone(),
                            group_kind: GroupKind::UrlTest,
                            active_fingerprint: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: subscription.clone(),
                        x: 620.0,
                        y: 280.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Subscription {
                            profile_id,
                            selection_mode: SubscriptionSelectionMode::Auto,
                            active_node_id: None,
                        },
                    });
                    push_edge(&setup_node, "out", &dns, "in", GraphEdgeKind::Traffic);
                    push_edge(&dns, "out", &router, "in", GraphEdgeKind::Traffic);
                    push_edge(&router, "branch:ads", &block, "in", GraphEdgeKind::Traffic);
                    push_edge(&router, "default", &group, "in", GraphEdgeKind::Traffic);
                    push_edge(&subscription, "pool", &group, "members", GraphEdgeKind::Member);
                }
            }

            graph.nodes.extend(nodes);
            graph.edges.extend(edges);
            CANVAS.with(|c| c.borrow_mut().initialized_fit = false);
            commit_graph(store, graph, false, cx);
        },
        cx,
    );
}

