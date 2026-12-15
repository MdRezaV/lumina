//! The page that draws the setups as a graph.
//!
//! The service holds a routing graph: a set of nodes (input endpoints,
//! groups, profiles, routers, multi-hop chains) and the wires between them.
//! This page draws that graph the way the web interface draws it: the nodes
//! are cards on a dotted ground, the wires are curves between the sockets of
//! the cards, and the tools around the canvas edit the graph.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::canvas;
use gpui::div;
use gpui::point;
use gpui::prelude::*;
use gpui::px;
use gpui::{App, ClipboardItem, Context, Div, Entity, Hsla, PathBuilder, Pixels, Window};
use lumina_core::graph::{
    GraphEdgeKind, GraphNode, GraphNodeData, RoutingGraph, SubscriptionSelectionMode,
};
use lumina_core::models::{GroupKind, GroupView, Profile, ProxyProtocol, Setup, SetupView};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::app::store::Store;
use crate::theme::{Theme, FONT_MONO, RADIUS_LG, RADIUS_MD, RADIUS_SM, RADIUS_XL};
use crate::ui::icons::Icon;
use crate::ui::kit::{
    badge, button_with_icon, icon, icon_button, mono, page_header, protocol_badge, BadgeVariant,
    ButtonSize, ButtonVariant,
};

/// The width of a node card.
const CARD_W: f32 = 232.0;
/// The height of the head of a node card.
const HEAD_H: f32 = 52.0;
/// The height of one row of sockets.
const ROW_H: f32 = 28.0;
/// The gap between two columns of the canvas.
const COLUMN_GAP: f32 = 12.0;
/// The gap between two nodes of the same column.
const ROW_GAP: f32 = 20.0;
/// Where the graph starts on the canvas.
const ORIGIN: f32 = 48.0;
/// The most columns that fit on the canvas before the graph wraps.
const MAX_COLUMNS: usize = 4;
/// The step of the dotted ground.
const GRID: f32 = 20.0;

/// Where the menus of the toolbar open on the canvas.
const MENU_PROBLEMS_X: f32 = 14.0;
const MENU_ADD_NODE_X: f32 = 190.0;
const MENU_TEMPLATES_X: f32 = 328.0;
const MENU_MORE_X: f32 = 476.0;

/// The menus of the page, kept between the frames.
#[derive(Default)]
struct Local {
    open: Option<String>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// Draws the page.
pub fn render(store: &Entity<Store>, theme: &Theme, _window: &mut Window, cx: &mut App) -> Div {
    let bootstrap = store.read(cx).bootstrap.clone();
    let graph = bootstrap
        .as_ref()
        .map(|state| state.graph.clone())
        .unwrap_or_default();
    let setups = bootstrap
        .as_ref()
        .map(|state| state.setups.clone())
        .unwrap_or_default();
    let profiles = bootstrap
        .as_ref()
        .map(|state| state.profiles.clone())
        .unwrap_or_default();
    let groups = bootstrap
        .as_ref()
        .map(|state| state.groups.clone())
        .unwrap_or_default();
    let warp_ready = bootstrap
        .as_ref()
        .map(|state| state.settings.warp_config.is_some())
        .unwrap_or(false);

    let shapes: HashMap<String, Shape> = graph
        .nodes
        .iter()
        .map(|node| {
            (
                node.id.clone(),
                shape_of(node, &setups, &profiles, &groups, warp_ready),
            )
        })
        .collect();
    let places = place_nodes(&graph, &shapes);
    let problems = check_graph(&graph, &setups, &profiles, &groups);
    let errors = problems.iter().filter(|p| p.severity == "error").count();
    let warnings = problems.len() - errors;
    let live = live_nodes(&graph, &setups);
    let wiring = wiring_of(&graph);
    let open = LOCAL.with(|local| local.borrow().open.clone());

    // The row of tools under the heading.
    let mut tools = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .border_b_1()
        .border_color(theme.hairline)
        .bg(theme.canvas);

    // The state of the graph: valid, or the number of the problems.
    let (mark, word, tone) = if errors > 0 {
        (Icon::AlertCircle, format!("{errors} error(s)"), theme.danger)
    } else if warnings > 0 {
        (Icon::AlertCircle, format!("{warnings} warning(s)"), theme.warning)
    } else {
        (Icon::CircleDot, "Valid".to_string(), theme.success)
    };
    let mut validity = div()
        .id(crate::ui::kit::next_id())
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(32.0))
        .px_3()
        .rounded(px(RADIUS_MD))
        .text_size(px(12.8))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(tone)
        .cursor_pointer()
        .hover(|style| style.bg(theme.muted))
        .child(icon(mark, 16.0, tone))
        .child(word);
    if open.as_deref() == Some("problems") {
        validity = validity.child(icon(Icon::ChevronDown, 14.0, theme.muted_foreground));
    }
    validity = validity.on_click({
        let target = store.clone();
        move |_event, _window, cx| {
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.open = if local.open.as_deref() == Some("problems") {
                    None
                } else {
                    Some("problems".to_string())
                };
            });
            target.update(cx, |_store, cx| cx.notify());
        }
    });
    tools = tools.child(validity);

    // A new input endpoint.
    let input_name = format!("Input {}", setups.len() + 1);
    let input_target = store.clone();
    tools = tools.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Small,
        Some(Icon::Plus),
        "Input",
        move |_event, _window, cx| {
            let target = input_target.clone();
            let name = input_name.clone();
            run::<Setup, _>(
                &target,
                "create_setup",
                json!({ "name": name }),
                move |store, setup, cx| {
                    let mut graph = store
                        .bootstrap
                        .as_ref()
                        .map(|state| state.graph.clone())
                        .unwrap_or_default();
                    let spot = free_spot(&graph);
                    graph.nodes.push(GraphNode {
                        id: unique_id("setup"),
                        x: spot.0,
                        y: spot.1,
                        width: None,
                        height: None,
                        parent_id: None,
                        data: GraphNodeData::Setup {
                            setup_id: setup.id.clone(),
                            label: Some(setup.name.clone()),
                            listen_host: Some(setup.listen_host.clone()),
                            mixed_port: Some(setup.mixed_port),
                            http_port: Some(setup.http_port),
                        },
                    });
                    save_graph(store, graph, cx);
                },
                cx,
            );
        },
    ));

    // The kinds of node that can be added.
    let add_target = store.clone();
    tools = tools.child(split_button(
        theme,
        Icon::Plus,
        "Add node",
        Icon::ChevronDown,
        move |_event, _window, cx| {
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.open = if local.open.as_deref() == Some("add-node") {
                    None
                } else {
                    Some("add-node".to_string())
                };
            });
            add_target.update(cx, |_store, cx| cx.notify());
        },
    ));

    // The shapes that are ready to use.
    let templates_target = store.clone();
    tools = tools.child(split_button(
        theme,
        Icon::Zap,
        "Templates",
        Icon::ChevronDown,
        move |_event, _window, cx| {
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.open = if local.open.as_deref() == Some("templates") {
                    None
                } else {
                    Some("templates".to_string())
                };
            });
            templates_target.update(cx, |_store, cx| cx.notify());
        },
    ));

    // The rest of the page.
    let more_target = store.clone();
    tools = tools.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::Small,
        Icon::MoreHorizontal,
        move |_event, _window, cx| {
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.open = if local.open.as_deref() == Some("more") {
                    None
                } else {
                    Some("more".to_string())
                };
            });
            more_target.update(cx, |_store, cx| cx.notify());
        },
    ));

    tools = tools.child(div().flex_1());
    tools = tools.child(
        div()
            .flex_none()
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child(if errors > 0 {
                "Saved with issues"
            } else {
                "All saved"
            }),
    );

    let header = page_header(
        theme,
        "Setups",
        Some("Wire input endpoints to profiles, groups, routers, and multi-hop chains.".to_string()),
        None,
    );

    // The canvas: the ground, the wires and the cards.
    let mut area = div()
        .flex_1()
        .min_h_0()
        .relative()
        .overflow_hidden()
        .bg(theme.canvas);

    let wires = wires_of(&graph, &shapes, &places);
    let dot_color = theme.hairline;
    let traffic_color = theme.primary_strong;
    let member_color = theme.muted_foreground;
    area = area.child(
        canvas(
            move |bounds, _window, _cx| bounds,
            move |bounds, _state, window, _cx| {
                paint_ground(bounds, window, dot_color);
                for wire in &wires {
                    paint_wire(bounds, wire, window, traffic_color, member_color);
                }
            },
        )
        .absolute()
        .inset_0(),
    );

    for node in &graph.nodes {
        let shape = match shapes.get(&node.id) {
            Some(shape) => shape,
            None => continue,
        };
        let place = match places.get(&node.id) {
            Some(place) => *place,
            None => continue,
        };
        let card = node_card(
            store,
            theme,
            node,
            shape,
            &setups,
            &profiles,
            &groups,
            &wiring,
            live.contains(&node.id),
        );
        area = area.child(card.absolute().left(px(place.0)).top(px(place.1)));
    }

    // The tools on the edge of the canvas.
    area = area.child(left_tools(store, theme, &graph));
    area = area.child(bottom_tools(store, theme, &graph));

    // The menus of the row of tools.
    if open.as_deref() == Some("problems") {
        area = area.child(problems_menu(theme, &problems).absolute().left(px(MENU_PROBLEMS_X)).top(px(6.0)));
    }
    if open.as_deref() == Some("add-node") {
        let menu = add_node_menu(store, theme, &profiles, &groups);
        area = area.child(menu.absolute().left(px(MENU_ADD_NODE_X)).top(px(6.0)));
    }
    if open.as_deref() == Some("templates") {
        let menu = templates_menu(store, theme, &profiles, &groups);
        area = area.child(menu.absolute().left(px(MENU_TEMPLATES_X)).top(px(6.0)));
    }
    if open.as_deref() == Some("more") {
        let menu = more_menu(store, theme, &graph);
        area = area.child(menu.absolute().left(px(MENU_MORE_X)).top(px(6.0)));
    }

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(header)
        .child(tools)
        .child(area)
}

/// What one node card shows.
struct Shape {
    /// The mark of the kind of the node.
    mark: Icon,
    /// The line under the name of the node.
    role: String,
    /// The name of the node.
    title: String,
    /// The pill on the trailing edge of the head.
    badge: Badge,
    /// The height of the body of the card.
    body_h: f32,
    /// The rows of sockets under the body.
    rows: Vec<Row>,
    /// The height of the whole card.
    height: f32,
}

/// The pill on the trailing edge of the head of a card.
enum Badge {
    None,
    Pill(BadgeVariant, String),
    Status(String),
}

/// One row of sockets of a card.
struct Row {
    left: Option<Socket>,
    right: Option<Socket>,
}

/// One socket of a card.
struct Socket {
    id: String,
    label: String,
    /// A member socket carries the servers of a group, not the traffic.
    member: bool,
}

impl Socket {
    fn traffic(id: &str, label: &str) -> Self {
        Socket {
            id: id.to_string(),
            label: label.to_string(),
            member: false,
        }
    }

    fn member(id: &str, label: &str) -> Self {
        Socket {
            id: id.to_string(),
            label: label.to_string(),
            member: true,
        }
    }
}

/// The sockets of every kind of node.
fn socket_rows(node: &GraphNode) -> Vec<Row> {
    match &node.data {
        GraphNodeData::Setup { .. } => vec![Row {
            left: None,
            right: Some(Socket::traffic("out", "Traffic out")),
        }],
        GraphNodeData::Group { .. } => vec![
            Row {
                left: Some(Socket::traffic("in", "In")),
                right: Some(Socket::traffic("next", "Chain")),
            },
            Row {
                left: Some(Socket::member("members", "Members")),
                right: Some(Socket::member("pool", "Pool")),
            },
        ],
        GraphNodeData::Subscription { .. } => vec![Row {
            left: None,
            right: Some(Socket::member("pool", "Pool")),
        }],
        GraphNodeData::Server { .. } | GraphNodeData::Warp { .. } => vec![
            Row {
                left: Some(Socket::traffic("in", "In")),
                right: Some(Socket::traffic("next", "Chain")),
            },
            Row {
                left: None,
                right: Some(Socket::member("pool", "Pool")),
            },
        ],
        GraphNodeData::Router { branches, .. } => {
            let mut rows = vec![
                Row {
                    left: Some(Socket::traffic("in", "In")),
                    right: Some(Socket::traffic("default", "Default")),
                },
                Row {
                    left: None,
                    right: Some(Socket::member("direct", "Direct")),
                },
            ];
            for branch in branches {
                rows.push(Row {
                    left: None,
                    right: Some(Socket::traffic(
                        &format!("branch:{}", branch.id),
                        &branch.label,
                    )),
                });
            }
            rows
        }
        GraphNodeData::Balancer { .. } => vec![Row {
            left: Some(Socket::traffic("in", "In")),
            right: Some(Socket::traffic("out", "Outputs")),
        }],
        GraphNodeData::Block { .. } => vec![Row {
            left: Some(Socket::traffic("in", "In")),
            right: None,
        }],
        GraphNodeData::Dns { .. } => vec![Row {
            left: Some(Socket::traffic("in", "In")),
            right: Some(Socket::traffic("out", "Out")),
        }],
        GraphNodeData::Frame { .. } => Vec::new(),
    }
}

/// What a node of the graph shows.
fn shape_of(
    node: &GraphNode,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
    warp_ready: bool,
) -> Shape {
    let (mark, role, title, badge, body_h) = match &node.data {
        GraphNodeData::Setup { setup_id, label, .. } => {
            let setup = setups.iter().find(|setup| &setup.setup.id == setup_id);
            let status = setup
                .map(|setup| crate::app::format::status_str(&setup.status).to_string())
                .unwrap_or_else(|| "disconnected".to_string());
            let title = match label.clone() {
                Some(label) if !label.is_empty() => label,
                _ => setup
                    .map(|setup| setup.setup.name.clone())
                    .unwrap_or_else(|| "Input".to_string()),
            };
            (
                Icon::Network,
                "Input endpoint".to_string(),
                title,
                Badge::Status(status),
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
                .and_then(|id| groups.iter().find(|group| &group.group.id == id));
            let title = if name.is_empty() {
                view.map(|view| view.group.name.clone())
                    .unwrap_or_else(|| "Group".to_string())
            } else {
                name.clone()
            };
            let kind_label = match group_kind {
                GroupKind::Select => "Fixed server",
                _ => "Automatic recovery",
            };
            (
                Icon::Users,
                "Group".to_string(),
                title,
                Badge::Pill(BadgeVariant::Neutral, kind_label.to_string()),
                50.0,
            )
        }
        GraphNodeData::Subscription { profile_id, .. } => {
            let profile = profiles.iter().find(|profile| &profile.id == profile_id);
            let title = profile
                .map(|profile| profile.name.clone())
                .unwrap_or_else(|| "Select profile".to_string());
            let body_h = if profile
                .as_ref()
                .map(|profile| profile.url.is_some())
                .unwrap_or(false)
            {
                58.0
            } else {
                38.0
            };
            (
                Icon::FolderSync,
                "Profile".to_string(),
                title,
                Badge::Pill(BadgeVariant::Neutral, "Pool".to_string()),
                body_h,
            )
        }
        GraphNodeData::Server { profile_id, label, .. } => {
            let profile = profiles.iter().find(|profile| &profile.id == profile_id);
            let title = label
                .clone()
                .or_else(|| profile.and_then(|profile| profile.nodes.first().map(|n| n.name.clone())))
                .unwrap_or_else(|| "Single config".to_string());
            let code = profile
                .and_then(|profile| profile.nodes.first().and_then(|node| node.country_code.clone()))
                .unwrap_or_default();
            let badge = if code.is_empty() {
                Badge::None
            } else {
                Badge::Pill(BadgeVariant::Neutral, code)
            };
            (
                Icon::Server,
                "Single config".to_string(),
                title,
                badge,
                34.0,
            )
        }
        GraphNodeData::Warp { label, .. } => {
            let title = label
                .clone()
                .unwrap_or_else(|| "Cloudflare WARP".to_string());
            (
                Icon::ShieldCheck,
                "WARP hop".to_string(),
                title,
                Badge::Pill(
                    BadgeVariant::Neutral,
                    if warp_ready { "Ready" } else { "Setup" }.to_string(),
                ),
                34.0,
            )
        }
        GraphNodeData::Router {
            label,
            region_preset,
            rules: _,
            ..
        } => {
            let title = label
                .clone()
                .unwrap_or_else(|| "Routing split".to_string());
            (
                Icon::Route,
                "Router".to_string(),
                title,
                Badge::Pill(BadgeVariant::Neutral, region_label(*region_preset)),
                34.0,
            )
        }
        GraphNodeData::Balancer {
            label, strategy, ..
        } => {
            let title = label.clone().unwrap_or_else(|| "Balancer".to_string());
            (
                Icon::Waypoints,
                "Balancer".to_string(),
                title,
                Badge::Pill(BadgeVariant::Neutral, strategy_label(*strategy)),
                44.0,
            )
        }
        GraphNodeData::Block { label, response } => {
            let title = label.clone().unwrap_or_else(|| "Block".to_string());
            (
                Icon::Ban,
                "Sinkhole".to_string(),
                title,
                Badge::Pill(
                    BadgeVariant::Neutral,
                    if response.as_deref() == Some("drop") {
                        "Drop"
                    } else {
                        "Reject"
                    }
                    .to_string(),
                ),
                44.0,
            )
        }
        GraphNodeData::Dns { label, fake_ip, .. } => {
            let title = label.clone().unwrap_or_else(|| "Custom DNS".to_string());
            let badge = if *fake_ip {
                Badge::Pill(BadgeVariant::Neutral, "Fake-IP".to_string())
            } else {
                Badge::None
            };
            (
                Icon::Globe,
                "DNS".to_string(),
                title,
                badge,
                50.0,
            )
        }
        GraphNodeData::Frame { label, .. } => (
            Icon::Workflow,
            "Frame".to_string(),
            label.clone(),
            Badge::None,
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

/// The name of a region, as the router shows it.
fn region_label(preset: lumina_core::models::RegionPreset) -> String {
    use lumina_core::models::RegionPreset;
    match preset {
        RegionPreset::Global => "global",
        RegionPreset::BypassLan => "bypassLan",
        RegionPreset::Iran => "iran",
        RegionPreset::China => "china",
        RegionPreset::Russia => "russia",
    }
    .to_string()
}

/// The name of a strategy, as the balancer shows it.
fn strategy_label(strategy: lumina_core::graph::BalancerStrategy) -> String {
    use lumina_core::graph::BalancerStrategy;
    match strategy {
        BalancerStrategy::RoundRobin => "Round-robin",
        BalancerStrategy::Fallback => "Fallback",
        BalancerStrategy::LeastPing => "Least ping",
        BalancerStrategy::LeastLoad => "Least load",
        BalancerStrategy::Random => "Random",
    }
    .to_string()
}

/// The name of a protocol, as the server card shows it.
fn protocol_label(protocol: &ProxyProtocol) -> &'static str {
    match protocol {
        ProxyProtocol::Vless => "vless",
        ProxyProtocol::Vmess => "vmess",
        ProxyProtocol::Trojan => "trojan",
        ProxyProtocol::Shadowsocks => "shadowsocks",
        ProxyProtocol::Hysteria2 => "hysteria2",
        ProxyProtocol::Tuic => "tuic",
        ProxyProtocol::Wireguard => "wireguard",
    }
}

/// Where every node of the graph sits on the canvas.
///
/// The columns of the graph are the columns the service holds; the nodes of
/// a column are stacked, so two cards never sit on top of each other.
fn place_nodes(graph: &RoutingGraph, shapes: &HashMap<String, Shape>) -> HashMap<String, (f32, f32)> {
    let mut columns: Vec<f64> = graph.nodes.iter().map(|node| node.x).collect();
    columns.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    columns.dedup_by(|a, b| (*a - *b).abs() < 1.0);

    let mut places = HashMap::new();
    let mut band_y = ORIGIN;
    let mut band_height = 0.0_f32;
    let mut in_band = 0_usize;

    for x in columns {
        if in_band >= MAX_COLUMNS {
            band_y += band_height + 48.0;
            band_height = 0.0;
            in_band = 0;
        }
        let mut nodes: Vec<&GraphNode> = graph
            .nodes
            .iter()
            .filter(|node| (node.x - x).abs() < 1.0)
            .collect();
        nodes.sort_by(|a, b| {
            a.y.partial_cmp(&b.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut y = band_y;
        for node in nodes {
            let height = shapes.get(&node.id).map(|shape| shape.height).unwrap_or(150.0);
            places.insert(
                node.id.clone(),
                (
                    ORIGIN + in_band as f32 * (CARD_W + COLUMN_GAP),
                    y,
                ),
            );
            y += height + ROW_GAP;
        }
        band_height = band_height.max(y - band_y);
        in_band += 1;
    }

    places
}

/// The sockets that carry a wire.
struct Wiring {
    incoming: HashSet<(String, String)>,
    outgoing: HashSet<(String, String)>,
}

/// The sockets of every node that carry a wire.
fn wiring_of(graph: &RoutingGraph) -> Wiring {
    let mut incoming = HashSet::new();
    let mut outgoing = HashSet::new();
    for edge in &graph.edges {
        outgoing.insert((edge.source.clone(), edge.source_handle.clone()));
        incoming.insert((edge.target.clone(), edge.target_handle.clone()));
    }
    Wiring { incoming, outgoing }
}

/// The nodes that carry the traffic of a running tunnel.
fn live_nodes(graph: &RoutingGraph, setups: &[SetupView]) -> HashSet<String> {
    let connected: HashSet<&str> = setups
        .iter()
        .filter(|setup| crate::app::format::status_str(&setup.status) == "connected")
        .map(|setup| setup.setup.id.as_str())
        .collect();

    let mut live: HashSet<String> = HashSet::new();
    let mut queue: Vec<String> = Vec::new();
    for node in &graph.nodes {
        if let GraphNodeData::Setup { setup_id, .. } = &node.data {
            if connected.contains(setup_id.as_str()) {
                live.insert(node.id.clone());
                queue.push(node.id.clone());
            }
        }
    }
    while let Some(current) = queue.pop() {
        for edge in &graph.edges {
            if edge.source == current && edge.kind == GraphEdgeKind::Traffic {
                if live.insert(edge.target.clone()) {
                    queue.push(edge.target.clone());
                }
            }
        }
    }
    live
}

/// A problem with the graph.
struct Problem {
    severity: &'static str,
    message: String,
}

/// The problems of the graph, as the service would report them.
fn check_graph(
    graph: &RoutingGraph,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Vec::new();
    let mut ports: HashMap<u16, Vec<String>> = HashMap::new();

    for node in &graph.nodes {
        match &node.data {
            GraphNodeData::Setup {
                setup_id,
                mixed_port,
                http_port,
                ..
            } => {
                if !setups.iter().any(|setup| &setup.setup.id == setup_id) {
                    problems.push(Problem {
                        severity: "error",
                        message: format!("Setup '{setup_id}' does not exist."),
                    });
                }
                for port in [mixed_port, http_port].into_iter().flatten() {
                    ports.entry(*port).or_default().push(node.id.clone());
                }
            }
            GraphNodeData::Subscription { profile_id, .. } => {
                if !profiles.iter().any(|profile| &profile.id == profile_id) {
                    problems.push(Problem {
                        severity: "error",
                        message: format!("Subscription '{profile_id}' was not found."),
                    });
                }
            }
            GraphNodeData::Group { group_id, name, .. } => {
                if let Some(group_id) = group_id {
                    if !groups.iter().any(|group| &group.group.id == group_id) {
                        problems.push(Problem {
                            severity: "error",
                            message: format!("Group '{name}' was not found."),
                        });
                    }
                }
                let members = graph
                    .edges
                    .iter()
                    .filter(|edge| {
                        edge.kind == GraphEdgeKind::Member && edge.target == node.id
                    })
                    .count();
                if members == 0 {
                    problems.push(Problem {
                        severity: "warning",
                        message: format!("Group '{name}' has no member configurations."),
                    });
                }
            }
            GraphNodeData::Router { .. } => {
                let has_default = graph.edges.iter().any(|edge| {
                    edge.source == node.id
                        && edge.kind == GraphEdgeKind::Traffic
                        && edge.source_handle == "default"
                });
                if !has_default {
                    problems.push(Problem {
                        severity: "warning",
                        message:
                            "Connect the Router's Default socket to a proxy or Block.".to_string(),
                    });
                }
            }
            _ => {}
        }
    }

    for (port, owners) in ports {
        if owners.len() > 1 {
            problems.push(Problem {
                severity: "error",
                message: format!("Port {port} is used by multiple Input nodes."),
            });
        }
    }

    for edge in &graph.edges {
        if !graph.nodes.iter().any(|node| node.id == edge.source)
            || !graph.nodes.iter().any(|node| node.id == edge.target)
        {
            problems.push(Problem {
                severity: "error",
                message: format!("The connection '{}' points at a block that is gone.", edge.id),
            });
        }
    }

    problems
}

/// One wire between two sockets.
struct Wire {
    from: (f32, f32),
    to: (f32, f32),
    /// A member wire carries the servers of a group.
    member: bool,
}

/// The wires of the graph, in the places the cards sit.
fn wires_of(
    graph: &RoutingGraph,
    shapes: &HashMap<String, Shape>,
    places: &HashMap<String, (f32, f32)>,
) -> Vec<Wire> {
    let mut wires = Vec::new();
    for edge in &graph.edges {
        let source_shape = match shapes.get(&edge.source) {
            Some(shape) => shape,
            None => continue,
        };
        let target_shape = match shapes.get(&edge.target) {
            Some(shape) => shape,
            None => continue,
        };
        let source_place = match places.get(&edge.source) {
            Some(place) => *place,
            None => continue,
        };
        let target_place = match places.get(&edge.target) {
            Some(place) => *place,
            None => continue,
        };

        let from = match port_of(source_shape, &edge.source_handle, true) {
            Some(port) => port,
            None => continue,
        };
        let to = match port_of(target_shape, &edge.target_handle, false) {
            Some(port) => port,
            None => continue,
        };

        wires.push(Wire {
            from: (source_place.0 + from.0, source_place.1 + from.1),
            to: (target_place.0 + to.0, target_place.1 + to.1),
            member: edge.kind == GraphEdgeKind::Member,
        });
    }
    wires
}

/// Where a socket of a card sits.
fn port_of(shape: &Shape, handle: &str, source: bool) -> Option<(f32, f32)> {
    for (index, row) in shape.rows.iter().enumerate() {
        let socket = if source {
            row.right.as_ref()
        } else {
            row.left.as_ref()
        };
        if let Some(socket) = socket {
            if socket.id == handle {
                let x = if source { CARD_W } else { 0.0 };
                let y = HEAD_H + shape.body_h + index as f32 * ROW_H + ROW_H / 2.0;
                return Some((x, y));
            }
        }
    }
    None
}

/// The dotted ground of the canvas.
fn paint_ground(bounds: gpui::Bounds<Pixels>, window: &mut Window, dot: gpui::Rgba) {
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();

    let mut dots = PathBuilder::fill();
    let mut x = 0.0;
    while x <= width {
        let mut y = 0.0;
        while y <= height {
            let corner = point(px(left + x), px(top + y));
            dots.add_polygon(
                &[
                    corner,
                    point(px(left + x + 2.0), px(top + y)),
                    point(px(left + x + 2.0), px(top + y + 2.0)),
                    point(px(left + x), px(top + y + 2.0)),
                ],
                true,
            );
            y += GRID;
        }
        x += GRID;
    }
    if let Ok(path) = dots.build() {
        window.paint_path(path, Hsla::from(dot));
    }
}

/// One wire of the canvas.
fn paint_wire(
    bounds: gpui::Bounds<Pixels>,
    wire: &Wire,
    window: &mut Window,
    traffic: gpui::Rgba,
    member: gpui::Rgba,
) {
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();

    let start = point(px(left + wire.from.0), px(top + wire.from.1));
    let end = point(px(left + wire.to.0), px(top + wire.to.1));
    let forward = wire.to.0 >= wire.from.0;
    let reach = ((wire.to.0 - wire.from.0).abs() * 0.5).max(12.0);
    let first = point(
        px(left + wire.from.0 + reach),
        px(top + wire.from.1),
    );
    let second = point(
        px(left + wire.to.0 + if forward { -reach } else { reach }),
        px(top + wire.to.1),
    );

    let mut path = PathBuilder::stroke(px(if wire.member { 1.5 } else { 1.75 }));
    if wire.member {
        path = path.dash_array(&[px(4.0), px(4.0)]);
    }
    path.move_to(start);
    path.cubic_bezier_to(end, first, second);
    let colour = if wire.member { member } else { traffic };
    if let Ok(path) = path.build() {
        window.paint_path(path, Hsla::from(colour));
    }

    // The head of the arrow.
    let length = 8.0_f32;
    let angle = 0.42_f32;
    let direction = if forward { 1.0 } else { -1.0 };
    let head = point(
        px(left + wire.to.0 - direction * length * angle.cos()),
        px(top + wire.to.1 - length * angle.sin()),
    );
    let head_low = point(
        px(left + wire.to.0 - direction * length * angle.cos()),
        px(top + wire.to.1 + length * angle.sin()),
    );
    let mut arrow = PathBuilder::stroke(px(if wire.member { 1.5 } else { 1.75 }));
    arrow.move_to(head);
    arrow.line_to(end);
    arrow.line_to(head_low);
    if let Ok(path) = arrow.build() {
        window.paint_path(path, Hsla::from(colour));
    }
}

/// The card of one node of the graph.
#[allow(clippy::too_many_arguments)]
fn node_card(
    store: &Entity<Store>,
    theme: &Theme,
    node: &GraphNode,
    shape: &Shape,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
    wiring: &Wiring,
    live: bool,
) -> Div {
    let border = if live {
        theme.success.opacity(0.6)
    } else {
        theme.hairline
    };

    // The head: the mark, the name and the pill.
    let mut head = div()
        .h(px(HEAD_H))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px_3()
        .border_b_1()
        .border_color(theme.hairline);
    head = head.child(
        div()
            .flex_none()
            .size(px(24.0))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(theme.hairline)
            .bg(theme.muted)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(shape.mark, 13.0, theme.muted_foreground)),
    );
    head = head.child(
        div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(1.0))
            .child(
                div()
                    .truncate()
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(shape.title.clone()),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child(shape.role.clone()),
            ),
    );
    match &shape.badge {
        Badge::None => {}
        Badge::Pill(variant, text) => {
            head = head.child(badge(theme, *variant, text.clone()));
        }
        Badge::Status(status) => {
            head = head.child(node_status(theme, status));
        }
    }

    let body = node_body(store, theme, node, shape, setups, profiles, groups, wiring);

    // The sockets under the body.
    let mut sockets = div()
        .flex_none()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(theme.hairline)
        .bg(theme.muted);
    for (index, row) in shape.rows.iter().enumerate() {
        let y = HEAD_H + shape.body_h + index as f32 * ROW_H + ROW_H / 2.0;
        let mut line = div()
            .h(px(ROW_H))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px_3();
        if let Some(socket) = &row.left {
            let connected = wiring
                .incoming
                .contains(&(node.id.clone(), socket.id.clone()));
            line = line.child(socket_label(theme, socket, connected, false));
        }
        if let Some(socket) = &row.right {
            let connected = wiring
                .outgoing
                .contains(&(node.id.clone(), socket.id.clone()));
            line = line.child(socket_label(theme, socket, connected, true));
        }
        sockets = sockets.child(line);

        // The socket itself sits on the edge of the card.
        if let Some(socket) = &row.left {
            sockets = sockets.child(
                socket_dot(theme, socket)
                    .absolute()
                    .left(px(-5.0))
                    .top(px(y)),
            );
        }
        if let Some(socket) = &row.right {
            sockets = sockets.child(
                socket_dot(theme, socket)
                    .absolute()
                    .left(px(CARD_W - 5.0))
                    .top(px(y)),
            );
        }
    }

    div()
        .w(px(CARD_W))
        .h(px(shape.height))
        .flex()
        .flex_col()
        .rounded(px(RADIUS_XL))
        .border_1()
        .border_color(border)
        .bg(theme.card)
        .overflow_hidden()
        .child(head)
        .child(body)
        .child(sockets)
}

/// The body of a card: what the kind of the node shows.
#[allow(clippy::too_many_arguments)]
fn node_body(
    store: &Entity<Store>,
    theme: &Theme,
    node: &GraphNode,
    shape: &Shape,
    setups: &[SetupView],
    profiles: &[Profile],
    groups: &[GroupView],
    wiring: &Wiring,
) -> Div {
    let mut body = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .px_3()
        .py_2();

    match &node.data {
        GraphNodeData::Setup {
            setup_id,
            listen_host,
            mixed_port,
            http_port,
            ..
        } => {
            let setup = setups.iter().find(|setup| &setup.setup.id == setup_id);
            let host = listen_host
                .clone()
                .or_else(|| setup.map(|setup| setup.setup.listen_host.clone()))
                .filter(|host| !host.is_empty())
                .unwrap_or_else(|| "127.0.0.1".to_string());
            let mixed = mixed_port
                .or_else(|| setup.map(|setup| setup.setup.mixed_port))
                .unwrap_or(10808);
            let http = http_port
                .or_else(|| setup.map(|setup| setup.setup.http_port))
                .unwrap_or(10809);
            let status = setup
                .map(|setup| crate::app::format::status_str(&setup.status).to_string())
                .unwrap_or_else(|| "disconnected".to_string());

            let endpoint = format!("{host}:{mixed}");
            let copy_target = endpoint.clone();
            let copy = div()
                .id(crate::ui::kit::next_id())
                .flex_none()
                .size(px(20.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(theme.accent))
                .child(icon(Icon::Copy, 13.0, theme.muted_foreground))
                .on_click(move |_event, _window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_target.clone()));
                });

            let mut address = div()
                .flex()
                .rounded(px(RADIUS_LG))
                .border_1()
                .border_color(theme.hairline)
                .bg(theme.field)
                .p_2()
                .flex()
                .flex_col()
                .gap(px(3.0));
            address = address.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(mono(theme, host.clone(), 11.0).min_w_0().truncate())
                    .child(copy),
            );
            address = address.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child(format!("SOCKS :{mixed}"))
                    .child(format!("HTTP :{http}")),
            );
            body = body.child(address);

            let up = status == "connected";
            let target = store.clone();
            let id = setup_id.clone();
            body = body.child(
                div()
                    .flex()
                    .justify_end()
                    .child(button_with_icon(
                        theme,
                        if up {
                            ButtonVariant::Destructive
                        } else {
                            ButtonVariant::Secondary
                        },
                        ButtonSize::ExtraSmall,
                        Some(if up { Icon::Square } else { Icon::Play }),
                        if up { "Stop" } else { "Start" },
                        move |_event, _window, cx| {
                            target.update(cx, |store, cx| {
                                store.command::<Value>(
                                    if up {
                                        "disconnect_setup"
                                    } else {
                                        "connect_setup"
                                    },
                                    json!({ "setupId": id }),
                                    cx,
                                );
                            });
                        },
                    )),
            );
        }
        GraphNodeData::Group {
            group_id,
            name: _,
            group_kind,
            ..
        } => {
            let view = group_id
                .as_ref()
                .and_then(|id| groups.iter().find(|group| &group.group.id == id));
            let active = view.and_then(|view| view.servers.iter().find(|server| server.active));
            let wired = wiring
                .incoming
                .iter()
                .filter(|(id, handle)| id == &node.id && handle == "members")
                .count();
            let has_servers = view.map(|view| !view.servers.is_empty()).unwrap_or(false)
                || wired > 0;

            let server_label = match active {
                Some(server) => server.name.clone(),
                None => match group_kind {
                    GroupKind::Select => {
                        if has_servers {
                            "No server selected".to_string()
                        } else {
                            "No active server".to_string()
                        }
                    }
                    _ => {
                        if has_servers {
                            "Auto-select on connect".to_string()
                        } else {
                            "No active server".to_string()
                        }
                    }
                },
            };

            let mut numbers = div()
                .flex_none()
                .flex()
                .items_center()
                .gap_2()
                .font_family(FONT_MONO)
                .text_size(px(10.0));
            if let Some(server) = active {
                let pick = view
                    .map(|view| view.group.auto.pick.clone())
                    .unwrap_or(lumina_core::models::GroupPick::Latency);
                if pick == lumina_core::models::GroupPick::Speed {
                    if let Some(speed) = server.speed_mbps {
                        numbers = numbers.child(
                            div()
                                .text_color(theme.success)
                                .child(format!("\u{2193}{speed:.1}")),
                        );
                    }
                }
                if pick == lumina_core::models::GroupPick::UploadSpeed {
                    if let Some(speed) = server.upload_mbps {
                        numbers = numbers.child(
                            div()
                                .text_color(theme.success)
                                .child(format!("\u{2191}{speed:.1}")),
                        );
                    }
                }
                if let Some(latency) = server.latency_ms {
                    numbers = numbers.child(
                        div()
                            .text_color(theme.success)
                            .child(format!("{latency}ms")),
                    );
                }
            }

            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if active.is_some() {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            })
                            .child(server_label),
                    )
                    .child(numbers),
            );
            body = body.child(
                div()
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child(if wired > 0 {
                        format!("{wired} connected source{}", if wired == 1 { "" } else { "s" })
                    } else {
                        "No connected sources".to_string()
                    }),
            );
        }
        GraphNodeData::Subscription { profile_id, .. } => {
            let profile = profiles.iter().find(|profile| &profile.id == profile_id);
            let (configs, update) = match profile {
                Some(profile) => (
                    format!("{} configs", profile.nodes.len()),
                    Some(profile.clone()),
                ),
                None => ("Profile missing".to_string(), None),
            };

            let mut line = div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2();
            line = line.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(configs),
            );
            if let Some(profile) = update {
                if profile.url.is_some() {
                    let target = store.clone();
                    let id = profile.id.clone();
                    let hours = profile.auto_update_hours;
                    line = line.child(
                        div()
                            .id(crate::ui::kit::next_id())
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_1()
                            .h(px(22.0))
                            .px_2()
                            .rounded(px(RADIUS_SM))
                            .border_1()
                            .border_color(theme.hairline)
                            .bg(theme.secondary)
                            .text_size(px(10.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.secondary_foreground)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.accent))
                            .child(icon(Icon::RefreshCw, 11.0, theme.secondary_foreground))
                            .child(if hours > 0 {
                                format!("{hours}h")
                            } else {
                                "Update".to_string()
                            })
                            .on_click(move |_event, _window, cx| {
                                target.update(cx, |store, cx| {
                                    store.command::<Value>(
                                        "update_profile_subscription",
                                        json!({ "profileId": id }),
                                        cx,
                                    );
                                });
                            }),
                    );
                }
            }
            body = body.child(line);

            if let Some(profile) = profile {
                if profile.url.is_some() {
                    body = body.child(
                        div()
                            .truncate()
                            .text_size(px(10.0))
                            .text_color(theme.muted_foreground)
                            .child(if profile.auto_update_hours > 0 {
                                format!(
                                    "Auto-update every {}h",
                                    profile.auto_update_hours
                                )
                            } else {
                                "Manual update · feed into a Group".to_string()
                            }),
                    );
                }
            }
        }
        GraphNodeData::Server {
            profile_id,
            fingerprint,
            label,
        } => {
            let profile = profiles.iter().find(|profile| &profile.id == profile_id);
            let server = profile.and_then(|profile| {
                profile
                    .nodes
                    .iter()
                    .find(|node| &node.id == fingerprint || Some(&node.name) == label.as_ref())
                    .or_else(|| profile.nodes.first())
            });
            match server {
                Some(server) => {
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(protocol_badge(theme, protocol_label(&server.protocol)))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.0))
                                    .text_color(theme.muted_foreground)
                                    .child(match server.latency_ms {
                                        Some(latency) => format!("{latency}ms"),
                                        None => server.server.clone(),
                                    }),
                            ),
                    );
                }
                None => {
                    body = body.child(
                        div()
                            .text_size(px(10.0))
                            .text_color(theme.muted_foreground)
                            .child("Pick config in inspector"),
                    );
                }
            }
        }
        GraphNodeData::Warp {
            endpoint_host,
            endpoint_port,
            ..
        } => {
            let host = endpoint_host
                .clone()
                .filter(|host| !host.is_empty())
                .unwrap_or_else(|| "162.159.192.1".to_string());
            let port = endpoint_port.unwrap_or(2408);
            let ready = shape.badge.badge_is_ready();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family(FONT_MONO)
                            .text_size(px(10.0))
                            .text_color(theme.muted_foreground)
                            .child(format!("{host}:{port}")),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if ready {
                                theme.success
                            } else {
                                theme.warning
                            })
                            .child(if ready {
                                "Registered"
                            } else {
                                "Setup required"
                            }),
                    ),
            );
        }
        GraphNodeData::Router { rules, .. } => {
            let active = rules.iter().filter(|rule| rule.enabled).count();
            body = body.child(
                div()
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child(format!("{active} active rules")),
            );
        }
        GraphNodeData::Balancer { .. } => {
            body = body.child(
                div()
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child("Distributes incoming traffic across connected outputs"),
            );
        }
        GraphNodeData::Block { .. } => {
            body = body.child(
                div()
                    .text_size(px(10.0))
                    .text_color(theme.muted_foreground)
                    .child("Drops or rejects matched traffic before it leaves the machine."),
            );
        }
        GraphNodeData::Dns {
            remote_dns,
            direct_dns,
            ..
        } => {
            body = body.child(
                div()
                    .truncate()
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(theme.foreground)
                    .child(
                        remote_dns
                            .clone()
                            .unwrap_or_else(|| "Default remote DNS".to_string()),
                    ),
            );
            if let Some(direct) = direct_dns {
                body = body.child(
                    div()
                        .truncate()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(theme.muted_foreground)
                        .child(format!("Direct: {direct}")),
                );
            }
        }
        GraphNodeData::Frame { note, .. } => {
            if let Some(note) = note {
                body = body.child(
                    div()
                        .truncate()
                        .font_family(FONT_MONO)
                        .text_size(px(10.0))
                        .text_color(theme.muted_foreground)
                        .child(note.clone()),
                );
            }
        }
    }

    body
}

impl Badge {
    /// Whether the WARP account is registered.
    fn badge_is_ready(&self) -> bool {
        matches!(self, Badge::Pill(_, text) if text == "Ready")
    }
}

/// The state of a setup, the way the node cards show it.
fn node_status(theme: &Theme, status: &str) -> Div {
    let color = theme.status_color(status);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        .rounded_full()
        .px_2()
        .py(px(3.0))
        .text_size(px(10.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .bg(color.opacity(0.12))
        .text_color(color)
        .child(div().flex_none().size(px(6.0)).rounded_full().bg(color))
        .child(crate::app::format::status_label(status))
}

/// The name of a socket, with the mark that says it carries a wire.
fn socket_label(theme: &Theme, socket: &Socket, connected: bool, trailing: bool) -> Div {
    let colour = if socket.member {
        theme.muted_foreground
    } else {
        theme.primary_strong
    };
    let text = div()
        .truncate()
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(colour)
        .child(socket.label.clone());
    let dot = div()
        .flex_none()
        .size(px(6.0))
        .rounded_full()
        .bg(theme.success);

    let mut row = div().flex().flex_none().items_center().gap_1();
    if trailing {
        row = row.child(text);
        if connected {
            row = row.child(dot);
        }
    } else {
        if connected {
            row = row.child(dot);
        }
        row = row.child(text);
    }
    row
}

/// The mark of a socket, on the edge of the card.
fn socket_dot(theme: &Theme, socket: &Socket) -> Div {
    div()
        .size(px(10.0))
        .rounded_full()
        .border_2()
        .border_color(theme.card)
        .bg(if socket.member {
            theme.muted_foreground
        } else {
            theme.primary_strong
        })
}

/// A button with a mark, a label and a mark on the trailing edge.
fn split_button(
    theme: &Theme,
    mark: Icon,
    label: &str,
    trailing: Icon,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<Div> {
    div()
        .id(crate::ui::kit::next_id())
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
        .text_size(px(12.8))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(|style| style.bg(theme.muted))
        .child(icon(mark, 16.0, theme.foreground))
        .child(label.to_string())
        .child(icon(trailing, 16.0, theme.muted_foreground))
        .on_click(on_click)
}

/// One line of a menu.
fn menu_item(
    theme: &Theme,
    mark: Option<Icon>,
    label: &str,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<Div> {
    let mut row = div()
        .id(crate::ui::kit::next_id())
        .flex()
        .items_center()
        .gap_2()
        .h(px(30.0))
        .px_2()
        .rounded(px(RADIUS_SM))
        .text_size(px(12.0))
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(|style| style.bg(theme.accent));
    if let Some(mark) = mark {
        row = row.child(icon(mark, 14.0, theme.muted_foreground));
    }
    row = row.child(label.to_string());
    row.on_click(on_click)
}

/// The panel of a menu.
fn menu_panel(theme: &Theme, items: Vec<gpui::Stateful<Div>>, width: f32) -> Div {
    let mut panel = div()
        .flex()
        .flex_col()
        .w(px(width))
        .p_1()
        .rounded(px(RADIUS_MD))
        .bg(theme.elevated)
        .border_1()
        .border_color(theme.hairline);
    for item in items {
        panel = panel.child(item);
    }
    panel
}

/// The problems of the graph.
fn problems_menu(theme: &Theme, problems: &[Problem]) -> Div {
    if problems.is_empty() {
        return menu_panel(
            theme,
            vec![div()
                .id(crate::ui::kit::next_id())
                .px_2()
                .py_1()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child("All wired paths are valid")],
            280.0,
        );
    }
    let mut items = Vec::new();
    for problem in problems {
        let colour = if problem.severity == "error" {
            theme.danger
        } else {
            theme.warning
        };
        items.push(
            div()
                .id(crate::ui::kit::next_id())
                .flex()
                .flex_col()
                .gap(px(2.0))
                .px_2()
                .py_1()
                .rounded(px(RADIUS_SM))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(colour)
                        .child(format!("{}: {}", problem.severity.to_uppercase(), problem.message)),
                ),
        );
    }
    menu_panel(theme, items, 300.0)
}

/// The kinds of node that can be added.
fn add_node_menu(
    store: &Entity<Store>,
    theme: &Theme,
    profiles: &[Profile],
    groups: &[GroupView],
) -> Div {
    let mut items = Vec::new();

    // A group.
    let target = store.clone();
    let name = format!("Group {}", groups.len() + 1);
    items.push(menu_item(
        theme,
        Some(Icon::Users),
        "Group",
        move |_event, _window, cx| {
            let target = target.clone();
            let name = name.clone();
            run::<GroupView, _>(
                &target,
                "create_group",
                json!({ "name": name, "kind": "urlTest", "profileIds": [] }),
                move |store, group, cx| {
                    let mut graph = store
                        .bootstrap
                        .as_ref()
                        .map(|state| state.graph.clone())
                        .unwrap_or_default();
                    let spot = free_spot(&graph);
                    graph.nodes.push(GraphNode {
                        id: unique_id("group"),
                        x: spot.0,
                        y: spot.1,
                        width: None,
                        height: None,
                        parent_id: None,
                        data: GraphNodeData::Group {
                            group_id: Some(group.group.id.clone()),
                            name: group.group.name.clone(),
                            group_kind: group.group.kind.clone(),
                            active_fingerprint: group.group.active_fingerprint.clone(),
                        },
                    });
                    save_graph(store, graph, cx);
                },
                cx,
            );
        },
    ));

    // A profile.
    let target = store.clone();
    let profile = profiles.first().cloned();
    items.push(menu_item(
        theme,
        Some(Icon::FolderSync),
        "Profile / Subscription",
        move |_event, _window, cx| {
            let target = target.clone();
            let profile = profile.clone();
            run_graph_add(
                &target,
                || GraphNodeData::Subscription {
                    profile_id: profile
                        .as_ref()
                        .map(|profile| profile.id.clone())
                        .unwrap_or_default(),
                    selection_mode: SubscriptionSelectionMode::Auto,
                    active_node_id: profile.as_ref().and_then(|p| p.active_node_id.clone()),
                },
                cx,
            );
        },
    ));

    // A single config.
    let target = store.clone();
    let profile = profiles.first().cloned();
    items.push(menu_item(
        theme,
        Some(Icon::Server),
        "Single Config / Server",
        move |_event, _window, cx| {
            let target = target.clone();
            let profile = profile.clone();
            run_graph_add(
                &target,
                || {
                    let node = profile.as_ref().and_then(|profile| profile.nodes.first());
                    GraphNodeData::Server {
                        profile_id: profile
                            .as_ref()
                            .map(|profile| profile.id.clone())
                            .unwrap_or_default(),
                        fingerprint: node
                            .map(|node| node.id.clone())
                            .unwrap_or_default(),
                        label: node.map(|node| node.name.clone()),
                    }
                },
                cx,
            );
        },
    ));

    // A WARP hop.
    let target = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::ShieldCheck),
        "Cloudflare WARP",
        move |_event, _window, cx| {
            let target = target.clone();
            run_graph_add(
                &target,
                || GraphNodeData::Warp {
                    label: Some("Cloudflare WARP".to_string()),
                    endpoint_host: None,
                    endpoint_port: None,
                    mtu: None,
                },
                cx,
            );
        },
    ));

    // A router.
    let target = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Route),
        "Router (split rules)",
        move |_event, _window, cx| {
            let target = target.clone();
            run_graph_add(
                &target,
                || GraphNodeData::Router {
                    label: Some("Router".to_string()),
                    region_preset: lumina_core::models::RegionPreset::BypassLan,
                    bypass_lan: true,
                    rules: Vec::new(),
                    branches: Vec::new(),
                },
                cx,
            );
        },
    ));

    // A balancer.
    let target = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Waypoints),
        "Balancer",
        move |_event, _window, cx| {
            let target = target.clone();
            run_graph_add(
                &target,
                || GraphNodeData::Balancer {
                    label: Some("Balancer".to_string()),
                    strategy: lumina_core::graph::BalancerStrategy::RoundRobin,
                    interval_secs: None,
                    tolerance_ms: None,
                },
                cx,
            );
        },
    ));

    // A DNS.
    let target = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Globe),
        "DNS (Custom / Fake-IP)",
        move |_event, _window, cx| {
            let target = target.clone();
            run_graph_add(
                &target,
                || GraphNodeData::Dns {
                    label: Some("Custom DNS".to_string()),
                    remote_dns: Some("https://1.1.1.1/dns-query".to_string()),
                    direct_dns: Some("1.1.1.1".to_string()),
                    fake_ip: false,
                },
                cx,
            );
        },
    ));

    // A sinkhole.
    let target = store.clone();
    items.push(menu_item(
        theme,
        Some(Icon::Ban),
        "Block / Sinkhole",
        move |_event, _window, cx| {
            let target = target.clone();
            run_graph_add(
                &target,
                || GraphNodeData::Block {
                    label: Some("Ad / Sinkhole Block".to_string()),
                    response: Some("reject".to_string()),
                },
                cx,
            );
        },
    ));

    menu_panel(theme, items, 220.0)
}

/// The shapes that are ready to use.
fn templates_menu(
    store: &Entity<Store>,
    theme: &Theme,
    profiles: &[Profile],
    groups: &[GroupView],
) -> Div {
    let templates = [
        (
            "streaming",
            "Streaming Unblocker (Router + Sub + WARP)",
            Icon::Route,
        ),
        (
            "doubleHop",
            "Double-Hop Privacy (Group + WARP)",
            Icon::Link2,
        ),
        (
            "failover",
            "Failover Multi-Sub Balancer",
            Icon::Waypoints,
        ),
        (
            "adblockDns",
            "Ad-Block + Split DNS (Fake-IP + Sinkhole)",
            Icon::Globe,
        ),
    ];

    let mut items = Vec::new();
    for (id, label, mark) in templates {
        let target = store.clone();
        let profiles = profiles.to_vec();
        let groups = groups.to_vec();
        let id = id.to_string();
        let label = label.to_string();
        items.push(menu_item(
            theme,
            Some(mark),
            &label,
            move |_event, _window, cx| {
                apply_template(&target, &id, profiles.to_vec(), groups.to_vec(), cx);
            },
        ));
    }
    menu_panel(theme, items, 280.0)
}

/// The rest of the canvas.
fn more_menu(store: &Entity<Store>, theme: &Theme, graph: &RoutingGraph) -> Div {
    let current = graph.clone();
    let item = menu_item(
        theme,
        Some(Icon::Download),
        "Export canvas JSON",
        move |_event, _window, cx| {
            let text = serde_json::to_string_pretty(&current).unwrap_or_default();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        },
    );
    let target = store.clone();
    let current = graph.clone();
    let layout = menu_item(
        theme,
        Some(Icon::Network),
        "Auto-layout",
        move |_event, _window, cx| {
            let target = target.clone();
            let next = auto_layout(&current);
            target.update(cx, |store, cx| {
                save_graph(store, next, cx);
            });
        },
    );
    menu_panel(theme, vec![item, layout], 200.0)
}

/// The tools on the left edge of the canvas.
fn left_tools(store: &Entity<Store>, theme: &Theme, graph: &RoutingGraph) -> Div {
    let mut column = div()
        .flex()
        .flex_col()
        .gap_1()
        .p_1()
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.card);

    // A new node.
    let target = store.clone();
    column = column.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::Plus,
        move |_event, _window, cx| {
            LOCAL.with(|local| {
                let mut local = local.borrow_mut();
                local.open = if local.open.as_deref() == Some("add-node") {
                    None
                } else {
                    Some("add-node".to_string())
                };
            });
            target.update(cx, |_store, cx| cx.notify());
        },
    ));

    // The graph, tidied up.
    let target = store.clone();
    let current = graph.clone();
    column = column.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::ChevronsUpDown,
        move |_event, _window, cx| {
            let target = target.clone();
            let next = auto_layout(&current);
            target.update(cx, |store, cx| {
                save_graph(store, next, cx);
            });
        },
    ));

    // The canvas on the clipboard.
    let current = graph.clone();
    column = column.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::Copy,
        move |_event, _window, cx| {
            let text = serde_json::to_string_pretty(&current).unwrap_or_default();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        },
    ));

    // The canvas as a file.
    let current = graph.clone();
    column = column.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::FileText,
        move |_event, _window, cx| {
            let text = serde_json::to_string_pretty(&current).unwrap_or_default();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        },
    ));

    column.absolute().left(px(6.0)).bottom(px(12.0))
}

/// The tools on the bottom edge of the canvas.
fn bottom_tools(store: &Entity<Store>, theme: &Theme, graph: &RoutingGraph) -> Div {
    let mut pill = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .p_1()
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(theme.hairline)
        .bg(theme.card);

    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::ChevronLeft,
        |_event, _window, _cx| {},
    ));
    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::ChevronRight,
        |_event, _window, _cx| {},
    ));
    pill = pill.child(
        div()
            .px_2()
            .h(px(32.0))
            .flex()
            .items_center()
            .font_family(FONT_MONO)
            .text_size(px(11.0))
            .text_color(theme.muted_foreground)
            .child("100%"),
    );
    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::Network,
        |_event, _window, _cx| {},
    ));

    let target = store.clone();
    let current = graph.clone();
    pill = pill.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Small,
        Some(Icon::Waypoints),
        "Auto-layout",
        move |_event, _window, cx| {
            let target = target.clone();
            let next = auto_layout(&current);
            target.update(cx, |store, cx| {
                save_graph(store, next, cx);
            });
        },
    ));

    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Secondary,
        ButtonSize::IconSmall,
        Icon::ChartNoAxesCombined,
        |_event, _window, _cx| {},
    ));
    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::SlidersHorizontal,
        |_event, _window, _cx| {},
    ));
    pill = pill.child(icon_button(
        theme,
        ButtonVariant::Ghost,
        ButtonSize::IconSmall,
        Icon::RefreshCw,
        |_event, _window, _cx| {},
    ));

    let target = store.clone();
    pill = pill.child(button_with_icon(
        theme,
        ButtonVariant::Outline,
        ButtonSize::Small,
        Some(Icon::RotateCw),
        "Reset",
        move |_event, _window, cx| {
            target.update(cx, |store, cx| {
                store.command::<Value>("reset_graph", json!({}), cx);
            });
        },
    ));

    pill.absolute().right(px(16.0)).bottom(px(16.0))
}

/// Adds one node to the graph and saves the graph.
fn run_graph_add(
    store: &Entity<Store>,
    data: impl FnOnce() -> GraphNodeData,
    cx: &mut App,
) {
    store.update(cx, move |store, cx| {
        let mut graph = store
            .bootstrap
            .as_ref()
            .map(|state| state.graph.clone())
            .unwrap_or_default();
        let spot = free_spot(&graph);
        graph.nodes.push(GraphNode {
            id: unique_id("node"),
            x: spot.0,
            y: spot.1,
            width: None,
            height: None,
            parent_id: None,
            data: data(),
        });
        save_graph(store, graph, cx);
    });
}

/// Where a new node can sit.
fn free_spot(graph: &RoutingGraph) -> (f64, f64) {
    let lowest = graph
        .nodes
        .iter()
        .map(|node| node.y)
        .fold(64.0_f64, |lowest, y| lowest.max(y));
    (64.0, lowest + 220.0)
}

/// A name that no other node has.
fn unique_id(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|moment| moment.as_nanos() as u64)
        .unwrap_or(0);
    format!("{prefix}-{:x}{:x}", clock & 0xffff_ffff, count)
}

/// Saves the graph in the service.
fn save_graph(store: &mut Store, graph: RoutingGraph, cx: &mut Context<Store>) {
    let value = serde_json::to_value(&graph).unwrap_or(Value::Null);
    store.command::<Value>(
        "save_graph",
        json!({ "graph": value, "apply": false }),
        cx,
    );
}

/// Runs a command of the service and hands the answer to the next step.
fn run<T, F>(
    store: &Entity<Store>,
    cmd: &str,
    args: Value,
    then: F,
    cx: &mut App,
) where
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
        let _ = entity.update(cx, |store, cx| {
            if let Ok(answer) = answer {
                then(store, answer, cx);
            }
            store.refresh(cx);
            cx.notify();
        });
    })
    .detach();
}

/// The places of the nodes after a tidy up.
fn auto_layout(graph: &RoutingGraph) -> RoutingGraph {
    let mut next = graph.clone();
    let mut depth: HashMap<String, usize> = HashMap::new();
    for _ in 0..=graph.nodes.len() {
        let mut changed = false;
        for edge in &graph.edges {
            if edge.kind != GraphEdgeKind::Traffic {
                continue;
            }
            let level = depth.get(&edge.source).copied().unwrap_or(0) + 1;
            if depth.get(&edge.target).copied().unwrap_or(0) < level {
                depth.insert(edge.target.clone(), level);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut rows: HashMap<usize, usize> = HashMap::new();
    let mut ordered: Vec<&GraphNode> = graph.nodes.iter().collect();
    ordered.sort_by(|a, b| {
        let left = depth.get(&a.id).copied().unwrap_or(0);
        let right = depth.get(&b.id).copied().unwrap_or(0);
        left.cmp(&right)
            .then_with(|| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
    });
    for node in ordered {
        let level = depth.get(&node.id).copied().unwrap_or(0);
        let row = rows.entry(level).or_insert(0);
        node_positions(&mut next, &node.id, level as f64 * 320.0 + 64.0, *row as f64 * 220.0 + 64.0);
        *row += 1;
    }
    next
}

/// Moves one node of the graph.
fn node_positions(graph: &mut RoutingGraph, id: &str, x: f64, y: f64) {
    for node in &mut graph.nodes {
        if node.id == id {
            node.x = x;
            node.y = y;
            return;
        }
    }
}

/// The templates of the page.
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

    let profiles = profiles.clone();
    let groups = groups.clone();
    let template = template.to_string();
    run::<Setup, _>(
        store,
        "create_setup",
        json!({ "name": label, "mixedPort": port, "httpPort": port + 1 }),
        move |store, setup, cx| {
            let mut graph = store
                .bootstrap
                .as_ref()
                .map(|state| state.graph.clone())
                .unwrap_or_default();
            let profile_id = profiles
                .first()
                .map(|profile| profile.id.clone())
                .unwrap_or_default();
            let group_id = groups
                .first()
                .map(|group| group.group.id.clone());
            let group_name = groups
                .first()
                .map(|group| group.group.name.clone())
                .unwrap_or_else(|| "Auto Fastest".to_string());

            let frame = unique_id("frame");
            let setup_node = unique_id("setup");
            let mut nodes = vec![
                GraphNode {
                    id: frame.clone(),
                    x: 64.0,
                    y: 64.0,
                    width: Some(920.0),
                    height: Some(320.0),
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
            let mut edge = |from: &str, from_handle: &str, to: &str, to_handle: &str, kind| {
                edges.push(lumina_core::graph::GraphEdge {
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
                    let subscription = unique_id("subscription");
                    let warp = unique_id("warp");
                    nodes.push(GraphNode {
                        id: router.clone(),
                        x: 360.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Router {
                            label: Some("Bypass LAN".to_string()),
                            region_preset: lumina_core::models::RegionPreset::BypassLan,
                            bypass_lan: true,
                            rules: Vec::new(),
                            branches: Vec::new(),
                        },
                    });
                    nodes.push(GraphNode {
                        id: group.clone(),
                        x: 680.0,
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
                        x: 680.0,
                        y: 260.0,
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
                        x: 1000.0,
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
                    edge(&setup_node, "out", &router, "in", GraphEdgeKind::Traffic);
                    edge(&router, "default", &group, "in", GraphEdgeKind::Traffic);
                    edge(
                        &subscription,
                        "pool",
                        &group,
                        "members",
                        GraphEdgeKind::Member,
                    );
                    edge(&group, "next", &warp, "in", GraphEdgeKind::Traffic);
                }
                "doubleHop" => {
                    let group = unique_id("group");
                    let warp = unique_id("warp");
                    nodes.push(GraphNode {
                        id: group.clone(),
                        x: 360.0,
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
                        id: warp.clone(),
                        x: 700.0,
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
                    edge(&setup_node, "out", &group, "in", GraphEdgeKind::Traffic);
                    edge(&group, "next", &warp, "in", GraphEdgeKind::Traffic);
                }
                "failover" => {
                    let balancer = unique_id("balancer");
                    let first_group = unique_id("group");
                    let second_group = unique_id("group");
                    let first_sub = unique_id("subscription");
                    let second_sub = unique_id("subscription");
                    nodes.push(GraphNode {
                        id: balancer.clone(),
                        x: 360.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Balancer {
                            label: Some("Failover Balancer".to_string()),
                            strategy: lumina_core::graph::BalancerStrategy::Fallback,
                            interval_secs: Some(180),
                            tolerance_ms: Some(50),
                        },
                    });
                    nodes.push(GraphNode {
                        id: first_group.clone(),
                        x: 700.0,
                        y: 24.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Group {
                            group_id: None,
                            name: "Primary Pool".to_string(),
                            group_kind: GroupKind::UrlTest,
                            active_fingerprint: None,
                        },
                    });
                    nodes.push(GraphNode {
                        id: second_group.clone(),
                        x: 700.0,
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
                        id: first_sub.clone(),
                        x: 1020.0,
                        y: 24.0,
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
                        id: second_sub.clone(),
                        x: 1020.0,
                        y: 260.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Subscription {
                            profile_id: profile_id.clone(),
                            selection_mode: SubscriptionSelectionMode::Auto,
                            active_node_id: None,
                        },
                    });
                    edge(&setup_node, "out", &balancer, "in", GraphEdgeKind::Traffic);
                    edge(&balancer, "out", &first_group, "in", GraphEdgeKind::Traffic);
                    edge(&balancer, "out", &second_group, "in", GraphEdgeKind::Traffic);
                    edge(
                        &first_sub,
                        "pool",
                        &first_group,
                        "members",
                        GraphEdgeKind::Member,
                    );
                    edge(
                        &second_sub,
                        "pool",
                        &second_group,
                        "members",
                        GraphEdgeKind::Member,
                    );
                }
                _ => {
                    let dns = unique_id("dns");
                    let router = unique_id("router");
                    let block = unique_id("block");
                    let group = unique_id("group");
                    let subscription = unique_id("subscription");
                    nodes.push(GraphNode {
                        id: dns.clone(),
                        x: 360.0,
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
                        x: 680.0,
                        y: 64.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Router {
                            label: Some("Ad Filter".to_string()),
                            region_preset: lumina_core::models::RegionPreset::BypassLan,
                            bypass_lan: true,
                            rules: Vec::new(),
                            branches: Vec::new(),
                        },
                    });
                    nodes.push(GraphNode {
                        id: block.clone(),
                        x: 1000.0,
                        y: 24.0,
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
                        x: 1000.0,
                        y: 240.0,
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
                        x: 1000.0,
                        y: 420.0,
                        width: None,
                        height: None,
                        parent_id: Some(frame.clone()),
                        data: GraphNodeData::Subscription {
                            profile_id: profile_id.clone(),
                            selection_mode: SubscriptionSelectionMode::Auto,
                            active_node_id: None,
                        },
                    });
                    edge(&setup_node, "out", &dns, "in", GraphEdgeKind::Traffic);
                    edge(&dns, "out", &router, "in", GraphEdgeKind::Traffic);
                    edge(&router, "branch:ads", &block, "in", GraphEdgeKind::Traffic);
                    edge(&router, "default", &group, "in", GraphEdgeKind::Traffic);
                    edge(
                        &subscription,
                        "pool",
                        &group,
                        "members",
                        GraphEdgeKind::Member,
                    );
                }
            }

            graph.nodes.extend(nodes);
            graph.edges.extend(edges);
            save_graph(store, graph, cx);
        },
        cx,
    );
}
