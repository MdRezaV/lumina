//! The right-hand NodeInspector panel and Setup Config JSON modal for `Setups`.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{div, prelude::*, px, App, ClipboardItem, Context, Div, Entity, FocusHandle};
use lumina_core::graph::{
    BalancerStrategy, GraphBranch, GraphEdge, GraphNodeData, GraphRouteRule, RoutingGraph,
    SubscriptionSelectionMode,
};
use lumina_core::models::{
    BootstrapState, GroupKind, ProxyProtocol, RegionPreset, RuleMatchType, Setup,
};
use serde_json::{json, Value};

use crate::app::format::display_name;
use crate::app::store::{Store, ToastKind};
use crate::theme::{Theme, FONT_MONO, RADIUS_MD, RADIUS_XL};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    badge, button, button_with_icon, icon_button, next_id, select_field, separator, switch,
    text_field, BadgeVariant, ButtonSize, ButtonVariant, SelectOption,
};

#[derive(Default)]
struct InspectorLocal {
    focus: HashMap<String, FocusHandle>,
    open_select: Option<String>,
    config_json: Option<String>,
}

thread_local! {
    static INSPECTOR_LOCAL: RefCell<InspectorLocal> = RefCell::new(InspectorLocal::default());
}

fn focus_for(key: &str, cx: &mut App) -> FocusHandle {
    INSPECTOR_LOCAL.with(|st| {
        st.borrow_mut()
            .focus
            .entry(key.to_string())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    })
}

pub type SaveGraphFn = fn(&mut Store, RoutingGraph, bool, &mut Context<Store>);

/// Renders the `NodeInspector` docked panel when a node is selected, plus any Config JSON modal.
pub fn render_inspector(
    store: &Entity<Store>,
    theme: &Theme,
    bootstrap: &BootstrapState,
    graph: &RoutingGraph,
    selected_id: &str,
    on_close: impl Fn(&mut Store, &mut Context<Store>) + Clone + 'static,
    on_select_node: impl Fn(String, &mut Store, &mut Context<Store>) + Clone + 'static,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Option<Div> {
    let node = graph.nodes.iter().find(|n| n.id == selected_id)?.clone();
    let open_select = INSPECTOR_LOCAL.with(|st| st.borrow().open_select.clone());

    let header_title = match &node.data {
        GraphNodeData::Setup { label, .. } => label
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Input Setup".to_string()),
        GraphNodeData::Group { name, .. } => name.clone(),
        GraphNodeData::Subscription { .. } => "Profile Pool".to_string(),
        GraphNodeData::Server { label, .. } => label.clone().unwrap_or_else(|| "Single Server".to_string()),
        GraphNodeData::Warp { label, .. } => label.clone().unwrap_or_else(|| "Cloudflare WARP".to_string()),
        GraphNodeData::Router { label, .. } => label.clone().unwrap_or_else(|| "Router".to_string()),
        GraphNodeData::Balancer { label, .. } => label.clone().unwrap_or_else(|| "Balancer".to_string()),
        GraphNodeData::Frame { label, .. } => label.clone(),
        GraphNodeData::Block { label, .. } => label.clone().unwrap_or_else(|| "Sinkhole / Block".to_string()),
        GraphNodeData::Dns { label, .. } => label.clone().unwrap_or_else(|| "DNS Resolver".to_string()),
    };

    let kind_tag = match &node.data {
        GraphNodeData::Setup { .. } => "Setup",
        GraphNodeData::Group { .. } => "Group",
        GraphNodeData::Subscription { .. } => "Profile",
        GraphNodeData::Server { .. } => "Server",
        GraphNodeData::Warp { .. } => "WARP",
        GraphNodeData::Router { .. } => "Router",
        GraphNodeData::Balancer { .. } => "Balancer",
        GraphNodeData::Frame { .. } => "Frame",
        GraphNodeData::Block { .. } => "Block",
        GraphNodeData::Dns { .. } => "DNS",
    };

    let s_close = store.clone();
    let cb_close = on_close.clone();

    let mut body = div()
        .flex()
        .flex_col()
        .gap_3()
        .p(px(14.0));

    // Kind-specific sections
    match &node.data {
        GraphNodeData::Setup {
            setup_id,
            label,
            listen_host,
            mixed_port,
            http_port,
        } => {
            body = render_setup_fields(
                body,
                store,
                theme,
                bootstrap,
                graph,
                &node.id,
                setup_id,
                label.as_deref(),
                listen_host.as_deref(),
                *mixed_port,
                *http_port,
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Group {
            group_id,
            name,
            group_kind,
            ..
        } => {
            body = render_group_fields(
                body,
                store,
                theme,
                bootstrap,
                graph,
                &node.id,
                group_id.as_deref(),
                name,
                group_kind.clone(),
                open_select.as_deref(),
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Subscription {
            profile_id,
            selection_mode,
            ..
        } => {
            body = render_subscription_fields(
                body,
                store,
                theme,
                bootstrap,
                graph,
                &node.id,
                profile_id,
                *selection_mode,
                open_select.as_deref(),
                on_save_graph,
            );
        }
        GraphNodeData::Server {
            profile_id,
            fingerprint,
            label,
        } => {
            body = render_server_fields(
                body,
                store,
                theme,
                bootstrap,
                graph,
                &node.id,
                profile_id,
                fingerprint,
                label.as_deref(),
                open_select.as_deref(),
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Warp {
            label,
            endpoint_host,
            endpoint_port,
            mtu,
        } => {
            body = render_warp_fields(
                body,
                store,
                theme,
                bootstrap,
                graph,
                &node.id,
                label.as_deref(),
                endpoint_host.as_deref(),
                *endpoint_port,
                *mtu,
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Router {
            label,
            region_preset,
            bypass_lan,
            rules,
            branches,
        } => {
            body = render_router_fields(
                body,
                store,
                theme,
                graph,
                &node.id,
                label.as_deref(),
                *region_preset,
                *bypass_lan,
                rules,
                branches,
                open_select.as_deref(),
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Balancer {
            label,
            strategy,
            interval_secs,
            tolerance_ms,
        } => {
            body = render_balancer_fields(
                body,
                store,
                theme,
                graph,
                &node.id,
                label.as_deref(),
                *strategy,
                *interval_secs,
                *tolerance_ms,
                open_select.as_deref(),
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Frame {
            label,
            note,
            tone,
            collapsed,
        } => {
            body = render_frame_fields(
                body,
                store,
                theme,
                graph,
                &node.id,
                label,
                note.as_deref(),
                tone.as_deref(),
                *collapsed,
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Block { label, response } => {
            body = render_block_fields(
                body,
                store,
                theme,
                graph,
                &node.id,
                label.as_deref(),
                response.as_deref(),
                open_select.as_deref(),
                on_save_graph,
                cx,
            );
        }
        GraphNodeData::Dns {
            label,
            remote_dns,
            direct_dns,
            fake_ip,
        } => {
            body = render_dns_fields(
                body,
                store,
                theme,
                graph,
                &node.id,
                label.as_deref(),
                remote_dns.as_deref(),
                direct_dns.as_deref(),
                *fake_ip,
                on_save_graph,
                cx,
            );
        }
    }

    // Inputs & Outputs connection list
    body = render_connections_section(
        body,
        store,
        theme,
        graph,
        &node.id,
        on_select_node,
        on_save_graph,
    );

    // Node actions footer (Detach from frame, Duplicate, Delete)
    let mut actions_row = div().flex().flex_wrap().items_center().gap_2().pt_2();
    if node.parent_id.is_some() {
        let s_det = store.clone();
        let mut next = graph.clone();
        if let Some((px_off, py_off)) = node.parent_id.as_ref().and_then(|pid| {
            graph.nodes.iter().find(|n| &n.id == pid).map(|p| (p.x, p.y))
        }) {
            if let Some(target) = next.nodes.iter_mut().find(|n| n.id == node.id) {
                target.x += px_off;
                target.y += py_off;
                target.parent_id = None;
            }
        }
        actions_row = actions_row.child(button(
            theme,
            ButtonVariant::Outline,
            ButtonSize::ExtraSmall,
            "Detach from frame",
            move |_, _, cx| {
                let g = next.clone();
                s_det.update(cx, |s, cx| on_save_graph(s, g, false, cx));
            },
        ));
    }

    if !matches!(node.data, GraphNodeData::Setup { .. }) {
        let s_dup = store.clone();
        let dup_node = node.clone();
        let g_dup = graph.clone();
        actions_row = actions_row.child(button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::ExtraSmall,
            Some(Icon::Copy),
            "Duplicate",
            move |_, _, cx| {
                let mut next = g_dup.clone();
                let mut copy = dup_node.clone();
                copy.id = format!("{}-copy-{}", copy.id, next.nodes.len());
                copy.x += 32.0;
                copy.y += 32.0;
                next.nodes.push(copy);
                s_dup.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ));
    }

    let s_del = store.clone();
    let del_id = node.id.clone();
    let g_del = graph.clone();
    let cb_after_del = on_close;
    actions_row = actions_row.child(button_with_icon(
        theme,
        ButtonVariant::Destructive,
        ButtonSize::ExtraSmall,
        Some(Icon::Trash2),
        "Delete node",
        move |_, _, cx| {
            let mut next = g_del.clone();
            next.nodes.retain(|n| n.id != del_id);
            next.edges
                .retain(|e| e.source != del_id && e.target != del_id);
            for n in &mut next.nodes {
                if n.parent_id.as_deref() == Some(del_id.as_str()) {
                    n.parent_id = None;
                }
            }
            let cb = cb_after_del.clone();
            s_del.update(cx, |s, cx| {
                on_save_graph(s, next, false, cx);
                cb(s, cx);
            });
        },
    ));

    body = body.child(separator(theme)).child(actions_row);

    Some(
        div()
            .w(px(336.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .min_w_0()
            .bg(theme.card)
            .border_l_1()
            .border_color(theme.hairline)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px(px(14.0))
                    .py_3()
                    .border_b_1()
                    .border_color(theme.hairline)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(badge(theme, BadgeVariant::Neutral, kind_tag))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child(header_title),
                            ),
                    )
                    .child(icon_button(
                        theme,
                        ButtonVariant::Ghost,
                        ButtonSize::IconSmall,
                        Icon::X,
                        move |_, _, cx| {
                            s_close.update(cx, |s, cx| cb_close(s, cx));
                        },
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .id(next_id())
                    .overflow_y_scroll()
                    .child(body),
            ),
    )
}

/// Optional Export Core Config JSON modal opened from Setup inspector.
pub fn render_config_modal(store: &Entity<Store>, theme: &Theme) -> Option<Div> {
    let json_text = INSPECTOR_LOCAL.with(|st| st.borrow().config_json.clone())?;
    let copy_text = json_text.clone();
    let s_copy = store.clone();
    let s_close = store.clone();
    let s_bg = store.clone();

    Some(
        div().absolute().inset_0().child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .bg(gpui::rgba(0x00000090))
                .id(next_id())
                .on_click(move |_, _, cx| {
                    INSPECTOR_LOCAL.with(|st| st.borrow_mut().config_json = None);
                    s_bg.update(cx, |_, cx| cx.notify());
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(640.0))
                        .max_w_full()
                        .max_h(px(580.0))
                        .rounded(px(RADIUS_XL))
                        .bg(theme.card)
                        .border_1()
                        .border_color(theme.hairline_strong)
                        .p_4()
                        .gap_3()
                        .id(next_id())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child("Generated Core Configuration JSON"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(button_with_icon(
                                            theme,
                                            ButtonVariant::Outline,
                                            ButtonSize::ExtraSmall,
                                            Some(Icon::Copy),
                                            "Copy JSON",
                                            move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_text.clone(),
                                                ));
                                                s_copy.update(cx, |s, cx| {
                                                    s.toast_auto(
                                                        "Copied config JSON".to_string(),
                                                        ToastKind::Success,
                                                        cx,
                                                    );
                                                });
                                            },
                                        ))
                                        .child(icon_button(
                                            theme,
                                            ButtonVariant::Ghost,
                                            ButtonSize::IconSmall,
                                            Icon::X,
                                            move |_, _, cx| {
                                                INSPECTOR_LOCAL
                                                    .with(|st| st.borrow_mut().config_json = None);
                                                s_close.update(cx, |_, cx| cx.notify());
                                            },
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .rounded(px(RADIUS_MD))
                                .border_1()
                                .border_color(theme.hairline)
                                .bg(theme.background)
                                .p_3()
                                .font_family(FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(theme.foreground)
                                .id(next_id())
                                .overflow_y_scroll()
                                .child(json_text),
                        ),
                ),
        ),
    )
}

fn field_group(theme: &Theme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .min_w_0()
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(label.to_string()),
        )
        .child(control)
}

fn render_connections_section(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    node_id: &str,
    on_select_node: impl Fn(String, &mut Store, &mut Context<Store>) + Clone + 'static,
    on_save_graph: SaveGraphFn,
) -> Div {
    let edges: Vec<&GraphEdge> = graph
        .edges
        .iter()
        .filter(|e| e.source == node_id || e.target == node_id)
        .collect();
    body = body.child(separator(theme)).child(
        div()
            .text_size(px(11.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(format!("Connections ({})", edges.len())),
    );
    if edges.is_empty() {
        return body.child(
            div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("No wires connected yet. Drag a socket on the canvas."),
        );
    }

    for edge in edges {
        let outgoing = edge.source == node_id;
        let peer_id = if outgoing {
            edge.target.clone()
        } else {
            edge.source.clone()
        };
        let peer_label = graph
            .nodes
            .iter()
            .find(|n| n.id == peer_id)
            .map(|n| short_node_title(&n.data))
            .unwrap_or_else(|| peer_id.clone());
        let handle_info = if outgoing {
            format!("{} -> {}", edge.source_handle, peer_label)
        } else {
            format!("{} -> {}", peer_label, edge.target_handle)
        };
        let edge_id = edge.id.clone();
        let g_rm = graph.clone();
        let s_rm = store.clone();
        let s_jump = store.clone();
        let cb_jump = on_select_node.clone();

        body = body.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.background)
                .px_2()
                .py_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.0))
                        .text_color(theme.foreground)
                        .cursor_pointer()
                        .child(handle_info)
                        .id(next_id())
                        .on_click(move |_, _, cx| {
                            let peer = peer_id.clone();
                            let cb = cb_jump.clone();
                            s_jump.update(cx, |s, cx| cb(peer, s, cx));
                        }),
                )
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::X,
                    move |_, _, cx| {
                        let mut next = g_rm.clone();
                        next.edges.retain(|e| e.id != edge_id);
                        s_rm.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                )),
        );
    }
    body
}

#[allow(clippy::too_many_arguments)]
fn render_setup_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    bootstrap: &BootstrapState,
    graph: &RoutingGraph,
    node_id: &str,
    setup_id: &str,
    label: Option<&str>,
    listen_host: Option<&str>,
    mixed_port: Option<u16>,
    http_port: Option<u16>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let setup_view = bootstrap.setups.iter().find(|sv| sv.setup.id == setup_id);
    let label_val = label.unwrap_or("").to_string();
    let host_val = listen_host
        .map(String::from)
        .or_else(|| setup_view.map(|s| s.setup.listen_host.clone()))
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let mixed_val = mixed_port
        .or_else(|| setup_view.map(|s| s.setup.mixed_port))
        .unwrap_or(12334)
        .to_string();
    let http_val = http_port
        .or_else(|| setup_view.map(|s| s.setup.http_port))
        .unwrap_or(12335)
        .to_string();

    let s_lbl = store.clone();
    let nid_lbl = node_id.to_string();
    let g_lbl = graph.clone();
    body = body.child(field_group(
        theme,
        "Display label",
        text_field(
            theme,
            &label_val,
            "Main, Work, Browser...",
            &focus_for(&format!("{node_id}:setup_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_lbl.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_lbl) {
                    if let GraphNodeData::Setup { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_host = store.clone();
    let nid_host = node_id.to_string();
    let g_host = graph.clone();
    let setup_opt = setup_view.map(|sv| sv.setup.clone());
    body = body.child(field_group(
        theme,
        "Listen IP",
        text_field(
            theme,
            &host_val,
            "127.0.0.1",
            &focus_for(&format!("{node_id}:setup_host"), cx),
            move |val, _, cx| {
                let mut next = g_host.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_host) {
                    if let GraphNodeData::Setup { listen_host, .. } = &mut n.data {
                        *listen_host = Some(val.clone());
                    }
                }
                let mut sup = setup_opt.clone();
                s_host.update(cx, |s, cx| {
                    on_save_graph(s, next, false, cx);
                    if let Some(mut setup) = sup.take() {
                        setup.listen_host = val;
                        s.command::<Value>("update_setup", json!({ "setup": setup }), cx);
                    }
                });
            },
        ),
    ));

    let s_mix = store.clone();
    let nid_mix = node_id.to_string();
    let g_mix = graph.clone();
    let sup_mix = setup_view.map(|sv| sv.setup.clone());
    let s_http = store.clone();
    let nid_http = node_id.to_string();
    let g_http = graph.clone();
    let sup_http = setup_view.map(|sv| sv.setup.clone());

    body = body.child(
        div()
            .flex()
            .gap_2()
            .child(div().flex_1().min_w_0().child(field_group(
                theme,
                "SOCKS port",
                text_field(
                    theme,
                    &mixed_val,
                    "12334",
                    &focus_for(&format!("{node_id}:setup_mix"), cx),
                    move |val, _, cx| {
                        let Ok(port) = val.trim().parse::<u16>() else {
                            return;
                        };
                        let mut next = g_mix.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_mix) {
                            if let GraphNodeData::Setup { mixed_port, .. } = &mut n.data {
                                *mixed_port = Some(port);
                            }
                        }
                        let mut sup = sup_mix.clone();
                        s_mix.update(cx, |s, cx| {
                            on_save_graph(s, next, false, cx);
                            if let Some(mut setup) = sup.take() {
                                setup.mixed_port = port;
                                s.command::<Value>("update_setup", json!({ "setup": setup }), cx);
                            }
                        });
                    },
                ),
            )))
            .child(div().flex_1().min_w_0().child(field_group(
                theme,
                "HTTP port",
                text_field(
                    theme,
                    &http_val,
                    "12335",
                    &focus_for(&format!("{node_id}:setup_http"), cx),
                    move |val, _, cx| {
                        let Ok(port) = val.trim().parse::<u16>() else {
                            return;
                        };
                        let mut next = g_http.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_http) {
                            if let GraphNodeData::Setup { http_port, .. } = &mut n.data {
                                *http_port = Some(port);
                            }
                        }
                        let mut sup = sup_http.clone();
                        s_http.update(cx, |s, cx| {
                            on_save_graph(s, next, false, cx);
                            if let Some(mut setup) = sup.take() {
                                setup.http_port = port;
                                s.command::<Value>("update_setup", json!({ "setup": setup }), cx);
                            }
                        });
                    },
                ),
            ))),
    );

    if let Some(sv) = setup_view {
        let running = crate::app::format::status_str(&sv.status) == "connected";
        let sid_run = sv.setup.id.clone();
        let sid_def = sv.setup.id.clone();
        let sid_exp = sv.setup.id.clone();
        let s_run = store.clone();
        let s_def = store.clone();
        let s_exp = store.clone();
        let s_auto = store.clone();
        let setup_auto: Setup = sv.setup.clone();

        body = body
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.foreground)
                            .child("Autostart with service"),
                    )
                    .child(switch(theme, sv.setup.autostart, move |_, _, cx| {
                        let mut up = setup_auto.clone();
                        up.autostart = !up.autostart;
                        s_auto.update(cx, |s, cx| {
                            s.command::<Value>("update_setup", json!({ "setup": up }), cx);
                        });
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(button_with_icon(
                        theme,
                        if running {
                            ButtonVariant::Outline
                        } else {
                            ButtonVariant::Default
                        },
                        ButtonSize::ExtraSmall,
                        Some(if running { Icon::Square } else { Icon::Play }),
                        if running { "Stop" } else { "Start" },
                        move |_, _, cx| {
                            s_run.update(cx, |s, cx| {
                                s.command::<Value>(
                                    if running {
                                        "disconnect_setup"
                                    } else {
                                        "connect_setup"
                                    },
                                    json!({ "setupId": sid_run }),
                                    cx,
                                );
                            });
                        },
                    ))
                    .when(!sv.setup.default, |r| {
                        r.child(button(
                            theme,
                            ButtonVariant::Outline,
                            ButtonSize::ExtraSmall,
                            "Set default",
                            move |_, _, cx| {
                                s_def.update(cx, |s, cx| {
                                    s.command::<Value>(
                                        "set_default_setup",
                                        json!({ "setupId": sid_def }),
                                        cx,
                                    );
                                });
                            },
                        ))
                    })
                    .child(button_with_icon(
                        theme,
                        ButtonVariant::Outline,
                        ButtonSize::ExtraSmall,
                        Some(Icon::FileText),
                        "Config JSON",
                        move |_, _, cx| {
                            s_exp.update(cx, |s, cx| {
                                s.fetch::<String, _>(
                                    "export_setup_config",
                                    json!({ "setupId": sid_exp }),
                                    |_, cfg| {
                                        INSPECTOR_LOCAL.with(|st| {
                                            st.borrow_mut().config_json = Some(cfg);
                                        });
                                    },
                                    cx,
                                );
                            });
                        },
                    )),
            );
    }

    body
}

#[allow(clippy::too_many_arguments)]
fn render_group_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    bootstrap: &BootstrapState,
    graph: &RoutingGraph,
    node_id: &str,
    group_id: Option<&str>,
    name: &str,
    group_kind: GroupKind,
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let s_name = store.clone();
    let nid = node_id.to_string();
    let g_clone = graph.clone();
    let gid_str = group_id.map(String::from);

    body = body.child(field_group(
        theme,
        "Group name",
        text_field(
            theme,
            name,
            "Auto Fastest",
            &focus_for(&format!("{node_id}:grp_name"), cx),
            move |val, _, cx| {
                let mut next = g_clone.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Group { name, .. } = &mut n.data {
                        *name = val.clone();
                    }
                }
                let gid = gid_str.clone();
                s_name.update(cx, |s, cx| {
                    on_save_graph(s, next, false, cx);
                    if let Some(id) = gid {
                        s.command::<Value>(
                            "update_group",
                            json!({ "groupId": id, "name": val }),
                            cx,
                        );
                    }
                });
            },
        ),
    ));

    let kinds = vec![
        SelectOption::new("urlTest", "URL Test (Fastest)"),
        SelectOption::new("fallback", "Fallback (Order)"),
        SelectOption::new("select", "Manual Select"),
    ];
    let kind_label = match group_kind {
        GroupKind::UrlTest => "URL Test (Fastest)",
        GroupKind::Fallback => "Fallback (Order)",
        GroupKind::Select => "Manual Select",
    };
    let s_ktog = store.clone();
    let s_kpick = store.clone();
    let nid_k = node_id.to_string();
    let g_k = graph.clone();
    let gid_k = group_id.map(String::from);

    body = body.child(field_group(
        theme,
        "Selection strategy",
        select_field(
            theme,
            kind_label,
            &kinds,
            open_select == Some("grp_kind"),
            move |_, _, cx| {
                INSPECTOR_LOCAL.with(|st| {
                    let mut st = st.borrow_mut();
                    st.open_select = if st.open_select.as_deref() == Some("grp_kind") {
                        None
                    } else {
                        Some("grp_kind".to_string())
                    };
                });
                s_ktog.update(cx, |_, cx| cx.notify());
            },
            move |val, _, cx| {
                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                let parsed = GroupKind::from_str(&val);
                let mut next = g_k.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_k) {
                    if let GraphNodeData::Group { group_kind, .. } = &mut n.data {
                        *group_kind = parsed;
                    }
                }
                let gid = gid_k.clone();
                s_kpick.update(cx, |s, cx| {
                    on_save_graph(s, next, false, cx);
                    if let Some(id) = gid {
                        s.command::<Value>(
                            "update_group",
                            json!({ "groupId": id, "kind": val }),
                            cx,
                        );
                    }
                });
            },
        ),
    ));

    if let Some(gv) = group_id.and_then(|gid| bootstrap.groups.iter().find(|g| g.group.id == gid)) {
        let s_run = store.clone();
        let gid_run = gv.group.id.clone();
        body = body.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(badge(
                    theme,
                    BadgeVariant::Neutral,
                    format!("{} servers", gv.servers.len()),
                ))
                .child(button_with_icon(
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::ExtraSmall,
                    Some(Icon::RefreshCw),
                    "Test & evaluate",
                    move |_, _, cx| {
                        s_run.update(cx, |s, cx| {
                            s.command::<Value>(
                                "run_group_policy",
                                json!({ "groupId": gid_run }),
                                cx,
                            );
                        });
                    },
                )),
        );

        for srv in gv.servers.iter().take(12) {
            let active = gv.group.active_fingerprint.as_deref() == Some(srv.fingerprint.as_str());
            let s_pick = store.clone();
            let gid_p = gv.group.id.clone();
            let fp_p = srv.fingerprint.clone();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(if active { theme.primary } else { theme.hairline })
                    .bg(if active {
                        theme.primary_soft.opacity(0.35)
                    } else {
                        theme.background
                    })
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(theme.foreground)
                            .child(display_name(&srv.name)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(FONT_MONO)
                            .text_size(px(11.0))
                            .text_color(theme.muted_foreground)
                            .child(
                                srv.latency_ms
                                    .map(|m| format!("{m}ms"))
                                    .unwrap_or_else(|| "-".to_string()),
                            ),
                    )
                    .id(next_id())
                    .on_click(move |_, _, cx| {
                        s_pick.update(cx, |s, cx| {
                            s.command::<Value>(
                                "select_group_member",
                                json!({ "groupId": gid_p, "fingerprint": fp_p }),
                                cx,
                            );
                        });
                    }),
            );
        }
    }

    body
}

#[allow(clippy::too_many_arguments)]
fn render_subscription_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    bootstrap: &BootstrapState,
    graph: &RoutingGraph,
    node_id: &str,
    profile_id: &str,
    selection_mode: SubscriptionSelectionMode,
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
) -> Div {
    let profile_opts: Vec<SelectOption> = bootstrap
        .profiles
        .iter()
        .map(|p| SelectOption::new(&p.id, format!("{} ({})", display_name(&p.name), p.nodes.len())))
        .collect();
    let prof_label = bootstrap
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .map(|p| display_name(&p.name))
        .unwrap_or_else(|| "Select profile...".to_string());

    let s_pt = store.clone();
    let s_pp = store.clone();
    let nid_p = node_id.to_string();
    let g_p = graph.clone();

    body = body.child(field_group(
        theme,
        "Subscription / profile",
        select_field(
            theme,
            &prof_label,
            &profile_opts,
            open_select == Some("sub_prof"),
            move |_, _, cx| {
                INSPECTOR_LOCAL.with(|st| {
                    let mut st = st.borrow_mut();
                    st.open_select = if st.open_select.as_deref() == Some("sub_prof") {
                        None
                    } else {
                        Some("sub_prof".to_string())
                    };
                });
                s_pt.update(cx, |_, cx| cx.notify());
            },
            move |val, _, cx| {
                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                let mut next = g_p.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_p) {
                    if let GraphNodeData::Subscription { profile_id, .. } = &mut n.data {
                        *profile_id = val;
                    }
                }
                s_pp.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let mode_opts = vec![
        SelectOption::new("auto", "Auto pool (pass all nodes)"),
        SelectOption::new("active", "Active node only"),
    ];
    let mode_lbl = match selection_mode {
        SubscriptionSelectionMode::Auto => "Auto pool (pass all nodes)",
        SubscriptionSelectionMode::Active => "Active node only",
    };
    let s_mt = store.clone();
    let s_mp = store.clone();
    let nid_m = node_id.to_string();
    let g_m = graph.clone();

    body = body.child(field_group(
        theme,
        "Selection mode",
        select_field(
            theme,
            mode_lbl,
            &mode_opts,
            open_select == Some("sub_mode"),
            move |_, _, cx| {
                INSPECTOR_LOCAL.with(|st| {
                    let mut st = st.borrow_mut();
                    st.open_select = if st.open_select.as_deref() == Some("sub_mode") {
                        None
                    } else {
                        Some("sub_mode".to_string())
                    };
                });
                s_mt.update(cx, |_, cx| cx.notify());
            },
            move |val, _, cx| {
                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                let mut next = g_m.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_m) {
                    if let GraphNodeData::Subscription { selection_mode, .. } = &mut n.data {
                        *selection_mode = if val == "active" {
                            SubscriptionSelectionMode::Active
                        } else {
                            SubscriptionSelectionMode::Auto
                        };
                    }
                }
                s_mp.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let pid_ref = profile_id.to_string();
    let s_ref = store.clone();
    if !pid_ref.is_empty() {
        body = body.child(button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::ExtraSmall,
            Some(Icon::RotateCw),
            "Refresh subscription",
            move |_, _, cx| {
                s_ref.update(cx, |s, cx| {
                    s.command::<Value>(
                        "update_profile_subscription",
                        json!({ "profileId": pid_ref }),
                        cx,
                    );
                });
            },
        ));
    }

    body
}

#[allow(clippy::too_many_arguments)]
fn render_server_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    bootstrap: &BootstrapState,
    graph: &RoutingGraph,
    node_id: &str,
    profile_id: &str,
    fingerprint: &str,
    label: Option<&str>,
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let s_lbl = store.clone();
    let nid = node_id.to_string();
    let g_l = graph.clone();
    body = body.child(field_group(
        theme,
        "Label override",
        text_field(
            theme,
            label.unwrap_or(""),
            "Custom server name",
            &focus_for(&format!("{node_id}:srv_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_l.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Server { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let profile_opts: Vec<SelectOption> = bootstrap
        .profiles
        .iter()
        .map(|p| SelectOption::new(&p.id, display_name(&p.name)))
        .collect();
    let prof_lbl = bootstrap
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .map(|p| display_name(&p.name))
        .unwrap_or_else(|| "Select profile...".to_string());

    let s_pt = store.clone();
    let s_pp = store.clone();
    let nid_p = node_id.to_string();
    let g_p = graph.clone();
    let profiles_cl = bootstrap.profiles.clone();

    body = body.child(field_group(
        theme,
        "Profile source",
        select_field(
            theme,
            &prof_lbl,
            &profile_opts,
            open_select == Some("srv_prof"),
            move |_, _, cx| {
                INSPECTOR_LOCAL.with(|st| {
                    let mut st = st.borrow_mut();
                    st.open_select = if st.open_select.as_deref() == Some("srv_prof") {
                        None
                    } else {
                        Some("srv_prof".to_string())
                    };
                });
                s_pt.update(cx, |_, cx| cx.notify());
            },
            move |val, _, cx| {
                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                let mut next = g_p.clone();
                let first_fp = profiles_cl
                    .iter()
                    .find(|p| p.id == val)
                    .and_then(|p| p.nodes.first())
                    .map(|n| node_fingerprint(n))
                    .unwrap_or_default();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_p) {
                    if let GraphNodeData::Server {
                        profile_id,
                        fingerprint,
                        ..
                    } = &mut n.data
                    {
                        *profile_id = val;
                        *fingerprint = first_fp;
                    }
                }
                s_pp.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    if let Some(prof) = bootstrap.profiles.iter().find(|p| p.id == profile_id) {
        let srv_opts: Vec<SelectOption> = prof
            .nodes
            .iter()
            .take(80)
            .map(|n| SelectOption::new(node_fingerprint(n), display_name(&n.name)))
            .collect();
        let srv_lbl = prof
            .nodes
            .iter()
            .find(|n| node_fingerprint(n) == fingerprint)
            .map(|n| display_name(&n.name))
            .unwrap_or_else(|| "Select server...".to_string());
        let s_nt = store.clone();
        let s_np = store.clone();
        let nid_n = node_id.to_string();
        let g_n = graph.clone();

        body = body.child(field_group(
            theme,
            "Server node",
            select_field(
                theme,
                &srv_lbl,
                &srv_opts,
                open_select == Some("srv_node"),
                move |_, _, cx| {
                    INSPECTOR_LOCAL.with(|st| {
                        let mut st = st.borrow_mut();
                        st.open_select = if st.open_select.as_deref() == Some("srv_node") {
                            None
                        } else {
                            Some("srv_node".to_string())
                        };
                    });
                    s_nt.update(cx, |_, cx| cx.notify());
                },
                move |fp, _, cx| {
                    INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                    let mut next = g_n.clone();
                    if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_n) {
                        if let GraphNodeData::Server { fingerprint, .. } = &mut n.data {
                            *fingerprint = fp;
                        }
                    }
                    s_np.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                },
            ),
        ));
    }

    body
}

#[allow(clippy::too_many_arguments)]
fn render_warp_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    bootstrap: &BootstrapState,
    graph: &RoutingGraph,
    node_id: &str,
    label: Option<&str>,
    endpoint_host: Option<&str>,
    endpoint_port: Option<u16>,
    mtu: Option<u16>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let registered = bootstrap.settings.warp_config.is_some();
    body = body.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.background)
            .px_3()
            .py_2()
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.foreground)
                    .child("WARP account"),
            )
            .child(badge(
                theme,
                if registered {
                    BadgeVariant::Success
                } else {
                    BadgeVariant::Warning
                },
                if registered {
                    "Registered"
                } else {
                    "Needs registration"
                },
            )),
    );

    if !registered {
        let s_reg = store.clone();
        body = body.child(button_with_icon(
            theme,
            ButtonVariant::Outline,
            ButtonSize::ExtraSmall,
            Some(Icon::ShieldCheck),
            "Register WARP account",
            move |_, _, cx| {
                s_reg.update(cx, |s, cx| {
                    s.command::<Value>("register_warp", json!({}), cx);
                });
            },
        ));
    }

    let s_lbl = store.clone();
    let nid = node_id.to_string();
    let g_l = graph.clone();
    body = body.child(field_group(
        theme,
        "Label",
        text_field(
            theme,
            label.unwrap_or(""),
            "Cloudflare WARP",
            &focus_for(&format!("{node_id}:warp_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_l.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Warp { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_ep = store.clone();
    let nid_ep = node_id.to_string();
    let g_ep = graph.clone();
    body = body.child(field_group(
        theme,
        "Endpoint host",
        text_field(
            theme,
            endpoint_host.unwrap_or(""),
            "engage.cloudflareclient.com",
            &focus_for(&format!("{node_id}:warp_host"), cx),
            move |val, _, cx| {
                let mut next = g_ep.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_ep) {
                    if let GraphNodeData::Warp { endpoint_host, .. } = &mut n.data {
                        *endpoint_host = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_ep.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_p = store.clone();
    let nid_p = node_id.to_string();
    let g_p = graph.clone();
    let s_m = store.clone();
    let nid_m = node_id.to_string();
    let g_m = graph.clone();
    body = body.child(
        div()
            .flex()
            .gap_2()
            .child(div().flex_1().min_w_0().child(field_group(
                theme,
                "Port",
                text_field(
                    theme,
                    &endpoint_port.map(|p| p.to_string()).unwrap_or_default(),
                    "2408",
                    &focus_for(&format!("{node_id}:warp_port"), cx),
                    move |val, _, cx| {
                        let mut next = g_p.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_p) {
                            if let GraphNodeData::Warp { endpoint_port, .. } = &mut n.data {
                                *endpoint_port = val.trim().parse().ok();
                            }
                        }
                        s_p.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                ),
            )))
            .child(div().flex_1().min_w_0().child(field_group(
                theme,
                "MTU",
                text_field(
                    theme,
                    &mtu.map(|m| m.to_string()).unwrap_or_default(),
                    "1280",
                    &focus_for(&format!("{node_id}:warp_mtu"), cx),
                    move |val, _, cx| {
                        let mut next = g_m.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_m) {
                            if let GraphNodeData::Warp { mtu, .. } = &mut n.data {
                                *mtu = val.trim().parse().ok();
                            }
                        }
                        s_m.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                ),
            ))),
    );

    body
}

#[allow(clippy::too_many_arguments)]
fn render_router_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    node_id: &str,
    label: Option<&str>,
    region_preset: RegionPreset,
    bypass_lan: bool,
    rules: &[GraphRouteRule],
    branches: &[GraphBranch],
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let s_lbl = store.clone();
    let nid = node_id.to_string();
    let g_l = graph.clone();
    body = body.child(field_group(
        theme,
        "Label",
        text_field(
            theme,
            label.unwrap_or(""),
            "Router",
            &focus_for(&format!("{node_id}:rtr_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_l.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Router { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let presets = vec![
        SelectOption::new("bypassLan", "Bypass LAN"),
        SelectOption::new("global", "Global proxy"),
        SelectOption::new("iran", "Iran"),
        SelectOption::new("china", "China"),
        SelectOption::new("russia", "Russia"),
    ];
    let preset_lbl = match region_preset {
        RegionPreset::BypassLan => "Bypass LAN",
        RegionPreset::Global => "Global proxy",
        RegionPreset::Iran => "Iran",
        RegionPreset::China => "China",
        RegionPreset::Russia => "Russia",
    };
    let s_rt = store.clone();
    let s_rp = store.clone();
    let nid_r = node_id.to_string();
    let g_r = graph.clone();

    body = body.child(field_group(
        theme,
        "Region preset",
        select_field(
            theme,
            preset_lbl,
            &presets,
            open_select == Some("rtr_region"),
            move |_, _, cx| {
                INSPECTOR_LOCAL.with(|st| {
                    let mut st = st.borrow_mut();
                    st.open_select = if st.open_select.as_deref() == Some("rtr_region") {
                        None
                    } else {
                        Some("rtr_region".to_string())
                    };
                });
                s_rt.update(cx, |_, cx| cx.notify());
            },
            move |val, _, cx| {
                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                let parsed = match val.as_str() {
                    "global" => RegionPreset::Global,
                    "iran" => RegionPreset::Iran,
                    "china" => RegionPreset::China,
                    "russia" => RegionPreset::Russia,
                    _ => RegionPreset::BypassLan,
                };
                let mut next = g_r.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_r) {
                    if let GraphNodeData::Router { region_preset, .. } = &mut n.data {
                        *region_preset = parsed;
                    }
                }
                s_rp.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_lan = store.clone();
    let nid_lan = node_id.to_string();
    let g_lan = graph.clone();
    body = body.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.foreground)
                    .child("Bypass LAN"),
            )
            .child(switch(theme, bypass_lan, move |_, _, cx| {
                let mut next = g_lan.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_lan) {
                    if let GraphNodeData::Router { bypass_lan, .. } = &mut n.data {
                        *bypass_lan = !*bypass_lan;
                    }
                }
                s_lan.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            })),
    );

    // Custom branches
    let s_add_br = store.clone();
    let nid_br = node_id.to_string();
    let g_br = graph.clone();
    body = body.child(separator(theme)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(format!("Custom output branches ({})", branches.len())),
            )
            .child(button_with_icon(
                theme,
                ButtonVariant::Outline,
                ButtonSize::ExtraSmall,
                Some(Icon::Plus),
                "Branch",
                move |_, _, cx| {
                    let mut next = g_br.clone();
                    if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_br) {
                        if let GraphNodeData::Router { branches, .. } = &mut n.data {
                            let idx = branches.len() + 1;
                            branches.push(GraphBranch {
                                id: format!("branch{idx}"),
                                label: format!("Branch {idx}"),
                            });
                        }
                    }
                    s_add_br.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                },
            )),
    );

    for (idx, br) in branches.iter().enumerate() {
        let s_rb = store.clone();
        let nid_rb = node_id.to_string();
        let g_rb = graph.clone();
        let s_db = store.clone();
        let nid_db = node_id.to_string();
        let g_db = graph.clone();
        let br_id = br.id.clone();

        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().child(text_field(
                    theme,
                    &br.label,
                    "Branch name",
                    &focus_for(&format!("{node_id}:br:{idx}"), cx),
                    move |val, _, cx| {
                        let mut next = g_rb.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_rb) {
                            if let GraphNodeData::Router { branches, .. } = &mut n.data {
                                if let Some(b) = branches.get_mut(idx) {
                                    b.label = val;
                                }
                            }
                        }
                        s_rb.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                )))
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::Trash2,
                    move |_, _, cx| {
                        let mut next = g_db.clone();
                        let handle = format!("branch:{br_id}");
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_db) {
                            if let GraphNodeData::Router { branches, .. } = &mut n.data {
                                branches.retain(|b| b.id != br_id);
                            }
                        }
                        next.edges
                            .retain(|e| !(e.source == nid_db && e.source_handle == handle));
                        s_db.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                )),
        );
    }

    // Inline rules
    let s_add_ru = store.clone();
    let nid_ru = node_id.to_string();
    let g_ru = graph.clone();
    let first_target = branches
        .first()
        .map(|b| b.id.clone())
        .unwrap_or_else(|| "direct".to_string());

    body = body.child(separator(theme)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(format!("Inline rules ({})", rules.len())),
            )
            .child(button_with_icon(
                theme,
                ButtonVariant::Outline,
                ButtonSize::ExtraSmall,
                Some(Icon::Plus),
                "Rule",
                move |_, _, cx| {
                    let mut next = g_ru.clone();
                    if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_ru) {
                        if let GraphNodeData::Router { rules, .. } = &mut n.data {
                            rules.push(GraphRouteRule {
                                id: format!("r-{}", rules.len() + 1),
                                enabled: true,
                                match_type: RuleMatchType::DomainSuffix,
                                value: "example.com".to_string(),
                                target: first_target.clone(),
                                note: None,
                            });
                        }
                    }
                    s_add_ru.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                },
            )),
    );

    for (idx, rule) in rules.iter().enumerate() {
        let s_rv = store.clone();
        let nid_rv = node_id.to_string();
        let g_rv = graph.clone();
        let s_dr = store.clone();
        let nid_dr = node_id.to_string();
        let g_dr = graph.clone();

        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(badge(theme, BadgeVariant::Neutral, rule.target.clone()))
                .child(div().flex_1().min_w_0().child(text_field(
                    theme,
                    &rule.value,
                    "domain.com",
                    &focus_for(&format!("{node_id}:rule:{idx}"), cx),
                    move |val, _, cx| {
                        let mut next = g_rv.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_rv) {
                            if let GraphNodeData::Router { rules, .. } = &mut n.data {
                                if let Some(r) = rules.get_mut(idx) {
                                    r.value = val;
                                }
                            }
                        }
                        s_rv.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                )))
                .child(icon_button(
                    theme,
                    ButtonVariant::Ghost,
                    ButtonSize::IconSmall,
                    Icon::Trash2,
                    move |_, _, cx| {
                        let mut next = g_dr.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_dr) {
                            if let GraphNodeData::Router { rules, .. } = &mut n.data {
                                if idx < rules.len() {
                                    rules.remove(idx);
                                }
                            }
                        }
                        s_dr.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                )),
        );
    }

    body
}

#[allow(clippy::too_many_arguments)]
fn render_balancer_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    node_id: &str,
    label: Option<&str>,
    strategy: BalancerStrategy,
    interval_secs: Option<u32>,
    tolerance_ms: Option<u32>,
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let s_lbl = store.clone();
    let nid = node_id.to_string();
    let g_l = graph.clone();
    body = body.child(field_group(
        theme,
        "Label",
        text_field(
            theme,
            label.unwrap_or(""),
            "Balancer",
            &focus_for(&format!("{node_id}:bal_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_l.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Balancer { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let strats = vec![
        SelectOption::new("roundRobin", "Round-robin"),
        SelectOption::new("fallback", "Fallback"),
        SelectOption::new("leastPing", "Least ping"),
        SelectOption::new("leastLoad", "Least load"),
        SelectOption::new("random", "Random"),
    ];
    let strat_lbl = match strategy {
        BalancerStrategy::RoundRobin => "Round-robin",
        BalancerStrategy::Fallback => "Fallback",
        BalancerStrategy::LeastPing => "Least ping",
        BalancerStrategy::LeastLoad => "Least load",
        BalancerStrategy::Random => "Random",
    };
    let s_st = store.clone();
    let s_sp = store.clone();
    let nid_s = node_id.to_string();
    let g_s = graph.clone();

    body = body.child(field_group(
        theme,
        "Strategy",
        select_field(
            theme,
            strat_lbl,
            &strats,
            open_select == Some("bal_strat"),
            move |_, _, cx| {
                INSPECTOR_LOCAL.with(|st| {
                    let mut st = st.borrow_mut();
                    st.open_select = if st.open_select.as_deref() == Some("bal_strat") {
                        None
                    } else {
                        Some("bal_strat".to_string())
                    };
                });
                s_st.update(cx, |_, cx| cx.notify());
            },
            move |val, _, cx| {
                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                let parsed = match val.as_str() {
                    "fallback" => BalancerStrategy::Fallback,
                    "leastPing" => BalancerStrategy::LeastPing,
                    "leastLoad" => BalancerStrategy::LeastLoad,
                    "random" => BalancerStrategy::Random,
                    _ => BalancerStrategy::RoundRobin,
                };
                let mut next = g_s.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_s) {
                    if let GraphNodeData::Balancer { strategy, .. } = &mut n.data {
                        *strategy = parsed;
                    }
                }
                s_sp.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_int = store.clone();
    let nid_i = node_id.to_string();
    let g_i = graph.clone();
    let s_tol = store.clone();
    let nid_t = node_id.to_string();
    let g_t = graph.clone();

    body.child(
        div()
            .flex()
            .gap_2()
            .child(div().flex_1().min_w_0().child(field_group(
                theme,
                "Interval (sec)",
                text_field(
                    theme,
                    &interval_secs.map(|v| v.to_string()).unwrap_or_default(),
                    "300",
                    &focus_for(&format!("{node_id}:bal_int"), cx),
                    move |val, _, cx| {
                        let mut next = g_i.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_i) {
                            if let GraphNodeData::Balancer { interval_secs, .. } = &mut n.data {
                                *interval_secs = val.trim().parse().ok();
                            }
                        }
                        s_int.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                ),
            )))
            .child(div().flex_1().min_w_0().child(field_group(
                theme,
                "Tolerance (ms)",
                text_field(
                    theme,
                    &tolerance_ms.map(|v| v.to_string()).unwrap_or_default(),
                    "50",
                    &focus_for(&format!("{node_id}:bal_tol"), cx),
                    move |val, _, cx| {
                        let mut next = g_t.clone();
                        if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_t) {
                            if let GraphNodeData::Balancer { tolerance_ms, .. } = &mut n.data {
                                *tolerance_ms = val.trim().parse().ok();
                            }
                        }
                        s_tol.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                    },
                ),
            ))),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_frame_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    node_id: &str,
    label: &str,
    note: Option<&str>,
    tone: Option<&str>,
    collapsed: bool,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let s_lbl = store.clone();
    let nid = node_id.to_string();
    let g_l = graph.clone();
    body = body.child(field_group(
        theme,
        "Frame title",
        text_field(
            theme,
            label,
            "Frame",
            &focus_for(&format!("{node_id}:frm_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_l.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Frame { label, .. } = &mut n.data {
                        *label = val;
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_note = store.clone();
    let nid_n = node_id.to_string();
    let g_n = graph.clone();
    body = body.child(field_group(
        theme,
        "Note",
        text_field(
            theme,
            note.unwrap_or(""),
            "SOCKS :12334",
            &focus_for(&format!("{node_id}:frm_note"), cx),
            move |val, _, cx| {
                let mut next = g_n.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_n) {
                    if let GraphNodeData::Frame { note, .. } = &mut n.data {
                        *note = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_note.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let mut tone_row = div().flex().items_center().gap_2();
    for t in ["neutral", "primary", "success", "warning"] {
        let active = tone.unwrap_or("neutral") == t;
        let s_t = store.clone();
        let nid_t = node_id.to_string();
        let g_t = graph.clone();
        let t_str = t.to_string();
        tone_row = tone_row.child(button(
            theme,
            if active {
                ButtonVariant::Default
            } else {
                ButtonVariant::Outline
            },
            ButtonSize::ExtraSmall,
            t,
            move |_, _, cx| {
                let mut next = g_t.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_t) {
                    if let GraphNodeData::Frame { tone, .. } = &mut n.data {
                        *tone = Some(t_str.clone());
                    }
                }
                s_t.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ));
    }
    body = body.child(field_group(theme, "Accent tone", tone_row));

    let s_col = store.clone();
    let nid_c = node_id.to_string();
    let g_c = graph.clone();
    body.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.foreground)
                    .child("Collapsed"),
            )
            .child(switch(theme, collapsed, move |_, _, cx| {
                let mut next = g_c.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_c) {
                    if let GraphNodeData::Frame { collapsed, .. } = &mut n.data {
                        *collapsed = !*collapsed;
                    }
                }
                s_col.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            })),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_block_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    node_id: &str,
    label: Option<&str>,
    response: Option<&str>,
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let s_lbl = store.clone();
    let nid = node_id.to_string();
    let g_l = graph.clone();
    body = body.child(field_group(
        theme,
        "Label",
        text_field(
            theme,
            label.unwrap_or(""),
            "Sinkhole / Block",
            &focus_for(&format!("{node_id}:blk_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_l.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Block { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let opts = vec![
        SelectOption::new("reject", "Reject (RST / ICMP)"),
        SelectOption::new("drop", "Drop silently"),
    ];
    let resp_lbl = if response == Some("drop") {
        "Drop silently"
    } else {
        "Reject (RST / ICMP)"
    };
    let s_t = store.clone();
    let s_p = store.clone();
    let nid_r = node_id.to_string();
    let g_r = graph.clone();

    body.child(field_group(
        theme,
        "Response behavior",
        select_field(
            theme,
            resp_lbl,
            &opts,
            open_select == Some("blk_resp"),
            move |_, _, cx| {
                INSPECTOR_LOCAL.with(|st| {
                    let mut st = st.borrow_mut();
                    st.open_select = if st.open_select.as_deref() == Some("blk_resp") {
                        None
                    } else {
                        Some("blk_resp".to_string())
                    };
                });
                s_t.update(cx, |_, cx| cx.notify());
            },
            move |val, _, cx| {
                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                let mut next = g_r.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_r) {
                    if let GraphNodeData::Block { response, .. } = &mut n.data {
                        *response = Some(val);
                    }
                }
                s_p.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ))
}

#[allow(clippy::too_many_arguments)]
fn render_dns_fields(
    mut body: Div,
    store: &Entity<Store>,
    theme: &Theme,
    graph: &RoutingGraph,
    node_id: &str,
    label: Option<&str>,
    remote_dns: Option<&str>,
    direct_dns: Option<&str>,
    fake_ip: bool,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let s_lbl = store.clone();
    let nid = node_id.to_string();
    let g_l = graph.clone();
    body = body.child(field_group(
        theme,
        "Label",
        text_field(
            theme,
            label.unwrap_or(""),
            "Custom DNS",
            &focus_for(&format!("{node_id}:dns_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_l.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid) {
                    if let GraphNodeData::Dns { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_lbl.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_r = store.clone();
    let nid_r = node_id.to_string();
    let g_r = graph.clone();
    body = body.child(field_group(
        theme,
        "Remote DNS",
        text_field(
            theme,
            remote_dns.unwrap_or(""),
            "https://1.1.1.1/dns-query",
            &focus_for(&format!("{node_id}:dns_rem"), cx),
            move |val, _, cx| {
                let mut next = g_r.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_r) {
                    if let GraphNodeData::Dns { remote_dns, .. } = &mut n.data {
                        *remote_dns = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_r.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_d = store.clone();
    let nid_d = node_id.to_string();
    let g_d = graph.clone();
    body = body.child(field_group(
        theme,
        "Direct DNS",
        text_field(
            theme,
            direct_dns.unwrap_or(""),
            "1.1.1.1",
            &focus_for(&format!("{node_id}:dns_dir"), cx),
            move |val, _, cx| {
                let mut next = g_d.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_d) {
                    if let GraphNodeData::Dns { direct_dns, .. } = &mut n.data {
                        *direct_dns = if val.is_empty() { None } else { Some(val) };
                    }
                }
                s_d.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            },
        ),
    ));

    let s_fk = store.clone();
    let nid_fk = node_id.to_string();
    let g_fk = graph.clone();
    body.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.foreground)
                    .child("Enable Fake-IP"),
            )
            .child(switch(theme, fake_ip, move |_, _, cx| {
                let mut next = g_fk.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_fk) {
                    if let GraphNodeData::Dns { fake_ip, .. } = &mut n.data {
                        *fake_ip = !*fake_ip;
                    }
                }
                s_fk.update(cx, |s, cx| on_save_graph(s, next, false, cx));
            })),
    )
}

fn short_node_title(data: &GraphNodeData) -> String {
    match data {
        GraphNodeData::Setup { label, .. } => {
            label.clone().unwrap_or_else(|| "Setup".to_string())
        }
        GraphNodeData::Group { name, .. } => name.clone(),
        GraphNodeData::Subscription { .. } => "Subscription".to_string(),
        GraphNodeData::Server { label, .. } => {
            label.clone().unwrap_or_else(|| "Server".to_string())
        }
        GraphNodeData::Warp { label, .. } => label.clone().unwrap_or_else(|| "WARP".to_string()),
        GraphNodeData::Router { label, .. } => {
            label.clone().unwrap_or_else(|| "Router".to_string())
        }
        GraphNodeData::Balancer { label, .. } => {
            label.clone().unwrap_or_else(|| "Balancer".to_string())
        }
        GraphNodeData::Frame { label, .. } => label.clone(),
        GraphNodeData::Block { label, .. } => label.clone().unwrap_or_else(|| "Block".to_string()),
        GraphNodeData::Dns { label, .. } => label.clone().unwrap_or_else(|| "DNS".to_string()),
    }
}

fn node_fingerprint(node: &lumina_core::models::ProxyNode) -> String {
    let proto = match node.protocol {
        ProxyProtocol::Vless => "vless",
        ProxyProtocol::Vmess => "vmess",
        ProxyProtocol::Trojan => "trojan",
        ProxyProtocol::Shadowsocks => "shadowsocks",
        ProxyProtocol::Hysteria2 => "hysteria2",
        ProxyProtocol::Tuic => "tuic",
        ProxyProtocol::Wireguard => "wireguard",
    };
    format!("{proto}://{}:{}", node.server, node.port)
}
