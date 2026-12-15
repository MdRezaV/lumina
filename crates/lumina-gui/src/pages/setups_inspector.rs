//! The right-hand NodeInspector panel and Setup Config JSON modal for `Setups`.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{div, prelude::*, px, App, ClipboardItem, Context, Div, Entity, FocusHandle};
use lumina_core::graph::{
    BalancerStrategy, GraphBranch, GraphEdge, GraphNodeData, GraphRouteRule, RoutingGraph,
};
use lumina_core::models::{
    BootstrapState, GroupKind, GroupPick, ProxyProtocol, RegionPreset, RuleMatchType,
};
use serde_json::{json, Value};

use crate::app::format::display_name;
use crate::app::store::{Store, ToastKind};
use crate::theme::{Theme, FONT_MONO, RADIUS_LG, RADIUS_MD, RADIUS_XL};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    badge, button, button_with_icon, button_with_id, icon, icon_button, icon_button_with_id,
    next_id, select_field, separator, switch, text_field, BadgeVariant, ButtonSize, ButtonVariant,
    SelectOption,
};

struct InspectorLocal {
    focus: HashMap<String, FocusHandle>,
    open_select: Option<String>,
    config_json: Option<String>,
    diag_open: bool,
    bench_dir: String,
    member_filter: String,
    new_branch_name: String,
    new_rule_match: String,
    new_rule_target: String,
    new_rule_value: String,
}

impl Default for InspectorLocal {
    fn default() -> Self {
        Self {
            focus: HashMap::new(),
            open_select: None,
            config_json: None,
            diag_open: false,
            bench_dir: "download".to_string(),
            member_filter: String::new(),
            new_branch_name: String::new(),
            new_rule_match: "domainSuffix".to_string(),
            new_rule_target: "direct".to_string(),
            new_rule_value: String::new(),
        }
    }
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
) -> Option<gpui::Stateful<Div>> {
    let node = graph.nodes.iter().find(|n| n.id == selected_id)?.clone();
    let open_select = INSPECTOR_LOCAL.with(|st| st.borrow().open_select.clone());

    let header_title = match &node.data {
        GraphNodeData::Setup { setup_id, label, .. } => label
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                bootstrap
                    .setups
                    .iter()
                    .find(|sv| sv.setup.id == *setup_id)
                    .map(|sv| sv.setup.name.clone())
            })
            .unwrap_or_else(|| "Input".to_string()),
        GraphNodeData::Group { group_id, name, .. } => {
            if !name.is_empty() {
                name.clone()
            } else {
                group_id
                    .as_ref()
                    .and_then(|gid| bootstrap.groups.iter().find(|g| g.group.id == *gid))
                    .map(|g| g.group.name.clone())
                    .unwrap_or_else(|| "Group".to_string())
            }
        }
        GraphNodeData::Subscription { profile_id, .. } => bootstrap
            .profiles
            .iter()
            .find(|p| p.id == *profile_id)
            .map(|p| display_name(&p.name))
            .unwrap_or_else(|| "Profile".to_string()),
        GraphNodeData::Server { label, .. } => {
            label.clone().unwrap_or_else(|| "Single config".to_string())
        }
        GraphNodeData::Warp { label, .. } => {
            label.clone().unwrap_or_else(|| "Cloudflare WARP".to_string())
        }
        GraphNodeData::Router { label, .. } => label.clone().unwrap_or_else(|| "Router".to_string()),
        GraphNodeData::Balancer { label, .. } => {
            label.clone().unwrap_or_else(|| "Balancer".to_string())
        }
        GraphNodeData::Frame { label, .. } => label.clone(),
        GraphNodeData::Block { label, .. } => {
            label.clone().unwrap_or_else(|| "Block".to_string())
        }
        GraphNodeData::Dns { label, .. } => {
            label.clone().unwrap_or_else(|| "Custom DNS".to_string())
        }
    };

    let kind_tag = match &node.data {
        GraphNodeData::Setup { .. } => "Input endpoint",
        GraphNodeData::Group { .. } => "Group",
        GraphNodeData::Subscription { .. } => "Profile",
        GraphNodeData::Server { .. } => "Single config",
        GraphNodeData::Warp { .. } => "WARP hop",
        GraphNodeData::Router { .. } => "Router",
        GraphNodeData::Balancer { .. } => "Balancer",
        GraphNodeData::Frame { .. } => "Frame",
        GraphNodeData::Block { .. } => "Sinkhole",
        GraphNodeData::Dns { .. } => "DNS",
    };

    let s_close = store.clone();
    let cb_close = on_close.clone();

    let mut body = div().flex().flex_col().gap_4().p_4();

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
                open_select.as_deref(),
                on_save_graph,
                cx,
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
        &node,
        on_select_node,
        on_save_graph,
    );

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
        body = body.child(button_with_id(
            "inspector-detach",
            theme,
            ButtonVariant::Outline,
            ButtonSize::Small,
            None,
            "Detach from frame",
            move |_, _, cx| {
                let g = next.clone();
                s_det.update(cx, |s, cx| on_save_graph(s, g, false, cx));
            },
        ));
    }

    // Sticky footer: Duplicate | Delete
    let s_dup = store.clone();
    let dup_node = node.clone();
    let g_dup = graph.clone();
    let s_del = store.clone();
    let del_id = node.id.clone();
    let g_del = graph.clone();
    let cb_after_del = on_close;

    let footer = div()
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py_3()
        .border_t_1()
        .border_color(theme.hairline)
        .bg(theme.card)
        .child(
            div().flex_1().min_w_0().child(
                div().w_full().child(button_with_id(
                    "inspector-dup",
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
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
                )),
            ),
        )
        .child(
            div().flex_1().min_w_0().child(
                div().w_full().child(button_with_id(
                    "inspector-del",
                    theme,
                    ButtonVariant::Destructive,
                    ButtonSize::Small,
                    Some(Icon::Trash2),
                    "Delete",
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
                )),
            ),
        );

    Some(
        div()
            .id("node-inspector-panel")
            .w(px(336.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .min_w_0()
            .bg(theme.card)
            .border_l_1()
            .border_color(theme.hairline)
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_4()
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
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme.muted_foreground)
                                    .child(kind_tag),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(15.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child(header_title),
                            ),
                    )
                    .child(icon_button_with_id(
                        "inspector-close",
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
                    .id("inspector-scroll")
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(footer),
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
    node: &lumina_core::graph::GraphNode,
    on_select_node: impl Fn(String, &mut Store, &mut Context<Store>) + Clone + 'static,
    on_save_graph: SaveGraphFn,
) -> Div {
    let node_id = node.id.as_str();
    struct SockDoc {
        id: String,
        label: String,
        member: bool,
        desc: &'static str,
    }
    let (in_socks, out_socks): (Vec<SockDoc>, Vec<SockDoc>) = match &node.data {
        GraphNodeData::Setup { .. } => (
            vec![],
            vec![SockDoc {
                id: "out".into(),
                label: "Traffic out".into(),
                member: false,
                desc: "Sends local SOCKS5/HTTP (or TUN) traffic into a Router, Group, Server, or WARP hop.",
            }],
        ),
        GraphNodeData::Group { .. } => (
            vec![
                SockDoc {
                    id: "in".into(),
                    label: "In".into(),
                    member: false,
                    desc: "Traffic routed into this Group.",
                },
                SockDoc {
                    id: "members".into(),
                    label: "Members".into(),
                    member: true,
                    desc: "Profiles or Servers that belong to this pool.",
                },
            ],
            vec![
                SockDoc {
                    id: "next".into(),
                    label: "Chain".into(),
                    member: false,
                    desc: "Optional next proxy hop chained after the chosen Group server.",
                },
                SockDoc {
                    id: "pool".into(),
                    label: "Pool".into(),
                    member: true,
                    desc: "Feeds this Group as a member of another Group.",
                },
            ],
        ),
        GraphNodeData::Subscription { .. } => (
            vec![],
            vec![SockDoc {
                id: "pool".into(),
                label: "Pool".into(),
                member: true,
                desc: "Feeds all servers in this subscription into a Group's Members socket.",
            }],
        ),
        GraphNodeData::Server { .. } | GraphNodeData::Warp { .. } => (
            vec![SockDoc {
                id: "in".into(),
                label: "In".into(),
                member: false,
                desc: "Inbound traffic sent directly through this hop.",
            }],
            vec![
                SockDoc {
                    id: "next".into(),
                    label: "Chain".into(),
                    member: false,
                    desc: "Optional next outbound hop.",
                },
                SockDoc {
                    id: "pool".into(),
                    label: "Pool".into(),
                    member: true,
                    desc: "Include this server inside a Group's Members pool.",
                },
            ],
        ),
        GraphNodeData::Router { branches, .. } => {
            let mut outs = vec![
                SockDoc {
                    id: "default".into(),
                    label: "Default".into(),
                    member: false,
                    desc: "Traffic that should go through the proxy.",
                },
                SockDoc {
                    id: "direct".into(),
                    label: "Direct".into(),
                    member: true,
                    desc: "Bypass traffic (or wire to custom handling).",
                },
            ];
            for br in branches {
                outs.push(SockDoc {
                    id: format!("branch:{}", br.id),
                    label: br.label.clone(),
                    member: false,
                    desc: "Custom rule branch output.",
                });
            }
            (
                vec![SockDoc {
                    id: "in".into(),
                    label: "In".into(),
                    member: false,
                    desc: "Receives traffic from an Input endpoint and evaluates region & custom rules.",
                }],
                outs,
            )
        }
        GraphNodeData::Balancer { .. } => (
            vec![SockDoc {
                id: "in".into(),
                label: "In".into(),
                member: false,
                desc: "Traffic entering the balancer.",
            }],
            vec![SockDoc {
                id: "out".into(),
                label: "Outputs".into(),
                member: false,
                desc: "Target outbounds balanced across.",
            }],
        ),
        GraphNodeData::Block { .. } => (
            vec![SockDoc {
                id: "in".into(),
                label: "In".into(),
                member: false,
                desc: "Traffic dropped or rejected here.",
            }],
            vec![],
        ),
        GraphNodeData::Dns { .. } => (
            vec![SockDoc {
                id: "in".into(),
                label: "In".into(),
                member: false,
                desc: "DNS queries entering this resolver.",
            }],
            vec![SockDoc {
                id: "out".into(),
                label: "Out".into(),
                member: false,
                desc: "Downstream proxy path.",
            }],
        ),
        GraphNodeData::Frame { .. } => (vec![], vec![]),
    };

    if in_socks.is_empty() && out_socks.is_empty() {
        return body;
    }

    let render_sock_box = |sock: &SockDoc, is_out: bool| {
        let wires: Vec<&GraphEdge> = graph
            .edges
            .iter()
            .filter(|e| {
                if is_out {
                    e.source == node_id && (e.source_handle == sock.id || (e.source_handle.is_empty() && sock.id == "out"))
                } else {
                    e.target == node_id && (e.target_handle == sock.id || (e.target_handle.is_empty() && sock.id == "in"))
                }
            })
            .collect();
        let dot_color = if sock.member {
            theme.muted_foreground
        } else {
            theme.primary_strong
        };
        let mut card = div()
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.field)
            .p_3()
            .flex()
            .flex_col()
            .gap_1p5()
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
                            .child(div().size(px(7.0)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.foreground)
                                    .child(sock.label.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme.muted_foreground)
                            .child(if sock.member { "Member" } else { "Traffic" }),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(16.0))
                    .text_color(theme.muted_foreground)
                    .child(sock.desc),
            );

        if !wires.is_empty() {
            let mut chips = div().flex().flex_wrap().gap_1p5().pt_1();
            for edge in wires {
                let peer_id = if is_out {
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
                let eid = edge.id.clone();
                let s_jump = store.clone();
                let cb_jump = on_select_node.clone();
                let s_rm = store.clone();
                let g_rm = graph.clone();
                let p_jump = peer_id.clone();

                chips = chips.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .rounded(px(RADIUS_MD))
                        .border_1()
                        .border_color(theme.hairline)
                        .bg(theme.card)
                        .pl_2()
                        .pr_1()
                        .py_0p5()
                        .child(
                            div()
                                .id(next_id())
                                .text_size(px(11.5))
                                .text_color(theme.foreground)
                                .cursor_pointer()
                                .child(peer_label)
                                .on_click(move |_, _, cx| {
                                    let p = p_jump.clone();
                                    let cb = cb_jump.clone();
                                    s_jump.update(cx, |s, cx| cb(p, s, cx));
                                }),
                        )
                        .child(
                            div()
                                .id(next_id())
                                .cursor_pointer()
                                .p_0p5()
                                .rounded(px(4.0))
                                .hover(|s| s.bg(theme.muted))
                                .child(icon(Icon::X, 11.0, theme.muted_foreground))
                                .on_click(move |_, _, cx| {
                                    let mut next = g_rm.clone();
                                    next.edges.retain(|e| e.id != eid);
                                    s_rm.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                                }),
                        ),
                );
            }
            card = card.child(chips);
        }
        card
    };

    body = body.child(separator(theme)).child(
        div()
            .text_size(px(13.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child("Inputs & outputs"),
    );

    body = body.child(
        div()
            .text_size(px(11.5))
            .text_color(theme.muted_foreground)
            .child("Inputs"),
    );
    if in_socks.is_empty() {
        body = body.child(
            div()
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.field)
                .px_3()
                .py_2()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("None — this block is an entry point"),
        );
    } else {
        for s in &in_socks {
            body = body.child(render_sock_box(s, false));
        }
    }

    body = body.child(
        div()
            .text_size(px(11.5))
            .text_color(theme.muted_foreground)
            .child("Outputs"),
    );
    if out_socks.is_empty() {
        body = body.child(
            div()
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.field)
                .px_3()
                .py_2()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("None — sink / terminal block"),
        );
    } else {
        for s in &out_socks {
            body = body.child(render_sock_box(s, true));
        }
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
    let label_val = label
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| setup_view.map(|s| s.setup.name.clone()))
        .unwrap_or_default();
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
    let sup_lbl = setup_view.map(|sv| sv.setup.clone());
    body = body.child(field_group(
        theme,
        "Input name",
        text_field(
            theme,
            &label_val,
            "Main, Work, Browser...",
            &focus_for(&format!("{node_id}:setup_lbl"), cx),
            move |val, _, cx| {
                let mut next = g_lbl.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_lbl) {
                    if let GraphNodeData::Setup { label, .. } = &mut n.data {
                        *label = if val.is_empty() { None } else { Some(val.clone()) };
                    }
                }
                let mut sup = sup_lbl.clone();
                s_lbl.update(cx, |s, cx| {
                    on_save_graph(s, next, false, cx);
                    if let Some(mut setup) = sup.take() {
                        if !val.trim().is_empty() {
                            setup.name = val;
                            s.command::<Value>("update_setup", json!({ "setup": setup }), cx);
                        }
                    }
                });
            },
        ),
    ));

    let s_host = store.clone();
    let nid_host = node_id.to_string();
    let g_host = graph.clone();
    let setup_opt = setup_view.map(|sv| sv.setup.clone());

    let preset_ip_btn = |ip: &'static str, id: &'static str| {
        let active = host_val.trim() == ip;
        let s_p = store.clone();
        let nid_p = node_id.to_string();
        let g_p = graph.clone();
        let sup_p = setup_view.map(|sv| sv.setup.clone());
        div()
            .id(id)
            .px_1p5()
            .py_0p5()
            .rounded(px(4.0))
            .border_1()
            .border_color(if active { theme.primary } else { theme.hairline })
            .bg(if active {
                theme.primary.opacity(0.14)
            } else {
                theme.field
            })
            .font_family(FONT_MONO)
            .text_size(px(10.5))
            .text_color(if active {
                theme.primary_strong
            } else {
                theme.muted_foreground
            })
            .cursor_pointer()
            .child(ip)
            .on_click(move |_, _, cx| {
                let mut next = g_p.clone();
                if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_p) {
                    if let GraphNodeData::Setup { listen_host, .. } = &mut n.data {
                        *listen_host = Some(ip.to_string());
                    }
                }
                let mut sup = sup_p.clone();
                s_p.update(cx, |s, cx| {
                    on_save_graph(s, next, false, cx);
                    if let Some(mut setup) = sup.take() {
                        setup.listen_host = ip.to_string();
                        s.command::<Value>("update_setup", json!({ "setup": setup }), cx);
                    }
                });
            })
    };

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Listen IP"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(preset_ip_btn("127.0.0.1", "setup-ip-local"))
                            .child(preset_ip_btn("0.0.0.0", "setup-ip-lan")),
                    ),
            )
            .child(text_field(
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
            )),
    );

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
                "SOCKS5 / Mixed port",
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
        let sid_exp = sv.setup.id.clone();
        let s_run = store.clone();
        let s_exp = store.clone();

        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div().flex_1().min_w_0().child(button_with_id(
                        "setup-toggle-run",
                        theme,
                        if running {
                            ButtonVariant::Destructive
                        } else {
                            ButtonVariant::Default
                        },
                        ButtonSize::Small,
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
                    )),
                )
                .child(button_with_id(
                    "setup-view-config",
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
                    Some(Icon::FileText),
                    "Config",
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

    let (diag_open, bench_dir, member_filter) = INSPECTOR_LOCAL.with(|st| {
        let st = st.borrow();
        (st.diag_open, st.bench_dir.clone(), st.member_filter.clone())
    });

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
        SelectOption::new("urlTest", "Automatic recovery"),
        SelectOption::new("select", "Fixed server"),
        SelectOption::new("fallback", "Fallback"),
    ];
    let kind_label = match group_kind {
        GroupKind::UrlTest => "Automatic recovery",
        GroupKind::Select => "Fixed server",
        GroupKind::Fallback => "Fallback",
    };
    let kind_help = match group_kind {
        GroupKind::UrlTest => "Keep the current path while it carries traffic. On failure, Lumina switches to a recently verified member of this Group.",
        GroupKind::Select => "Route all Group traffic through the chosen member server.",
        GroupKind::Fallback => "Prefer higher-priority members and fall back on failure.",
    };
    let s_ktog = store.clone();
    let s_kpick = store.clone();
    let nid_k = node_id.to_string();
    let g_k = graph.clone();
    let gid_k = group_id.map(String::from);

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(field_group(
                theme,
                "Selection",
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
            ))
            .child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(16.0))
                    .text_color(theme.muted_foreground)
                    .child(kind_help),
            ),
    );

    if let Some(gv) = group_id.and_then(|gid| bootstrap.groups.iter().find(|g| g.group.id == gid)) {
        if group_kind == GroupKind::UrlTest {
            let pick_opts = vec![
                SelectOption::new("latency", "Low latency"),
                SelectOption::new("speed", "Download speed"),
                SelectOption::new("uploadSpeed", "Upload speed"),
            ];
            let pick_lbl = match gv.group.auto.pick {
                GroupPick::Latency => "Low latency",
                GroupPick::Speed => "Download speed",
                GroupPick::UploadSpeed => "Upload speed",
            };
            let s_ptog = store.clone();
            let s_ppick = store.clone();
            let gid_p = gv.group.id.clone();
            let policy_p = gv.group.auto.clone();

            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(field_group(
                        theme,
                        "Recovery preference",
                        select_field(
                            theme,
                            pick_lbl,
                            &pick_opts,
                            open_select == Some("grp_pick"),
                            move |_, _, cx| {
                                INSPECTOR_LOCAL.with(|st| {
                                    let mut st = st.borrow_mut();
                                    st.open_select =
                                        if st.open_select.as_deref() == Some("grp_pick") {
                                            None
                                        } else {
                                            Some("grp_pick".to_string())
                                        };
                                });
                                s_ptog.update(cx, |_, cx| cx.notify());
                            },
                            move |val, _, cx| {
                                INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                                let mut pol = policy_p.clone();
                                pol.pick = match val.as_str() {
                                    "speed" => GroupPick::Speed,
                                    "uploadSpeed" => GroupPick::UploadSpeed,
                                    _ => GroupPick::Latency,
                                };
                                if matches!(pol.pick, GroupPick::Speed | GroupPick::UploadSpeed) {
                                    pol.speed_test_enabled = true;
                                }
                                s_ppick.update(cx, |s, cx| {
                                    s.command::<Value>(
                                        "save_group_policy",
                                        json!({ "groupId": gid_p, "policy": pol }),
                                        cx,
                                    );
                                });
                            },
                        ),
                    ))
                    .when(
                        matches!(gv.group.auto.pick, GroupPick::Speed | GroupPick::UploadSpeed),
                        |col| {
                            let s_iv = store.clone();
                            let gid_iv = gv.group.id.clone();
                            let pol_iv = gv.group.auto.clone();
                            let hours_str = gv.group.auto.speed_test_interval_hours.to_string();
                            col.child(field_group(
                                theme,
                                "Speed test interval (hours)",
                                text_field(
                                    theme,
                                    &hours_str,
                                    "6",
                                    &focus_for(&format!("{node_id}:grp_spd_iv"), cx),
                                    move |val, _, cx| {
                                        let Ok(h) = val.trim().parse::<u32>() else {
                                            return;
                                        };
                                        let mut pol = pol_iv.clone();
                                        pol.speed_test_interval_hours = h.max(1);
                                        pol.speed_test_enabled = true;
                                        s_iv.update(cx, |s, cx| {
                                            s.command::<Value>(
                                                "save_group_policy",
                                                json!({ "groupId": gid_iv, "policy": pol }),
                                                cx,
                                            );
                                        });
                                    },
                                ),
                            ))
                        },
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .line_height(px(16.0))
                            .text_color(theme.muted_foreground)
                            .child("Recovery verifies connectivity first. Speed preferences use periodic Setup path tests where the complete path can be tested, and use latency when speed results are unavailable."),
                    ),
            );
        }

        if let Some(summary) = gv.group.last_summary.as_ref().filter(|s| !s.is_empty()) {
            let gid_c = gv.group.id.clone();
            let s_c = store.clone();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(theme.hairline)
                    .bg(theme.field)
                    .px_3()
                    .py_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .text_color(theme.muted_foreground)
                            .child(summary.clone()),
                    )
                    .when(gv.running, |r| {
                        r.child(button_with_id(
                            "grp-cancel",
                            theme,
                            ButtonVariant::Destructive,
                            ButtonSize::ExtraSmall,
                            None,
                            "Cancel",
                            move |_, _, cx| {
                                s_c.update(cx, |s, cx| {
                                    s.command::<Value>(
                                        "cancel_group_policy",
                                        json!({ "groupId": gid_c }),
                                        cx,
                                    );
                                });
                            },
                        ))
                    }),
            );
        }

        // Collapsible Diagnostics and benchmark
        let s_dtog = store.clone();
        let s_lat = store.clone();
        let gid_lat = gv.group.id.clone();
        let s_btog = store.clone();
        let s_bpick = store.clone();
        let s_brun = store.clone();
        let gid_brun = gv.group.id.clone();
        let dir_opts = vec![
            SelectOption::new("download", "Download"),
            SelectOption::new("upload", "Upload"),
            SelectOption::new("both", "Both"),
        ];
        let dir_lbl = match bench_dir.as_str() {
            "upload" => "Upload",
            "both" => "Both",
            _ => "Download",
        };
        let bench_dir_run = bench_dir.clone();

        let mut diag_box = div()
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.field)
            .p_3()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(
                div()
                    .id("grp-diag-toggle")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .child(icon(
                        if diag_open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        13.0,
                        theme.muted_foreground,
                    ))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child("Diagnostics and benchmark"),
                    )
                    .on_click(move |_, _, cx| {
                        INSPECTOR_LOCAL.with(|st| {
                            let mut st = st.borrow_mut();
                            st.diag_open = !st.diag_open;
                        });
                        s_dtog.update(cx, |_, cx| cx.notify());
                    }),
            );

        if diag_open {
            diag_box = diag_box
                .child(button_with_id(
                    "grp-measure-latency",
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::Small,
                    Some(Icon::RefreshCw),
                    "Measure latency",
                    move |_, _, cx| {
                        s_lat.update(cx, |s, cx| {
                            s.command::<Value>(
                                "run_group_policy",
                                json!({ "groupId": gid_lat }),
                                cx,
                            );
                        });
                    },
                ))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(field_group(
                            theme,
                            "Benchmark direction",
                            select_field(
                                theme,
                                dir_lbl,
                                &dir_opts,
                                open_select == Some("grp_bench_dir"),
                                move |_, _, cx| {
                                    INSPECTOR_LOCAL.with(|st| {
                                        let mut st = st.borrow_mut();
                                        st.open_select =
                                            if st.open_select.as_deref() == Some("grp_bench_dir") {
                                                None
                                            } else {
                                                Some("grp_bench_dir".to_string())
                                            };
                                    });
                                    s_btog.update(cx, |_, cx| cx.notify());
                                },
                                move |val, _, cx| {
                                    INSPECTOR_LOCAL.with(|st| {
                                        let mut st = st.borrow_mut();
                                        st.open_select = None;
                                        st.bench_dir = val;
                                    });
                                    s_bpick.update(cx, |_, cx| cx.notify());
                                },
                            ),
                        )))
                        .child(button_with_id(
                            "grp-run-bench",
                            theme,
                            ButtonVariant::Secondary,
                            ButtonSize::Small,
                            Some(Icon::Zap),
                            "Run benchmark",
                            move |_, _, cx| {
                                s_brun.update(cx, |s, cx| {
                                    s.command::<Value>(
                                        "start_group_speed_test",
                                        json!({
                                            "groupId": gid_brun,
                                            "direction": bench_dir_run,
                                            "sizeMb": 5,
                                            "limit": 10,
                                        }),
                                        cx,
                                    );
                                });
                            },
                        )),
                );
        }
        body = body.child(diag_box);

        // Subscription updates for profiles feeding this group
        if !gv.group.profile_ids.is_empty() {
            body = body.child(
                div()
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Subscription updates"),
            );
            for pid in &gv.group.profile_ids {
                if let Some(prof) = bootstrap.profiles.iter().find(|p| &p.id == pid) {
                    let key = format!("grp_prof_upd_{}", prof.id);
                    let opts = vec![
                        SelectOption::new("0", "Off"),
                        SelectOption::new("1", "1h"),
                        SelectOption::new("6", "6h"),
                        SelectOption::new("12", "12h"),
                        SelectOption::new("24", "24h"),
                    ];
                    let lbl = if prof.auto_update_hours == 0 {
                        "Off".to_string()
                    } else {
                        format!("{}h", prof.auto_update_hours)
                    };
                    let s_pt = store.clone();
                    let s_pp = store.clone();
                    let k1 = key.clone();
                    let p_id = prof.id.clone();
                    let p_name = prof.name.clone();
                    let p_url = prof.url.clone();

                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .rounded(px(RADIUS_MD))
                            .border_1()
                            .border_color(theme.hairline)
                            .bg(theme.field)
                            .px_3()
                            .py_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(theme.foreground)
                                    .child(display_name(&prof.name)),
                            )
                            .child(div().w(px(92.0)).child(select_field(
                                theme,
                                &lbl,
                                &opts,
                                open_select == Some(key.as_str()),
                                move |_, _, cx| {
                                    INSPECTOR_LOCAL.with(|st| {
                                        let mut st = st.borrow_mut();
                                        st.open_select =
                                            if st.open_select.as_deref() == Some(k1.as_str()) {
                                                None
                                            } else {
                                                Some(k1.clone())
                                            };
                                    });
                                    s_pt.update(cx, |_, cx| cx.notify());
                                },
                                move |val, _, cx| {
                                    INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                                    let hrs = val.parse::<u32>().unwrap_or(0);
                                    s_pp.update(cx, |s, cx| {
                                        s.command::<Value>(
                                            "update_profile_meta",
                                            json!({
                                                "profileId": p_id,
                                                "name": p_name,
                                                "url": p_url,
                                                "autoUpdateHours": hrs,
                                            }),
                                            cx,
                                        );
                                    });
                                },
                            ))),
                    );
                }
            }
        }

        // Members (N) filter + list
        let s_flt = store.clone();
        let needle = member_filter.trim().to_lowercase();
        let filtered: Vec<_> = gv
            .servers
            .iter()
            .filter(|srv| {
                needle.is_empty()
                    || srv.name.to_lowercase().contains(&needle)
                    || srv.server.to_lowercase().contains(&needle)
            })
            .collect();

        body = body
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(format!("Members ({})", gv.servers.len())),
                    ),
            )
            .child(text_field(
                theme,
                &member_filter,
                "Filter members…",
                &focus_for(&format!("{node_id}:grp_flt"), cx),
                move |val, _, cx| {
                    INSPECTOR_LOCAL.with(|st| st.borrow_mut().member_filter = val);
                    s_flt.update(cx, |_, cx| cx.notify());
                },
            ));

        for (idx, srv) in filtered.into_iter().take(18).enumerate() {
            let active =
                srv.active || gv.group.active_fingerprint.as_deref() == Some(srv.fingerprint.as_str());
            let s_pick = store.clone();
            let gid_pick = gv.group.id.clone();
            let fp_pick = srv.fingerprint.clone();
            let metric_txt = srv
                .speed_mbps
                .map(|sp| format!("↓{sp:.1}M"))
                .or_else(|| srv.latency_ms.map(|m| format!("{m}ms")))
                .unwrap_or_else(|| "—".to_string());
            body = body.child(
                div()
                    .id(gpui::ElementId::Name(format!("grp-srv-{idx}").into()))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(if active { theme.primary } else { theme.hairline })
                    .bg(if active {
                        theme.primary.opacity(0.12)
                    } else {
                        theme.field
                    })
                    .px_3()
                    .py_1p5()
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
                            .text_color(if active {
                                theme.primary_strong
                            } else {
                                theme.muted_foreground
                            })
                            .child(metric_txt),
                    )
                    .on_click(move |_, _, cx| {
                        s_pick.update(cx, |s, cx| {
                            s.command::<Value>(
                                "select_group_member",
                                json!({ "groupId": gid_pick, "fingerprint": fp_pick }),
                                cx,
                            );
                        });
                    }),
            );
        }
    } else if !bootstrap.groups.is_empty() {
        let g_opts: Vec<SelectOption> = bootstrap
            .groups
            .iter()
            .map(|g| SelectOption::new(&g.group.id, format!("{} ({})", g.group.name, g.servers.len())))
            .collect();
        let s_atog = store.clone();
        let s_apick = store.clone();
        let nid_a = node_id.to_string();
        let g_a = graph.clone();
        let groups_snap: Vec<(String, String, GroupKind)> = bootstrap
            .groups
            .iter()
            .map(|g| (g.group.id.clone(), g.group.name.clone(), g.group.kind.clone()))
            .collect();

        body = body.child(field_group(
            theme,
            "Attach saved Group",
            select_field(
                theme,
                "Choose a Group…",
                &g_opts,
                open_select == Some("grp_attach"),
                move |_, _, cx| {
                    INSPECTOR_LOCAL.with(|st| {
                        let mut st = st.borrow_mut();
                        st.open_select = if st.open_select.as_deref() == Some("grp_attach") {
                            None
                        } else {
                            Some("grp_attach".to_string())
                        };
                    });
                    s_atog.update(cx, |_, cx| cx.notify());
                },
                move |val, _, cx| {
                    INSPECTOR_LOCAL.with(|st| st.borrow_mut().open_select = None);
                    let mut next = g_a.clone();
                    let found = groups_snap.iter().find(|(id, _, _)| id == &val);
                    if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_a) {
                        if let GraphNodeData::Group {
                            group_id,
                            name,
                            group_kind,
                            ..
                        } = &mut n.data
                        {
                            *group_id = Some(val.clone());
                            if let Some((_, gname, gkind)) = found {
                                *name = gname.clone();
                                *group_kind = gkind.clone();
                            }
                        }
                    }
                    s_apick.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                },
            ),
        ));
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
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
    let profile_opts: Vec<SelectOption> = bootstrap
        .profiles
        .iter()
        .map(|p| SelectOption::new(&p.id, format!("{} ({})", display_name(&p.name), p.nodes.len())))
        .collect();
    let prof_obj = bootstrap.profiles.iter().find(|p| p.id == profile_id);
    let prof_label = prof_obj
        .map(|p| format!("{} ({})", display_name(&p.name), p.nodes.len()))
        .unwrap_or_else(|| "Select profile...".to_string());

    let s_pt = store.clone();
    let s_pp = store.clone();
    let s_ref = store.clone();
    let nid_p = node_id.to_string();
    let g_p = graph.clone();
    let pid_ref = profile_id.to_string();

    body = body.child(field_group(
        theme,
        "Profile",
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(select_field(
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
            )))
            .when(!pid_ref.is_empty(), |row| {
                row.child(icon_button_with_id(
                    "sub-refresh",
                    theme,
                    ButtonVariant::Outline,
                    ButtonSize::IconSmall,
                    Icon::RefreshCw,
                    move |_, _, cx| {
                        s_ref.update(cx, |s, cx| {
                            s.command::<Value>(
                                "update_profile",
                                json!({ "profileId": pid_ref }),
                                cx,
                            );
                        });
                    },
                ))
            }),
    ));

    if let Some(prof) = prof_obj {
        let count = prof.nodes.len();
        body = body.child(
            div()
                .rounded(px(RADIUS_LG))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.field)
                .p_3()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("Server pool"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(12.5))
                                .text_color(theme.foreground)
                                .child(format!(
                                    "{count} {}",
                                    if count == 1 { "config" } else { "configs" }
                                )),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(16.0))
                        .text_color(theme.muted_foreground)
                        .child("Connect this node's Pool socket to a Group's Members socket to route, test, and auto-select servers."),
                ),
        );

        let hrs_str = prof.auto_update_hours.to_string();
        let s_hrs = store.clone();
        let pid_u = prof.id.clone();
        let pname_u = prof.name.clone();
        let purl_u = prof.url.clone();
        body = body.child(field_group(
            theme,
            "Auto-update interval (h, 0 = off)",
            text_field(
                theme,
                &hrs_str,
                "12",
                &focus_for(&format!("{node_id}:sub_hrs"), cx),
                move |val, _, cx| {
                    let Ok(hrs) = val.trim().parse::<u32>() else {
                        return;
                    };
                    s_hrs.update(cx, |s, cx| {
                        s.command::<Value>(
                            "update_profile_meta",
                            json!({
                                "profileId": pid_u,
                                "name": pname_u,
                                "url": purl_u,
                                "autoUpdateHours": hrs,
                            }),
                            cx,
                        );
                    });
                },
            ),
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
    _label: Option<&str>,
    region_preset: RegionPreset,
    bypass_lan: bool,
    rules: &[GraphRouteRule],
    branches: &[GraphBranch],
    open_select: Option<&str>,
    on_save_graph: SaveGraphFn,
    cx: &mut App,
) -> Div {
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
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Bypass private LAN IPs"),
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

    // Split output branches
    let (new_br_name, new_r_match, new_r_target, new_r_val) = INSPECTOR_LOCAL.with(|st| {
        let st = st.borrow();
        (
            st.new_branch_name.clone(),
            st.new_rule_match.clone(),
            st.new_rule_target.clone(),
            st.new_rule_value.clone(),
        )
    });
    let s_br_in = store.clone();
    let s_add_br = store.clone();
    let nid_br = node_id.to_string();
    let g_br = graph.clone();

    body = body.child(field_group(
        theme,
        "Split output branches",
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(text_field(
                theme,
                &new_br_name,
                "e.g. AI / Streaming",
                &focus_for(&format!("{node_id}:new_br"), cx),
                move |val, _, cx| {
                    INSPECTOR_LOCAL.with(|st| st.borrow_mut().new_branch_name = val);
                    s_br_in.update(cx, |_, cx| cx.notify());
                },
            )))
            .child(icon_button_with_id(
                "rtr-add-br",
                theme,
                ButtonVariant::Outline,
                ButtonSize::IconSmall,
                Icon::Plus,
                move |_, _, cx| {
                    let typed = INSPECTOR_LOCAL.with(|st| {
                        let mut st = st.borrow_mut();
                        let s = st.new_branch_name.trim().to_string();
                        st.new_branch_name.clear();
                        s
                    });
                    let mut next = g_br.clone();
                    if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_br) {
                        if let GraphNodeData::Router { branches, .. } = &mut n.data {
                            let idx = branches.len() + 1;
                            let lbl = if typed.is_empty() {
                                format!("Branch {idx}")
                            } else {
                                typed
                            };
                            branches.push(GraphBranch {
                                id: format!("branch{idx}"),
                                label: lbl,
                            });
                        }
                    }
                    s_add_br.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                },
            )),
    ));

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

    // Routing rules builder + list
    let match_opts = vec![
        SelectOption::new("domainSuffix", "Domain suffix"),
        SelectOption::new("domainExact", "Domain exact"),
        SelectOption::new("domainKeyword", "Domain keyword"),
        SelectOption::new("ipCidr", "IP CIDR"),
        SelectOption::new("port", "Port"),
    ];
    let match_lbl = match new_r_match.as_str() {
        "domainExact" => "Domain exact",
        "domainKeyword" => "Domain keyword",
        "ipCidr" => "IP CIDR",
        "port" => "Port",
        _ => "Domain suffix",
    };

    let mut target_opts = vec![
        SelectOption::new("direct", "Direct"),
        SelectOption::new("default", "Default"),
        SelectOption::new("block", "Block"),
    ];
    for br in branches {
        target_opts.push(SelectOption::new(format!("branch:{}", br.id), &br.label));
    }
    let target_lbl = target_opts
        .iter()
        .find(|o| o.value == new_r_target)
        .map(|o| o.label.clone())
        .unwrap_or_else(|| "Direct".to_string());

    let s_mt = store.clone();
    let s_mp = store.clone();
    let s_tt = store.clone();
    let s_tp = store.clone();
    let s_vi = store.clone();
    let s_add_ru = store.clone();
    let nid_ru = node_id.to_string();
    let g_ru = graph.clone();

    body = body.child(field_group(
        theme,
        "Routing rules",
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(select_field(
                        theme,
                        match_lbl,
                        &match_opts,
                        open_select == Some("rtr_new_match"),
                        move |_, _, cx| {
                            INSPECTOR_LOCAL.with(|st| {
                                let mut st = st.borrow_mut();
                                st.open_select =
                                    if st.open_select.as_deref() == Some("rtr_new_match") {
                                        None
                                    } else {
                                        Some("rtr_new_match".to_string())
                                    };
                            });
                            s_mt.update(cx, |_, cx| cx.notify());
                        },
                        move |val, _, cx| {
                            INSPECTOR_LOCAL.with(|st| {
                                let mut st = st.borrow_mut();
                                st.open_select = None;
                                st.new_rule_match = val;
                            });
                            s_mp.update(cx, |_, cx| cx.notify());
                        },
                    )))
                    .child(div().w(px(116.0)).child(select_field(
                        theme,
                        &target_lbl,
                        &target_opts,
                        open_select == Some("rtr_new_target"),
                        move |_, _, cx| {
                            INSPECTOR_LOCAL.with(|st| {
                                let mut st = st.borrow_mut();
                                st.open_select =
                                    if st.open_select.as_deref() == Some("rtr_new_target") {
                                        None
                                    } else {
                                        Some("rtr_new_target".to_string())
                                    };
                            });
                            s_tt.update(cx, |_, cx| cx.notify());
                        },
                        move |val, _, cx| {
                            INSPECTOR_LOCAL.with(|st| {
                                let mut st = st.borrow_mut();
                                st.open_select = None;
                                st.new_rule_target = val;
                            });
                            s_tp.update(cx, |_, cx| cx.notify());
                        },
                    ))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(text_field(
                        theme,
                        &new_r_val,
                        "openai.com",
                        &focus_for(&format!("{node_id}:new_rule_val"), cx),
                        move |val, _, cx| {
                            INSPECTOR_LOCAL.with(|st| st.borrow_mut().new_rule_value = val);
                            s_vi.update(cx, |_, cx| cx.notify());
                        },
                    )))
                    .child(button_with_id(
                        "rtr-add-rule",
                        theme,
                        ButtonVariant::Outline,
                        ButtonSize::Small,
                        None,
                        "Add",
                        move |_, _, cx| {
                            let (mt_s, tgt, pat) = INSPECTOR_LOCAL.with(|st| {
                                let mut st = st.borrow_mut();
                                let v = st.new_rule_value.trim().to_string();
                                st.new_rule_value.clear();
                                (st.new_rule_match.clone(), st.new_rule_target.clone(), v)
                            });
                            if pat.is_empty() {
                                return;
                            }
                            let mt = match mt_s.as_str() {
                                "domainExact" => RuleMatchType::Domain,
                                "domainKeyword" => RuleMatchType::DomainKeyword,
                                "ipCidr" => RuleMatchType::IpCidr,
                                "port" => RuleMatchType::Port,
                                _ => RuleMatchType::DomainSuffix,
                            };
                            let mut next = g_ru.clone();
                            if let Some(n) = next.nodes.iter_mut().find(|n| n.id == nid_ru) {
                                if let GraphNodeData::Router { rules, .. } = &mut n.data {
                                    rules.push(GraphRouteRule {
                                        id: format!("r-{}", rules.len() + 1),
                                        enabled: true,
                                        match_type: mt,
                                        value: pat,
                                        target: tgt,
                                        note: None,
                                    });
                                }
                            }
                            s_add_ru.update(cx, |s, cx| on_save_graph(s, next, false, cx));
                        },
                    )),
            ),
    ));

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
                .gap_1p5()
                .child(
                    div()
                        .rounded(px(4.0))
                        .bg(theme.muted)
                        .px_1p5()
                        .py_0p5()
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .child(rule.target.clone()),
                )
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
