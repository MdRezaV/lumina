use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config_gen::{
    build_dns_server, build_node_outbound, build_warp_endpoint, core_log_level_str,
    effective_listen_addr, group_outbound, ipv6_strategy_str, node_tag, tun_stack_str,
};
use crate::groups::{group_chosen_node, group_servers, group_tag, node_fingerprint};
use crate::models::{
    AppSettings, ChainMode, ChainStatus, GroupKind, Ipv6Mode, Profile, ProxyGroup, ProxyMode,
    ProxyNode, RegionPreset, RuleAction, RuleMatchType, Setup, WarpConfig,
};
use crate::xray_config::{
    build_xray_node_outbound, build_xray_warp_outbound, format_xray_dns_server, is_xray_supported,
    xray_dns_query_strategy, xray_log_level_str,
};

fn default_version() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RoutingGraph {
    pub version: u32,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

impl Default for RoutingGraph {
    fn default() -> Self {
        Self {
            version: 1,
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub data: GraphNodeData,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum BalancerStrategy {
    #[default]
    RoundRobin,
    Fallback,
    LeastPing,
    LeastLoad,
    Random,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum SubscriptionSelectionMode {
    #[default]
    Auto,
    Active,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphBranch {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphRouteRule {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub match_type: RuleMatchType,
    pub value: String,
    /// `"proxy"` (default branch), `"direct"`, `"block"`, or a `GraphBranch.id`.
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GraphNodeData {
    Setup {
        #[serde(rename = "setupId")]
        setup_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(
            rename = "listenHost",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        listen_host: Option<String>,
        #[serde(rename = "mixedPort", default, skip_serializing_if = "Option::is_none")]
        mixed_port: Option<u16>,
        #[serde(rename = "httpPort", default, skip_serializing_if = "Option::is_none")]
        http_port: Option<u16>,
    },
    Group {
        #[serde(rename = "groupId", default, skip_serializing_if = "Option::is_none")]
        group_id: Option<String>,
        name: String,
        #[serde(rename = "groupKind", default)]
        group_kind: GroupKind,
        #[serde(
            rename = "activeFingerprint",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        active_fingerprint: Option<String>,
    },
    Subscription {
        #[serde(rename = "profileId")]
        profile_id: String,
        #[serde(rename = "selectionMode", default)]
        selection_mode: SubscriptionSelectionMode,
        #[serde(
            rename = "activeNodeId",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        active_node_id: Option<String>,
    },
    Server {
        #[serde(rename = "profileId")]
        profile_id: String,
        fingerprint: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Warp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(
            rename = "endpointHost",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        endpoint_host: Option<String>,
        #[serde(
            rename = "endpointPort",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        endpoint_port: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mtu: Option<u16>,
    },
    Router {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(rename = "regionPreset", default)]
        region_preset: RegionPreset,
        #[serde(rename = "bypassLan", default = "default_true")]
        bypass_lan: bool,
        #[serde(default)]
        rules: Vec<GraphRouteRule>,
        #[serde(default)]
        branches: Vec<GraphBranch>,
    },
    Balancer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default)]
        strategy: BalancerStrategy,
        #[serde(
            rename = "intervalSecs",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        interval_secs: Option<u32>,
        #[serde(
            rename = "toleranceMs",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        tolerance_ms: Option<u32>,
    },
    Frame {
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<String>,
        #[serde(default)]
        collapsed: bool,
    },
    Block {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        response: Option<String>,
    },
    Dns {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(rename = "remoteDns", default, skip_serializing_if = "Option::is_none")]
        remote_dns: Option<String>,
        #[serde(rename = "directDns", default, skip_serializing_if = "Option::is_none")]
        direct_dns: Option<String>,
        #[serde(rename = "fakeIp", default)]
        fake_ip: bool,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum GraphEdgeKind {
    #[default]
    Traffic,
    Member,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub id: String,
    pub source: String,
    #[serde(default)]
    pub source_handle: String,
    pub target: String,
    #[serde(default)]
    pub target_handle: String,
    #[serde(default)]
    pub kind: GraphEdgeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphDiagnostic {
    pub severity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphSaveResult {
    pub graph: RoutingGraph,
    pub diagnostics: Vec<GraphDiagnostic>,
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

fn find_cycle_edges(edges: &[&GraphEdge]) -> HashSet<String> {
    let mut adj: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for e in edges {
        adj.entry(e.source.as_str())
            .or_default()
            .push((e.target.as_str(), e.id.as_str()));
    }

    let mut state: HashMap<&str, u8> = HashMap::new(); // 0=unvisited, 1=visiting, 2=done
    let mut cycle_edges = HashSet::new();

    fn dfs<'a>(
        node: &'a str,
        adj: &HashMap<&'a str, Vec<(&'a str, &'a str)>>,
        state: &mut HashMap<&'a str, u8>,
        cycle_edges: &mut HashSet<String>,
    ) {
        state.insert(node, 1);
        if let Some(neighbors) = adj.get(node) {
            for &(next, edge_id) in neighbors {
                match state.get(next).copied().unwrap_or(0) {
                    1 => {
                        cycle_edges.insert(edge_id.to_string());
                    }
                    0 => dfs(next, adj, state, cycle_edges),
                    _ => {}
                }
            }
        }
        state.insert(node, 2);
    }

    for e in edges {
        if state.get(e.source.as_str()).copied().unwrap_or(0) == 0 {
            dfs(e.source.as_str(), &adj, &mut state, &mut cycle_edges);
        }
    }
    cycle_edges
}

/// The address the proxy of a graph listens on. Sharing the proxy with
/// the network has to be switched on: without it the address is the loopback,
/// so a graph can never open the proxy to the network by accident.
fn graph_listen_addr(settings: &AppSettings, listen_host: Option<&str>, setup: &Setup) -> String {
    let host = listen_host
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let s = setup.listen_host.trim();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
        .unwrap_or("");
    effective_listen_addr(settings.allow_lan, host)
}

pub fn validate_graph(
    graph: &RoutingGraph,
    setups: &[Setup],
    profiles: &[Profile],
    groups: &[ProxyGroup],
    settings: &AppSettings,
) -> Vec<GraphDiagnostic> {
    let mut diagnostics = Vec::new();
    let node_map: HashMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let reachable: HashSet<_> = graph
        .nodes
        .iter()
        .filter(|node| matches!(node.data, GraphNodeData::Setup { .. }))
        .flat_map(|node| collect_reachable_from(graph, &node.id))
        .collect();
    let mut node_ids = HashSet::new();
    for node in &graph.nodes {
        if node.id.trim().is_empty() || !node_ids.insert(node.id.as_str()) {
            diagnostics.push(GraphDiagnostic {
                severity: "error".into(),
                node_id: Some(node.id.clone()),
                edge_id: None,
                message: "Every block must have a unique, nonempty ID.".into(),
            });
        }
    }

    // Check duplicate Setup nodes, invalid listenHost, and port collisions
    let mut setup_counts: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut port_owners: HashMap<u16, Vec<String>> = HashMap::new();
    for node in &graph.nodes {
        match &node.data {
            GraphNodeData::Setup {
                setup_id,
                listen_host,
                mixed_port,
                http_port,
                ..
            } => {
                setup_counts
                    .entry(setup_id.as_str())
                    .or_default()
                    .push(node.id.as_str());
                let matched_setup = setups.iter().find(|s| &s.id == setup_id);
                if matched_setup.is_none() {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: format!("Setup '{setup_id}' does not exist."),
                    });
                }
                if let Some(host) = listen_host {
                    let trimmed = host.trim();
                    if !trimmed.is_empty() && trimmed.parse::<std::net::IpAddr>().is_err() {
                        diagnostics.push(GraphDiagnostic {
                            severity: "error".into(),
                            node_id: Some(node.id.clone()),
                            edge_id: None,
                            message: format!("Invalid listen IP address '{trimmed}'."),
                        });
                    }
                }
                let eff_mixed = mixed_port.or_else(|| matched_setup.map(|s| s.mixed_port));
                let eff_http = http_port.or_else(|| matched_setup.map(|s| s.http_port));
                if let (Some(m), Some(h)) = (eff_mixed, eff_http) {
                    if m == 0 || h == 0 {
                        diagnostics.push(GraphDiagnostic {
                            severity: "error".into(),
                            node_id: Some(node.id.clone()),
                            edge_id: None,
                            message: "Input node ports must be between 1 and 65535.".into(),
                        });
                    }
                    if m > 0 {
                        port_owners.entry(m).or_default().push(node.id.clone());
                    }
                    // A shared port is one listener, so it is owned once.
                    if h > 0 && h != m {
                        port_owners.entry(h).or_default().push(node.id.clone());
                    }
                }
            }
            GraphNodeData::Subscription { profile_id, .. } => {
                if !profiles.iter().any(|p| &p.id == profile_id) {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: format!("Subscription '{profile_id}' was not found."),
                    });
                }
            }
            GraphNodeData::Server {
                profile_id,
                fingerprint,
                ..
            } => {
                let profile = profiles.iter().find(|p| &p.id == profile_id);
                match profile {
                    None => diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: format!("Subscription '{profile_id}' for server was not found."),
                    }),
                    Some(p) => {
                        let found = p
                            .nodes
                            .iter()
                            .any(|n| node_fingerprint(n) == *fingerprint || n.id == *fingerprint);
                        if !found {
                            diagnostics.push(GraphDiagnostic {
                                severity: "error".into(),
                                node_id: Some(node.id.clone()),
                                edge_id: None,
                                message: "Selected server is no longer in its subscription.".into(),
                            });
                        }
                    }
                }
            }
            GraphNodeData::Warp { .. } => {
                if settings.warp_config.is_none() {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: "WARP account is not registered yet.".into(),
                    });
                }
            }
            GraphNodeData::Group { group_id, name, .. } => {
                let member_edges = member_edges_for(graph, &node.id);
                let has_members = if member_edges.is_empty() {
                    group_id
                        .as_ref()
                        .and_then(|id| groups.iter().find(|group| group.id == *id))
                        .is_some_and(|group| {
                            group.enabled
                                && profiles.iter().any(|profile| {
                                    group.profile_ids.contains(&profile.id)
                                        && !profile.nodes.is_empty()
                                })
                        })
                } else {
                    member_edges.iter().any(|edge| {
                        node_map.get(edge.source.as_str()).is_some_and(|source| {
                            match &source.data {
                                GraphNodeData::Subscription { profile_id, .. } => {
                                    profiles.iter().any(|profile| {
                                        profile.id == *profile_id && !profile.nodes.is_empty()
                                    })
                                }
                                _ => true,
                            }
                        })
                    })
                };
                if !has_members {
                    diagnostics.push(GraphDiagnostic {
                        severity: if reachable.contains(&node.id) {
                            "error"
                        } else {
                            "warning"
                        }
                        .into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: format!("Group '{name}' has no member configurations."),
                    });
                }
            }
            GraphNodeData::Balancer { label, .. } => {
                let has_out = graph
                    .edges
                    .iter()
                    .any(|e| e.kind == GraphEdgeKind::Traffic && e.source == node.id);
                if !has_out {
                    diagnostics.push(GraphDiagnostic {
                        severity: "warning".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: format!(
                            "Balancer '{}' has no connected outputs.",
                            label.as_deref().unwrap_or("Balancer")
                        ),
                    });
                }
            }
            GraphNodeData::Block { label, .. } => {
                let has_out = graph
                    .edges
                    .iter()
                    .any(|e| e.kind == GraphEdgeKind::Traffic && e.source == node.id);
                if has_out {
                    diagnostics.push(GraphDiagnostic {
                        severity: "warning".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: format!(
                            "Block '{}' is a terminal sinkhole; outgoing connections are ignored.",
                            label.as_deref().unwrap_or("Block")
                        ),
                    });
                }
            }
            GraphNodeData::Dns { label, .. } => {
                let has_out = graph
                    .edges
                    .iter()
                    .any(|e| e.kind == GraphEdgeKind::Traffic && e.source == node.id);
                if !has_out {
                    diagnostics.push(GraphDiagnostic {
                        severity: "warning".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: format!(
                            "DNS '{}' has no connected output.",
                            label.as_deref().unwrap_or("DNS")
                        ),
                    });
                }
            }
            GraphNodeData::Router {
                rules, branches, ..
            } => {
                let mut errors = Vec::new();
                if outgoing_traffic_edge(graph, &node.id, "default").is_none() {
                    errors.push("Connect the Router's Default socket to a proxy or Block.".into());
                }
                for rule in rules.iter().filter(|rule| rule.enabled) {
                    if !matches!(rule.target.as_str(), "direct" | "block" | "proxy")
                        && (!branches.iter().any(|branch| branch.id == rule.target)
                            || outgoing_traffic_edge(
                                graph,
                                &node.id,
                                &format!("branch:{}", rule.target),
                            )
                            .is_none())
                    {
                        errors.push(format!(
                            "Rule targets an unwired or missing branch '{}'.",
                            rule.target
                        ));
                    }
                    let val = rule.value.trim();
                    let valid = match rule.match_type {
                        RuleMatchType::IpCidr => crate::config_gen::is_valid_ip_cidr(val),
                        RuleMatchType::Port => val.parse::<u16>().is_ok_and(|port| port > 0),
                        RuleMatchType::ProcessName | RuleMatchType::ProcessPath => {
                            settings.core_type == crate::models::CoreType::SingBox
                                && !val.is_empty()
                        }
                        _ => !val.is_empty(),
                    };
                    if !valid {
                        errors.push(format!(
                            "The selected core cannot enforce the rule for '{}'.",
                            val
                        ));
                    }
                }
                for message in errors {
                    diagnostics.push(GraphDiagnostic {
                        severity: if reachable.contains(&node.id) {
                            "error"
                        } else {
                            "warning"
                        }
                        .into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message,
                    });
                }
            }
            GraphNodeData::Frame { .. } => {}
        }
    }

    for (setup_id, node_ids) in setup_counts {
        if node_ids.len() > 1 {
            for nid in node_ids {
                diagnostics.push(GraphDiagnostic {
                    severity: "warning".into(),
                    node_id: Some(nid.to_string()),
                    edge_id: None,
                    message: format!("Multiple blocks reference setup '{setup_id}'."),
                });
            }
        }
    }

    for (port, owners) in port_owners {
        if owners.len() > 1 {
            for nid in owners {
                diagnostics.push(GraphDiagnostic {
                    severity: "error".into(),
                    node_id: Some(nid),
                    edge_id: None,
                    message: format!("Port {port} is used by multiple Input nodes."),
                });
            }
        }
    }

    // Edge wiring validation
    let mut traffic_edges = Vec::new();
    let mut member_edges = Vec::new();

    let mut edge_ids = HashSet::new();
    for edge in &graph.edges {
        if edge.id.trim().is_empty() || !edge_ids.insert(edge.id.as_str()) {
            diagnostics.push(GraphDiagnostic {
                severity: "error".into(),
                node_id: Some(edge.source.clone()),
                edge_id: Some(edge.id.clone()),
                message: "Every connection must have a unique, nonempty ID.".into(),
            });
        }
        if edge.source == edge.target {
            diagnostics.push(GraphDiagnostic {
                severity: "error".into(),
                node_id: Some(edge.source.clone()),
                edge_id: Some(edge.id.clone()),
                message: "A block cannot connect to itself.".into(),
            });
            continue;
        }
        let Some(src) = node_map.get(edge.source.as_str()) else {
            diagnostics.push(GraphDiagnostic {
                severity: "error".into(),
                node_id: None,
                edge_id: Some(edge.id.clone()),
                message: "Edge source block is missing.".into(),
            });
            continue;
        };
        let Some(dst) = node_map.get(edge.target.as_str()) else {
            diagnostics.push(GraphDiagnostic {
                severity: "error".into(),
                node_id: None,
                edge_id: Some(edge.id.clone()),
                message: "Edge target block is missing.".into(),
            });
            continue;
        };

        match edge.kind {
            GraphEdgeKind::Member => {
                member_edges.push(edge);
                if edge.target_handle != "members" {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(dst.id.clone()),
                        edge_id: Some(edge.id.clone()),
                        message: "Member connection must target a Group's members socket.".into(),
                    });
                }
                if !matches!(dst.data, GraphNodeData::Group { .. }) {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(dst.id.clone()),
                        edge_id: Some(edge.id.clone()),
                        message: "Only Group blocks can accept member connections.".into(),
                    });
                }
                if matches!(
                    src.data,
                    GraphNodeData::Setup { .. }
                        | GraphNodeData::Router { .. }
                        | GraphNodeData::Balancer { .. }
                        | GraphNodeData::Frame { .. }
                        | GraphNodeData::Block { .. }
                        | GraphNodeData::Dns { .. }
                ) {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(src.id.clone()),
                        edge_id: Some(edge.id.clone()),
                        message: "Setup, Router, Balancer, DNS, Block, and Frame blocks cannot be group members."
                            .into(),
                    });
                }
            }
            GraphEdgeKind::Traffic => {
                traffic_edges.push(edge);
                let source_handle = if edge.source_handle.is_empty() {
                    "out"
                } else {
                    &edge.source_handle
                };
                let valid_source = match &src.data {
                    GraphNodeData::Setup { .. }
                    | GraphNodeData::Dns { .. }
                    | GraphNodeData::Balancer { .. } => source_handle == "out",
                    GraphNodeData::Group { .. }
                    | GraphNodeData::Server { .. }
                    | GraphNodeData::Warp { .. } => source_handle == "next",
                    GraphNodeData::Router { branches, .. } => {
                        matches!(source_handle, "default" | "direct")
                            || source_handle
                                .strip_prefix("branch:")
                                .is_some_and(|id| branches.iter().any(|branch| branch.id == id))
                    }
                    _ => false,
                };
                if !valid_source || !matches!(edge.target_handle.as_str(), "" | "in") {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(dst.id.clone()),
                        edge_id: Some(edge.id.clone()),
                        message:
                            "Traffic connection uses a socket the source or target does not expose."
                                .into(),
                    });
                }
                if matches!(
                    dst.data,
                    GraphNodeData::Setup { .. }
                        | GraphNodeData::Frame { .. }
                        | GraphNodeData::Subscription { .. }
                ) {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(dst.id.clone()),
                        edge_id: Some(edge.id.clone()),
                        message: "Traffic cannot flow into a Setup, Frame, or Profile block. Connect Profile's Pool socket into a Group's Members socket.".into(),
                    });
                }
                if matches!(
                    src.data,
                    GraphNodeData::Frame { .. } | GraphNodeData::Subscription { .. }
                ) {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(src.id.clone()),
                        edge_id: Some(edge.id.clone()),
                        message: "Frame and Profile blocks cannot emit traffic directly. Connect Profile's Pool socket into a Group's Members socket.".into(),
                    });
                }
            }
        }
    }

    // Enforce single outgoing traffic edge per source socket (except Balancer outputs).
    let mut outgoing_traffic_by_handle: HashMap<(&str, &str), Vec<&GraphEdge>> = HashMap::new();
    for e in &traffic_edges {
        let h = if e.source_handle.is_empty() {
            "out"
        } else {
            e.source_handle.as_str()
        };
        outgoing_traffic_by_handle
            .entry((e.source.as_str(), h))
            .or_default()
            .push(e);
    }
    for ((src_id, _handle), edges) in outgoing_traffic_by_handle {
        if edges.len() > 1 {
            let is_balancer = node_map
                .get(src_id)
                .map(|n| matches!(n.data, GraphNodeData::Balancer { .. }))
                .unwrap_or(false);
            if !is_balancer {
                for e in &edges[1..] {
                    diagnostics.push(GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(src_id.to_string()),
                        edge_id: Some(e.id.clone()),
                        message: "A traffic output socket can only connect to one target. Use a Balancer block to split traffic across multiple outputs.".into(),
                    });
                }
            }
        }
    }

    for eid in find_cycle_edges(&traffic_edges) {
        diagnostics.push(GraphDiagnostic {
            severity: "error".into(),
            node_id: None,
            edge_id: Some(eid),
            message: "Traffic cycle detected in routing graph.".into(),
        });
    }
    for eid in find_cycle_edges(&member_edges) {
        diagnostics.push(GraphDiagnostic {
            severity: "error".into(),
            node_id: None,
            edge_id: Some(eid),
            message: "Group membership cycle detected.".into(),
        });
    }

    // Also check combined dependency cycles (Traffic source->target + Member target->source)
    let mut combined_adj: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for e in &graph.edges {
        match e.kind {
            GraphEdgeKind::Traffic => combined_adj
                .entry(e.source.as_str())
                .or_default()
                .push((e.target.as_str(), e.id.as_str())),
            GraphEdgeKind::Member => combined_adj
                .entry(e.target.as_str())
                .or_default()
                .push((e.source.as_str(), e.id.as_str())),
        }
    }
    let mut c_state: HashMap<&str, u8> = HashMap::new();
    let mut combined_cycles = HashSet::new();
    fn dfs_combined<'a>(
        node: &'a str,
        adj: &HashMap<&'a str, Vec<(&'a str, &'a str)>>,
        state: &mut HashMap<&'a str, u8>,
        out: &mut HashSet<String>,
    ) {
        state.insert(node, 1);
        if let Some(neighbors) = adj.get(node) {
            for &(next, eid) in neighbors {
                match state.get(next).copied().unwrap_or(0) {
                    1 => {
                        out.insert(eid.to_string());
                    }
                    0 => dfs_combined(next, adj, state, out),
                    _ => {}
                }
            }
        }
        state.insert(node, 2);
    }
    for n in &graph.nodes {
        if c_state.get(n.id.as_str()).copied().unwrap_or(0) == 0 {
            dfs_combined(
                n.id.as_str(),
                &combined_adj,
                &mut c_state,
                &mut combined_cycles,
            );
        }
    }
    for eid in combined_cycles {
        diagnostics.push(GraphDiagnostic {
            severity: "error".into(),
            node_id: None,
            edge_id: Some(eid),
            message: "Dependency cycle detected between traffic and group membership.".into(),
        });
    }

    diagnostics
}

// ---------------------------------------------------------------------------
// Auto-seeding from legacy Setups / Groups / Chains
// ---------------------------------------------------------------------------

pub fn seed_graph_from_legacy(
    setups: &[Setup],
    groups: &[ProxyGroup],
    profiles: &[Profile],
    _settings: &AppSettings,
) -> RoutingGraph {
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut edge_counter = 0usize;
    let mut next_edge_id = || {
        edge_counter += 1;
        format!("e-{edge_counter}")
    };

    let advanced_setups: Vec<&Setup> = setups.iter().filter(|s| !s.default).collect();
    let multi_setup = advanced_setups.len() > 1;
    let mut sub_nodes_by_profile: HashMap<String, String> = HashMap::new();
    let mut sub_y_offset = 60.0f64;

    for (idx, setup) in advanced_setups.iter().enumerate() {
        let base_y = 60.0 + (idx as f64) * 380.0;
        let frame_x = 24.0;
        let frame_y = base_y - 36.0;
        let frame_id = if multi_setup {
            let fid = format!("frame-{}", setup.id);
            nodes.push(GraphNode {
                id: fid.clone(),
                x: frame_x,
                y: frame_y,
                width: Some(1120.0),
                height: Some(320.0),
                parent_id: None,
                data: GraphNodeData::Frame {
                    label: setup.name.clone(),
                    note: Some(if setup.mixed_port == setup.http_port {
                        format!("SOCKS/HTTP :{}", setup.mixed_port)
                    } else {
                        format!("SOCKS :{} · HTTP :{}", setup.mixed_port, setup.http_port)
                    }),
                    tone: None,
                    collapsed: false,
                },
            });
            Some(fid)
        } else {
            None
        };
        let to_child_x = |abs_x: f64| {
            if frame_id.is_some() {
                abs_x - frame_x
            } else {
                abs_x
            }
        };
        let to_child_y = |abs_y: f64| {
            if frame_id.is_some() {
                abs_y - frame_y
            } else {
                abs_y
            }
        };

        let setup_node_id = format!("setup-{}", setup.id);
        nodes.push(GraphNode {
            id: setup_node_id.clone(),
            x: to_child_x(60.0),
            y: to_child_y(base_y + 40.0),
            width: None,
            height: None,
            parent_id: frame_id.clone(),
            data: GraphNodeData::Setup {
                setup_id: setup.id.clone(),
                label: Some(setup.name.clone()),
                listen_host: Some(setup.listen_host.clone()),
                mixed_port: Some(setup.mixed_port),
                http_port: Some(setup.http_port),
            },
        });

        let mut upstream_id = setup_node_id;
        let mut upstream_handle = "out".to_string();
        let mut cursor_x = 340.0;

        let needs_router = !setup.rules.is_empty() || setup.region_preset != RegionPreset::Global;
        if needs_router {
            let router_id = format!("router-{}", setup.id);
            let mapped_rules = setup
                .rules
                .iter()
                .map(|r| GraphRouteRule {
                    id: r.id.clone(),
                    enabled: r.enabled,
                    match_type: r.match_type,
                    value: r.value.clone(),
                    target: match r.action {
                        RuleAction::Proxy => "proxy".to_string(),
                        RuleAction::Direct => "direct".to_string(),
                        RuleAction::Block => "block".to_string(),
                    },
                    note: r.note.clone(),
                })
                .collect();

            nodes.push(GraphNode {
                id: router_id.clone(),
                x: to_child_x(cursor_x),
                y: to_child_y(base_y + 20.0),
                width: None,
                height: None,
                parent_id: frame_id.clone(),
                data: GraphNodeData::Router {
                    label: Some("Rules".to_string()),
                    region_preset: setup.region_preset,
                    bypass_lan: true,
                    rules: mapped_rules,
                    branches: Vec::new(),
                },
            });
            edges.push(GraphEdge {
                id: next_edge_id(),
                source: upstream_id,
                source_handle: upstream_handle,
                target: router_id.clone(),
                target_handle: "in".to_string(),
                kind: GraphEdgeKind::Traffic,
            });
            upstream_id = router_id;
            upstream_handle = "default".to_string();
            cursor_x += 280.0;
        }

        // Helper to create or reuse a subscription node
        fn ensure_sub(
            nodes: &mut Vec<GraphNode>,
            sub_nodes_by_profile: &mut HashMap<String, String>,
            profile_id: &str,
            x: f64,
            y: f64,
            parent: Option<String>,
        ) -> String {
            if let Some(existing) = sub_nodes_by_profile.get(profile_id) {
                return existing.clone();
            }
            let nid = format!("sub-{profile_id}");
            nodes.push(GraphNode {
                id: nid.clone(),
                x,
                y,
                width: None,
                height: None,
                parent_id: parent,
                data: GraphNodeData::Subscription {
                    profile_id: profile_id.to_string(),
                    selection_mode: SubscriptionSelectionMode::Auto,
                    active_node_id: None,
                },
            });
            sub_nodes_by_profile.insert(profile_id.to_string(), nid.clone());
            nid
        }

        if let Some(gid) = &setup.group_id {
            if let Some(group) = groups.iter().find(|g| &g.id == gid) {
                let group_node_id = format!("group-{}", group.id);
                let has_group_node = nodes.iter().any(|n| n.id == group_node_id);

                // Optional unblocker hop BEFORE main group
                let mut unblocker_node_id: Option<String> = None;
                if group.chain.status == ChainStatus::Unblocker {
                    match group.chain.unblocker_mode {
                        ChainMode::Warp => {
                            let wid = format!("warp-unblocker-{}", setup.id);
                            nodes.push(GraphNode {
                                id: wid.clone(),
                                x: to_child_x(cursor_x),
                                y: to_child_y(base_y + 40.0),
                                width: None,
                                height: None,
                                parent_id: frame_id.clone(),
                                data: GraphNodeData::Warp {
                                    label: Some("WARP Unblocker".to_string()),
                                    endpoint_host: None,
                                    endpoint_port: None,
                                    mtu: None,
                                },
                            });
                            unblocker_node_id = Some(wid);
                            cursor_x += 260.0;
                        }
                        ChainMode::Profile => {
                            if let Some(pid) = &group.chain.unblocker_profile_id {
                                let hid = if let Some(hgid) = pid.strip_prefix("group:") {
                                    let gnid = format!("group-{hgid}");
                                    if !nodes.iter().any(|n| n.id == gnid) {
                                        if let Some(hg) = groups.iter().find(|g| g.id == hgid) {
                                            nodes.push(GraphNode {
                                                id: gnid.clone(),
                                                x: to_child_x(cursor_x),
                                                y: to_child_y(base_y + 40.0),
                                                width: None,
                                                height: None,
                                                parent_id: frame_id.clone(),
                                                data: GraphNodeData::Group {
                                                    group_id: Some(hg.id.clone()),
                                                    name: hg.name.clone(),
                                                    group_kind: hg.kind.clone(),
                                                    active_fingerprint: hg
                                                        .active_fingerprint
                                                        .clone(),
                                                },
                                            });
                                        }
                                    }
                                    gnid
                                } else {
                                    ensure_sub(
                                        &mut nodes,
                                        &mut sub_nodes_by_profile,
                                        pid,
                                        cursor_x,
                                        base_y + 40.0,
                                        frame_id.clone(),
                                    )
                                };
                                unblocker_node_id = Some(hid);
                                cursor_x += 260.0;
                            }
                        }
                    }
                }

                if !has_group_node {
                    nodes.push(GraphNode {
                        id: group_node_id.clone(),
                        x: to_child_x(cursor_x),
                        y: to_child_y(base_y + 40.0),
                        width: None,
                        height: None,
                        parent_id: frame_id.clone(),
                        data: GraphNodeData::Group {
                            group_id: Some(group.id.clone()),
                            name: group.name.clone(),
                            group_kind: group.kind.clone(),
                            active_fingerprint: group.active_fingerprint.clone(),
                        },
                    });
                    for (p_idx, pid) in group.profile_ids.iter().enumerate() {
                        if profiles.iter().any(|p| &p.id == pid) {
                            let sid = ensure_sub(
                                &mut nodes,
                                &mut sub_nodes_by_profile,
                                pid,
                                cursor_x - 280.0,
                                base_y + 160.0 + (p_idx as f64) * 110.0,
                                None,
                            );
                            edges.push(GraphEdge {
                                id: next_edge_id(),
                                source: sid,
                                source_handle: "pool".to_string(),
                                target: group_node_id.clone(),
                                target_handle: "members".to_string(),
                                kind: GraphEdgeKind::Member,
                            });
                        }
                    }
                }

                if let Some(uid) = unblocker_node_id {
                    edges.push(GraphEdge {
                        id: next_edge_id(),
                        source: upstream_id,
                        source_handle: upstream_handle,
                        target: uid.clone(),
                        target_handle: "in".to_string(),
                        kind: GraphEdgeKind::Traffic,
                    });
                    edges.push(GraphEdge {
                        id: next_edge_id(),
                        source: uid,
                        source_handle: "next".to_string(),
                        target: group_node_id.clone(),
                        target_handle: "in".to_string(),
                        kind: GraphEdgeKind::Traffic,
                    });
                } else {
                    edges.push(GraphEdge {
                        id: next_edge_id(),
                        source: upstream_id,
                        source_handle: upstream_handle,
                        target: group_node_id.clone(),
                        target_handle: "in".to_string(),
                        kind: GraphEdgeKind::Traffic,
                    });
                }

                cursor_x += 260.0;

                // Optional extra-security hop AFTER main group
                if group.chain.status == ChainStatus::ExtraSecurity {
                    match group.chain.extra_security_mode {
                        ChainMode::Warp => {
                            let wid = format!("warp-extra-{}", setup.id);
                            nodes.push(GraphNode {
                                id: wid.clone(),
                                x: to_child_x(cursor_x),
                                y: to_child_y(base_y + 40.0),
                                width: None,
                                height: None,
                                parent_id: frame_id.clone(),
                                data: GraphNodeData::Warp {
                                    label: Some("WARP Exit".to_string()),
                                    endpoint_host: None,
                                    endpoint_port: None,
                                    mtu: None,
                                },
                            });
                            edges.push(GraphEdge {
                                id: next_edge_id(),
                                source: group_node_id,
                                source_handle: "next".to_string(),
                                target: wid,
                                target_handle: "in".to_string(),
                                kind: GraphEdgeKind::Traffic,
                            });
                        }
                        ChainMode::Profile => {
                            if let Some(pid) = &group.chain.extra_security_profile_id {
                                let hid = if let Some(hgid) = pid.strip_prefix("group:") {
                                    let gnid = format!("group-{hgid}");
                                    if !nodes.iter().any(|n| n.id == gnid) {
                                        if let Some(hg) = groups.iter().find(|g| g.id == hgid) {
                                            nodes.push(GraphNode {
                                                id: gnid.clone(),
                                                x: to_child_x(cursor_x),
                                                y: to_child_y(base_y + 40.0),
                                                width: None,
                                                height: None,
                                                parent_id: frame_id.clone(),
                                                data: GraphNodeData::Group {
                                                    group_id: Some(hg.id.clone()),
                                                    name: hg.name.clone(),
                                                    group_kind: hg.kind.clone(),
                                                    active_fingerprint: hg
                                                        .active_fingerprint
                                                        .clone(),
                                                },
                                            });
                                        }
                                    }
                                    gnid
                                } else {
                                    ensure_sub(
                                        &mut nodes,
                                        &mut sub_nodes_by_profile,
                                        pid,
                                        cursor_x,
                                        base_y + 40.0,
                                        frame_id.clone(),
                                    )
                                };
                                edges.push(GraphEdge {
                                    id: next_edge_id(),
                                    source: group_node_id,
                                    source_handle: "next".to_string(),
                                    target: hid,
                                    target_handle: "in".to_string(),
                                    kind: GraphEdgeKind::Traffic,
                                });
                            }
                        }
                    }
                }
            }
        } else if let Some(pid) = &setup.profile_id {
            if let Some(prof) = profiles.iter().find(|p| &p.id == pid) {
                let sid = ensure_sub(
                    &mut nodes,
                    &mut sub_nodes_by_profile,
                    pid,
                    cursor_x - 40.0,
                    base_y + 180.0,
                    frame_id.clone(),
                );
                let grp_id = format!("group-seed-{}", setup.id);
                nodes.push(GraphNode {
                    id: grp_id.clone(),
                    x: to_child_x(cursor_x + 220.0),
                    y: to_child_y(base_y + 40.0),
                    width: None,
                    height: None,
                    parent_id: frame_id.clone(),
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: prof.name.clone(),
                        group_kind: GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                });
                edges.push(GraphEdge {
                    id: next_edge_id(),
                    source: sid,
                    source_handle: "pool".to_string(),
                    target: grp_id.clone(),
                    target_handle: "members".to_string(),
                    kind: GraphEdgeKind::Member,
                });
                edges.push(GraphEdge {
                    id: next_edge_id(),
                    source: upstream_id,
                    source_handle: upstream_handle,
                    target: grp_id,
                    target_handle: "in".to_string(),
                    kind: GraphEdgeKind::Traffic,
                });
            }
        }
        sub_y_offset += 140.0;
    }

    let _ = sub_y_offset;
    RoutingGraph {
        version: default_version(),
        nodes,
        edges,
    }
}

// ---------------------------------------------------------------------------
// Shared Graph Resolution Helpers
// ---------------------------------------------------------------------------

fn collect_reachable_from(graph: &RoutingGraph, start_id: &str) -> HashSet<String> {
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for edge in &graph.edges {
        match edge.kind {
            GraphEdgeKind::Traffic => {
                adj.entry(edge.source.as_str())
                    .or_default()
                    .push(edge.target.as_str());
            }
            GraphEdgeKind::Member => {
                adj.entry(edge.target.as_str())
                    .or_default()
                    .push(edge.source.as_str());
            }
        }
    }
    let mut visited = HashSet::new();
    let mut stack = vec![start_id.to_string()];
    while let Some(cur) = stack.pop() {
        if !visited.insert(cur.clone()) {
            continue;
        }
        if let Some(neighbors) = adj.get(cur.as_str()) {
            for &next in neighbors {
                if !visited.contains(next) {
                    stack.push(next.to_string());
                }
            }
        }
    }
    visited
}

/// Returns the IDs of all `ProxyGroup`s that lie on the active path (traffic or
/// member pool) of at least one currently connected setup.
pub fn active_group_ids_for_connected_setups(
    graph: &RoutingGraph,
    connected_setup_ids: &HashSet<String>,
    setups: &[Setup],
    groups: &[ProxyGroup],
) -> HashSet<String> {
    let mut active = HashSet::new();
    for setup_id in connected_setup_ids {
        let is_default = setups.iter().any(|s| &s.id == setup_id && s.default);
        if !is_default {
            if let Some(setup_node) = find_setup_node(graph, setup_id) {
                if outgoing_traffic_edge(graph, &setup_node.id, "out").is_some() {
                    let reachable = collect_reachable_from(graph, &setup_node.id);
                    for node in &graph.nodes {
                        if reachable.contains(&node.id) {
                            if let GraphNodeData::Group {
                                group_id: Some(gid),
                                ..
                            } = &node.data
                            {
                                active.insert(gid.clone());
                            }
                        }
                    }
                    continue;
                }
            }
        }
        // Fallback when setup is not wired on the canvas
        if let Some(setup) = setups.iter().find(|s| &s.id == setup_id) {
            if let Some(gid) = &setup.group_id {
                active.insert(gid.clone());
                if let Some(group) = groups.iter().find(|g| &g.id == gid) {
                    let hop_pid = match group.chain.status {
                        ChainStatus::Unblocker
                            if group.chain.unblocker_mode == ChainMode::Profile =>
                        {
                            group.chain.unblocker_profile_id.as_deref()
                        }
                        ChainStatus::ExtraSecurity
                            if group.chain.extra_security_mode == ChainMode::Profile =>
                        {
                            group.chain.extra_security_profile_id.as_deref()
                        }
                        _ => None,
                    };
                    if let Some(hgid) = hop_pid.and_then(|id| id.strip_prefix("group:")) {
                        active.insert(hgid.to_string());
                    }
                }
            }
        }
    }
    active
}

/// A wired profile or explicit Server can affect a Setup even when no
/// persisted Group is attached to that part of its canvas.
pub fn setup_ids_using_profile_in_graph(graph: &RoutingGraph, profile_id: &str) -> HashSet<String> {
    graph
        .nodes
        .iter()
        .filter_map(|node| {
            let GraphNodeData::Setup { setup_id, .. } = &node.data else {
                return None;
            };
            let reachable = collect_reachable_from(graph, &node.id);
            graph
                .nodes
                .iter()
                .any(|candidate| {
                    reachable.contains(&candidate.id)
                        && matches!(&candidate.data,
                GraphNodeData::Subscription { profile_id: id, .. }
                | GraphNodeData::Server { profile_id: id, .. } if id == profile_id)
                })
                .then(|| setup_id.clone())
        })
        .collect()
}

/// Returns the IDs of all setups in `graph` whose outgoing path reaches `group_id`.
pub fn setup_ids_using_group_in_graph(graph: &RoutingGraph, group_id: &str) -> HashSet<String> {
    let mut result = HashSet::new();
    for node in &graph.nodes {
        let GraphNodeData::Setup { setup_id, .. } = &node.data else {
            continue;
        };
        if outgoing_traffic_edge(graph, &node.id, "out").is_none() {
            continue;
        }
        let reachable = collect_reachable_from(graph, &node.id);
        let uses_group = graph.nodes.iter().any(|n| {
            reachable.contains(&n.id)
                && matches!(
                    &n.data,
                    GraphNodeData::Group {
                        group_id: Some(gid),
                        ..
                    } if gid == group_id
                )
        });
        if uses_group {
            result.insert(setup_id.clone());
        }
    }
    result
}

fn find_setup_node<'a>(graph: &'a RoutingGraph, setup_id: &str) -> Option<&'a GraphNode> {
    graph.nodes.iter().find(|n| match &n.data {
        GraphNodeData::Setup { setup_id: sid, .. } => sid == setup_id,
        _ => false,
    })
}

fn outgoing_traffic_edge<'a>(
    graph: &'a RoutingGraph,
    node_id: &str,
    handle: &str,
) -> Option<&'a GraphEdge> {
    graph.edges.iter().find(|e| {
        e.kind == GraphEdgeKind::Traffic
            && e.source == node_id
            && (e.source_handle == handle || (handle == "out" && e.source_handle.is_empty()))
    })
}

fn outgoing_traffic_edges<'a>(
    graph: &'a RoutingGraph,
    node_id: &str,
    handle: &str,
) -> Vec<&'a GraphEdge> {
    graph
        .edges
        .iter()
        .filter(|e| {
            e.kind == GraphEdgeKind::Traffic
                && e.source == node_id
                && (e.source_handle == handle || (e.source_handle.is_empty() && handle == "out"))
        })
        .collect()
}

fn member_edges_for<'a>(graph: &'a RoutingGraph, group_node_id: &str) -> Vec<&'a GraphEdge> {
    graph
        .edges
        .iter()
        .filter(|e| e.kind == GraphEdgeKind::Member && e.target == group_node_id)
        .collect()
}

fn resolve_server_node<'a>(
    profiles: &'a [Profile],
    profile_id: &str,
    fingerprint: &str,
) -> Option<&'a ProxyNode> {
    let p = profiles.iter().find(|p| p.id == profile_id)?;
    p.nodes
        .iter()
        .find(|n| node_fingerprint(n) == fingerprint || n.id == fingerprint)
}

fn apply_warp_overrides(base: &WarpConfig, node_data: &GraphNodeData) -> WarpConfig {
    let mut w = base.clone();
    if let GraphNodeData::Warp {
        endpoint_host,
        endpoint_port,
        mtu,
        ..
    } = node_data
    {
        if let Some(host) = endpoint_host {
            if !host.trim().is_empty() {
                w.endpoint_host = host.trim().to_string();
            }
        }
        if let Some(port) = endpoint_port {
            if *port > 0 {
                w.endpoint_port = *port;
            }
        }
        if let Some(m) = mtu {
            if *m >= 1280 {
                w.mtu = *m;
            }
        }
    }
    w
}

// ---------------------------------------------------------------------------
// Sing-Box Graph Compiler
// ---------------------------------------------------------------------------

struct SingboxCompiler<'a> {
    graph: &'a RoutingGraph,
    node_map: HashMap<&'a str, &'a GraphNode>,
    all_profiles: &'a [Profile],
    groups: &'a [ProxyGroup],
    settings: &'a AppSettings,
    test_url: &'a str,
    outbounds: Vec<Value>,
    endpoints: Vec<Value>,
    emitted: HashMap<(String, Option<String>), String>,
    visiting: HashSet<(String, Option<String>)>,
    used_tags: HashSet<String>,
    configured_nodes: HashSet<String>,
    counter: usize,
}

impl<'a> SingboxCompiler<'a> {
    fn unique_tag(&mut self, preferred: &str) -> String {
        if self.used_tags.insert(preferred.to_string()) {
            return preferred.to_string();
        }
        loop {
            self.counter += 1;
            let candidate = format!("{preferred}-{}", self.counter);
            if self.used_tags.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    fn emit_node_outbound_with_detour(
        &mut self,
        node: &ProxyNode,
        preferred_tag: String,
        detour: Option<&str>,
    ) -> String {
        let tag = self.unique_tag(&preferred_tag);
        let mut ob = build_node_outbound(node, self.settings);
        ob["tag"] = json!(tag);
        if let Some(d) = detour {
            if d != "direct" {
                ob["detour"] = json!(d);
            }
        }
        self.configured_nodes.insert(node.id.clone());
        self.outbounds.push(ob);
        tag
    }

    /// Compiles a hop node (and any downstream `next` chain) given an optional
    /// `upstream_detour` tag, returning the final outbound tag for this branch.
    fn compile_hop(
        &mut self,
        node_id: &str,
        upstream_detour: Option<&str>,
    ) -> Result<String, String> {
        let cache_key = (node_id.to_string(), upstream_detour.map(|s| s.to_string()));
        let this_tag = if let Some(existing) = self.emitted.get(&cache_key) {
            existing.clone()
        } else {
            if !self.visiting.insert(cache_key.clone()) {
                return Err("Cycle detected while compiling routing graph.".to_string());
            }
            let node = (*self.node_map.get(node_id).ok_or_else(|| {
                self.visiting.remove(&cache_key);
                format!("Missing graph node '{node_id}'.")
            })?)
            .clone();
            let tag = match &node.data {
                GraphNodeData::Server {
                    profile_id,
                    fingerprint,
                    ..
                } => {
                    let proxy_node =
                        resolve_server_node(self.all_profiles, profile_id, fingerprint)
                            .ok_or_else(|| {
                                "Server block references a missing server.".to_string()
                            })?;
                    let base_tag = if upstream_detour.is_none() {
                        node_tag(proxy_node)
                    } else {
                        format!("g-{}-{}", node.id, proxy_node.id)
                    };
                    self.emit_node_outbound_with_detour(proxy_node, base_tag, upstream_detour)
                }
                GraphNodeData::Warp { .. } => {
                    let base_warp = self.settings.warp_config.as_ref().ok_or_else(|| {
                        "WARP block requires a registered WARP account.".to_string()
                    })?;
                    let warp = apply_warp_overrides(base_warp, &node.data);
                    let tag = self.unique_tag(&format!("warp-{}", node.id));
                    self.endpoints.push(build_warp_endpoint(
                        &tag,
                        &warp,
                        upstream_detour.filter(|d| *d != "direct"),
                    ));
                    tag
                }
                GraphNodeData::Subscription { .. } => {
                    return Err(
                        "Profile blocks cannot carry traffic directly. Connect its Pool socket into a Group block."
                            .to_string(),
                    );
                }
                GraphNodeData::Group {
                    group_id,
                    name,
                    group_kind,
                    active_fingerprint,
                } => self.compile_group_node(
                    &node,
                    group_id.as_deref(),
                    name,
                    group_kind,
                    active_fingerprint.as_deref(),
                    upstream_detour,
                )?,
                GraphNodeData::Balancer {
                    label,
                    strategy,
                    interval_secs,
                    tolerance_ms,
                } => {
                    let out_edges = outgoing_traffic_edges(self.graph, &node.id, "out");
                    if out_edges.is_empty() {
                        return Err(format!(
                            "Balancer '{}' has no connected outputs.",
                            label.as_deref().unwrap_or("Balancer")
                        ));
                    }
                    let mut target_tags = Vec::with_capacity(out_edges.len());
                    for edge in out_edges {
                        target_tags.push(self.compile_hop(&edge.target, upstream_detour)?);
                    }
                    let tag = self.unique_tag(&format!("bal-{}", node.id));
                    match strategy {
                        BalancerStrategy::LeastPing
                        | BalancerStrategy::LeastLoad
                        | BalancerStrategy::Fallback => {
                            let interval = interval_secs
                                .unwrap_or(self.settings.url_test_interval_secs)
                                .max(30);
                            let tolerance =
                                tolerance_ms.unwrap_or(self.settings.url_test_tolerance_ms);
                            self.outbounds.push(json!({
                                "type": "urltest",
                                "tag": tag,
                                "outbounds": target_tags,
                                "url": self.test_url,
                                "interval": format!("{interval}s"),
                                "tolerance": tolerance
                            }));
                        }
                        BalancerStrategy::RoundRobin | BalancerStrategy::Random => {
                            self.outbounds.push(json!({
                                "type": "selector",
                                "tag": tag,
                                "outbounds": target_tags,
                                "default": target_tags[0]
                            }));
                        }
                    }
                    tag
                }
                GraphNodeData::Block { .. } => "block".to_string(),
                GraphNodeData::Dns { label, .. } => {
                    let out_edge =
                        outgoing_traffic_edge(self.graph, &node.id, "out").ok_or_else(|| {
                            format!(
                                "DNS '{}' has no connected output.",
                                label.as_deref().unwrap_or("DNS")
                            )
                        })?;
                    return self.compile_hop(&out_edge.target, upstream_detour);
                }
                GraphNodeData::Router { .. } => {
                    return Err("Router blocks cannot be chained after another hop.".to_string());
                }
                GraphNodeData::Setup { .. } | GraphNodeData::Frame { .. } => {
                    return Err("Setup/Frame blocks cannot be used as traffic hops.".to_string());
                }
            };
            self.visiting.remove(&cache_key);
            self.emitted.insert(cache_key, tag.clone());
            tag
        };

        // Follow `next` edge if present
        if let Some(next_edge) = outgoing_traffic_edge(self.graph, node_id, "next") {
            return self.compile_hop(&next_edge.target, Some(&this_tag));
        }

        Ok(this_tag)
    }

    fn compile_group_node(
        &mut self,
        node: &GraphNode,
        group_id: Option<&str>,
        name: &str,
        group_kind: &GroupKind,
        active_fingerprint: Option<&str>,
        upstream_detour: Option<&str>,
    ) -> Result<String, String> {
        let backing_group = group_id.and_then(|gid| self.groups.iter().find(|g| g.id == gid));
        let effective_kind = backing_group.map(|g| &g.kind).unwrap_or(group_kind);
        let effective_fp = backing_group
            .and_then(|g| g.active_fingerprint.as_deref())
            .or(active_fingerprint);

        let mut member_tags: Vec<String> = Vec::new();
        let mut fp_to_tag: HashMap<String, String> = HashMap::new();
        let member_edges = member_edges_for(self.graph, &node.id);

        if !member_edges.is_empty() {
            for edge in member_edges {
                let src_node = self
                    .node_map
                    .get(edge.source.as_str())
                    .ok_or_else(|| "Missing member source block.".to_string())?;
                match &src_node.data {
                    GraphNodeData::Subscription { profile_id, .. } => {
                        if let Some(profile) =
                            self.all_profiles.iter().find(|p| &p.id == profile_id)
                        {
                            for pnode in &profile.nodes {
                                let fp = node_fingerprint(pnode);
                                if fp_to_tag.contains_key(&fp) {
                                    continue;
                                }
                                let base_tag = if upstream_detour.is_none() {
                                    node_tag(pnode)
                                } else {
                                    format!("gm-{}-{}", node.id, pnode.id)
                                };
                                let t = self.emit_node_outbound_with_detour(
                                    pnode,
                                    base_tag,
                                    upstream_detour,
                                );
                                fp_to_tag.insert(fp, t.clone());
                                member_tags.push(t);
                            }
                        }
                    }
                    GraphNodeData::Server {
                        profile_id,
                        fingerprint,
                        ..
                    } => {
                        if let Some(pnode) =
                            resolve_server_node(self.all_profiles, profile_id, fingerprint)
                        {
                            let fp = node_fingerprint(pnode);
                            let base_tag = if upstream_detour.is_none() {
                                node_tag(pnode)
                            } else {
                                format!("gm-{}-{}", node.id, pnode.id)
                            };
                            let t = self.emit_node_outbound_with_detour(
                                pnode,
                                base_tag,
                                upstream_detour,
                            );
                            fp_to_tag.insert(fp, t.clone());
                            member_tags.push(t);
                        }
                    }
                    GraphNodeData::Group { .. } | GraphNodeData::Warp { .. } => {
                        let child_tag = self.compile_hop(&src_node.id, upstream_detour)?;
                        member_tags.push(child_tag);
                    }
                    _ => {}
                }
            }
        } else if let Some(bg) = backing_group {
            let servers = group_servers(bg, self.all_profiles);
            for (sref, pnode) in servers.all {
                let base_tag = if upstream_detour.is_none() {
                    node_tag(&pnode)
                } else {
                    format!("gm-{}-{}", node.id, pnode.id)
                };
                let t = self.emit_node_outbound_with_detour(&pnode, base_tag, upstream_detour);
                fp_to_tag.insert(sref.fingerprint, t.clone());
                member_tags.push(t);
            }
        }

        if member_tags.is_empty() {
            return Err(format!("Group '{name}' has no servers."));
        }

        let preferred_group_tag = match (group_id, upstream_detour) {
            (Some(gid), None) => group_tag(gid),
            _ => format!("group-node-{}", node.id),
        };
        let tag = self.unique_tag(&preferred_group_tag);

        let chosen_tag = effective_fp
            .and_then(|fp| fp_to_tag.get(fp).cloned())
            .or_else(|| {
                let group = backing_group?;
                let servers = group_servers(group, self.all_profiles);
                let selected = group_chosen_node(group, &servers.all)?;
                fp_to_tag.get(&node_fingerprint(&selected)).cloned()
            });
        self.outbounds.push(group_outbound(
            &tag,
            member_tags,
            chosen_tag.as_deref(),
            effective_kind,
            self.settings,
            self.test_url,
        ));

        Ok(tag)
    }
}

fn resolve_leading_dns<'a>(
    graph: &'a RoutingGraph,
    node_map: &HashMap<&'a str, &'a GraphNode>,
    start_node: &'a GraphNode,
    settings: &mut AppSettings,
) -> Result<&'a GraphNode, String> {
    let mut cur = start_node;
    let mut seen = HashSet::new();
    while let GraphNodeData::Dns {
        label,
        remote_dns,
        direct_dns,
        fake_ip,
    } = &cur.data
    {
        if !seen.insert(cur.id.clone()) {
            return Err("Cycle detected in DNS blocks.".to_string());
        }
        if let Some(r) = remote_dns
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            settings.remote_dns = r.to_string();
        }
        if let Some(d) = direct_dns
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            settings.direct_dns = d.to_string();
        }
        if *fake_ip {
            settings.fake_ip = true;
        }
        let out_edge = outgoing_traffic_edge(graph, &cur.id, "out").ok_or_else(|| {
            format!(
                "DNS '{}' has no connected output.",
                label.as_deref().unwrap_or("DNS")
            )
        })?;
        cur = node_map
            .get(out_edge.target.as_str())
            .copied()
            .ok_or_else(|| "DNS block connects to a missing block.".to_string())?;
    }
    Ok(cur)
}

pub fn compile_graph_to_singbox(
    graph: &RoutingGraph,
    setup: &Setup,
    all_profiles: &[Profile],
    groups: &[ProxyGroup],
    settings: &AppSettings,
) -> Result<Option<(Value, HashSet<String>)>, String> {
    if setup.default {
        return Ok(None);
    }
    let Some(setup_node) = find_setup_node(graph, &setup.id) else {
        return Ok(None);
    };
    let Some(first_edge) = outgoing_traffic_edge(graph, &setup_node.id, "out") else {
        return Ok(None);
    };

    let reachable = collect_reachable_from(graph, &setup_node.id);
    let diagnostics = validate_graph(
        graph,
        std::slice::from_ref(setup),
        all_profiles,
        groups,
        settings,
    );
    for diag in diagnostics {
        if diag.severity == "error" {
            let hits_node = diag
                .node_id
                .as_ref()
                .map(|id| reachable.contains(id))
                .unwrap_or(false);
            let hits_edge = diag
                .edge_id
                .as_ref()
                .and_then(|eid| graph.edges.iter().find(|e| &e.id == eid))
                .map(|e| reachable.contains(&e.source) || reachable.contains(&e.target))
                .unwrap_or(false);
            if hits_node || hits_edge {
                return Err(diag.message);
            }
        }
    }

    let test_url = if settings.connection_test_url.trim().is_empty() {
        "http://www.gstatic.com/generate_204"
    } else {
        settings.connection_test_url.trim()
    };

    let node_map: HashMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let first_target = node_map
        .get(first_edge.target.as_str())
        .copied()
        .ok_or_else(|| "Setup connects to a missing block.".to_string())?;
    let mut effective_settings = settings.clone();
    let target_node = resolve_leading_dns(graph, &node_map, first_target, &mut effective_settings)?;
    let settings = &effective_settings;

    let mut compiler = SingboxCompiler {
        graph,
        node_map,
        all_profiles,
        groups,
        settings,
        test_url,
        outbounds: Vec::new(),
        endpoints: Vec::new(),
        emitted: HashMap::new(),
        visiting: HashSet::new(),
        used_tags: HashSet::from(["direct".to_string()]),
        configured_nodes: HashSet::new(),
        counter: 0,
    };

    let mut route_rules = vec![
        json!({ "action": "sniff" }),
        json!({ "protocol": "dns", "action": "hijack-dns" }),
    ];

    let route_final = match &target_node.data {
        GraphNodeData::Block { .. } => {
            route_rules.clear();
            "block".to_string()
        }
        GraphNodeData::Router {
            region_preset,
            bypass_lan,
            rules,
            branches,
            ..
        } => {
            let direct_tag =
                if let Some(de) = outgoing_traffic_edge(graph, &target_node.id, "direct") {
                    compiler.compile_hop(&de.target, None)?
                } else {
                    "direct".to_string()
                };

            let default_tag =
                if let Some(def) = outgoing_traffic_edge(graph, &target_node.id, "default") {
                    compiler.compile_hop(&def.target, None)?
                } else {
                    "direct".to_string()
                };

            let mut branch_tags: HashMap<String, String> = HashMap::new();
            for branch in branches {
                let handle = format!("branch:{}", branch.id);
                if let Some(be) = outgoing_traffic_edge(graph, &target_node.id, &handle) {
                    let btag = compiler.compile_hop(&be.target, None)?;
                    branch_tags.insert(branch.id.clone(), btag);
                }
            }

            // The rules of the user come before the built-in ones: the
            // tester in the interface reads them in the same order, so the
            // tool and the core agree. The built-in rules are collected and
            // added at the end.
            let mut builtin_rules = Vec::new();

            if *bypass_lan && *region_preset != RegionPreset::Global {
                builtin_rules.push(json!({
                    "ip_is_private": true,
                    "outbound": direct_tag
                }));
            }

            match region_preset {
                RegionPreset::Iran => {
                    builtin_rules.push(json!({ "domain_suffix": [".ir"], "outbound": direct_tag }))
                }
                RegionPreset::China => {
                    builtin_rules.push(json!({ "domain_suffix": [".cn"], "outbound": direct_tag }))
                }
                RegionPreset::Russia => builtin_rules.push(
                    json!({ "domain_suffix": [".ru", ".su", ".xn--p1ai"], "outbound": direct_tag }),
                ),
                RegionPreset::Global | RegionPreset::BypassLan => {}
            }

            for rule in rules
                .iter()
                .filter(|r| r.enabled && !r.value.trim().is_empty())
            {
                let val = rule.value.trim();
                let mut obj = match rule.match_type {
                    RuleMatchType::Domain => json!({ "domain": [val] }),
                    RuleMatchType::DomainSuffix => json!({ "domain_suffix": [val] }),
                    RuleMatchType::DomainKeyword => json!({ "domain_keyword": [val] }),
                    RuleMatchType::IpCidr => {
                        if crate::config_gen::is_valid_ip_cidr(val) {
                            json!({ "ip_cidr": [val] })
                        } else {
                            continue;
                        }
                    }
                    RuleMatchType::Port => {
                        if let Ok(port) = val.parse::<u16>() {
                            json!({ "port": [port] })
                        } else {
                            continue;
                        }
                    }
                    RuleMatchType::ProcessName => json!({ "process_name": [val] }),
                    RuleMatchType::ProcessPath => json!({ "process_path": [val] }),
                };
                match rule.target.as_str() {
                    "block" => obj["action"] = json!("reject"),
                    "direct" if direct_tag == "block" => obj["action"] = json!("reject"),
                    "direct" => obj["outbound"] = json!(direct_tag),
                    "proxy" if default_tag == "block" => obj["action"] = json!("reject"),
                    "proxy" => obj["outbound"] = json!(default_tag),
                    branch_id => {
                        let out_tag = branch_tags
                            .get(branch_id)
                            .cloned()
                            .unwrap_or_else(|| default_tag.clone());
                        if out_tag == "block" {
                            obj["action"] = json!("reject");
                        } else {
                            obj["outbound"] = json!(out_tag);
                        }
                    }
                }
                route_rules.push(obj);
            }

            // The built-in rules come after the rules of the user.
            route_rules.extend(builtin_rules);

            default_tag
        }
        _ => {
            if settings.bypass_lan && settings.region_preset != RegionPreset::Global {
                route_rules.push(json!({ "ip_is_private": true, "outbound": "direct" }));
            }
            compiler.compile_hop(&target_node.id, None)?
        }
    };

    let route_final = if route_final == "block" {
        route_rules.push(json!({ "action": "reject" }));
        "direct".to_string()
    } else {
        route_final
    };
    compiler
        .outbounds
        .push(json!({ "type": "direct", "tag": "direct" }));

    let (listen_addr, mixed_port, http_port) = match &setup_node.data {
        GraphNodeData::Setup {
            listen_host,
            mixed_port,
            http_port,
            ..
        } => {
            let host = graph_listen_addr(settings, listen_host.as_deref(), setup);
            (
                host,
                mixed_port.unwrap_or(setup.mixed_port),
                http_port.unwrap_or(setup.http_port),
            )
        }
        _ => ("127.0.0.1".to_string(), setup.mixed_port, setup.http_port),
    };

    let mut inbounds = vec![json!({
        "type": "mixed",
        "tag": "mixed-in",
        "listen": listen_addr,
        "listen_port": mixed_port
    })];
    if http_port != mixed_port {
        inbounds.push(json!({
            "type": "http",
            "tag": "http-in",
            "listen": listen_addr,
            "listen_port": http_port
        }));
    }

    if settings.proxy_mode == ProxyMode::Tun {
        let addresses = match settings.ipv6_mode {
            Ipv6Mode::Disable => json!(["172.19.0.1/30"]),
            _ => json!(["172.19.0.1/30", "fdfe:dcba:9876::1/126"]),
        };
        inbounds.push(json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": "lumina0",
            "address": addresses,
            "mtu": settings.tun_mtu.clamp(1280, 65535),
            "auto_route": true,
            "strict_route": settings.strict_route,
            "stack": tun_stack_str(&settings.tun_stack)
        }));
    }

    let dns_detour = if route_final == "direct" {
        None
    } else {
        Some(route_final.as_str())
    };
    let remote_dns_obj = build_dns_server("remote-dns", &settings.remote_dns, dns_detour);
    let direct_dns_obj = build_dns_server("direct-dns", &settings.direct_dns, None);
    let mut dns_servers = vec![remote_dns_obj, direct_dns_obj.clone()];
    if direct_dns_obj.get("domain_resolver").is_some() {
        dns_servers.push(json!({
            "type": "local",
            "tag": "local-dns"
        }));
    }

    let dns_config = json!({
        "servers": dns_servers,
        "final": "remote-dns",
        "strategy": ipv6_strategy_str(&settings.ipv6_mode),
        "independent_cache": settings.independent_dns_cache
    });

    let mut cfg = json!({
        "log": {
            "level": core_log_level_str(&settings.core_log_level),
            "timestamp": true
        },
        "dns": dns_config,
        "inbounds": inbounds,
        "outbounds": compiler.outbounds,
        "route": {
            "rules": route_rules,
            "auto_detect_interface": true,
            "default_domain_resolver": "direct-dns",
            "final": route_final
        },
        "experimental": {
            "clash_api": {
                "external_controller": format!("127.0.0.1:{}", setup.clash_api_port)
            }
        }
    });

    if !compiler.endpoints.is_empty() {
        cfg["endpoints"] = json!(compiler.endpoints);
    }

    Ok(Some((cfg, compiler.configured_nodes)))
}

// ---------------------------------------------------------------------------
// Best-Effort Xray Graph Compiler
// ---------------------------------------------------------------------------

struct XrayCompiler<'a> {
    graph: &'a RoutingGraph,
    node_map: HashMap<&'a str, &'a GraphNode>,
    all_profiles: &'a [Profile],
    groups: &'a [ProxyGroup],
    settings: &'a AppSettings,
    outbounds: Vec<Value>,
    balancers: Vec<Value>,
    chain_rules: Vec<Value>,
    balancer_tags: HashSet<String>,
    needs_observatory: bool,
    observatory_selectors: Vec<String>,
    visiting: HashSet<String>,
    dns_hosts: std::collections::BTreeMap<String, String>,
    used_tags: HashSet<String>,
    configured_nodes: HashSet<String>,
    counter: usize,
}

impl<'a> XrayCompiler<'a> {
    fn unique_tag(&mut self, preferred: &str) -> String {
        if self.used_tags.insert(preferred.to_string()) {
            return preferred.to_string();
        }
        loop {
            self.counter += 1;
            let candidate = format!("{preferred}-{}", self.counter);
            if self.used_tags.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    // A Group can select complete paths through a suffix made solely of
    // fixed hops. Stop at another selector or branching node: duplicating
    // those would multiply candidates and break independent recovery.
    fn fixed_suffix(&self, start: &str) -> bool {
        let mut current = start;
        let mut seen = HashSet::new();
        loop {
            if !seen.insert(current) {
                return false;
            }
            let Some(node) = self.node_map.get(current) else {
                return false;
            };
            if !matches!(
                node.data,
                GraphNodeData::Server { .. } | GraphNodeData::Warp { .. }
            ) {
                return false;
            }
            match outgoing_traffic_edge(self.graph, current, "next") {
                Some(edge) => current = &edge.target,
                None => return true,
            }
        }
    }

    fn xray_group_candidates(
        &self,
        group_node: &GraphNode,
        visited: &mut HashSet<String>,
    ) -> Result<Vec<ProxyNode>, String> {
        if !visited.insert(group_node.id.clone()) {
            return Err("Group membership cycle detected.".to_string());
        }
        if let GraphNodeData::Group {
            group_id,
            name,
            active_fingerprint,
            ..
        } = &group_node.data
        {
            let backing = group_id
                .as_ref()
                .and_then(|gid| self.groups.iter().find(|g| &g.id == gid));
            let fp_hint = backing
                .and_then(|g| g.active_fingerprint.as_deref())
                .or(active_fingerprint.as_deref());

            let mut candidates: Vec<ProxyNode> = Vec::new();
            for edge in member_edges_for(self.graph, &group_node.id) {
                if let Some(src) = self.node_map.get(edge.source.as_str()) {
                    match &src.data {
                        GraphNodeData::Subscription { profile_id, .. } => {
                            if let Some(p) = self.all_profiles.iter().find(|p| &p.id == profile_id)
                            {
                                candidates.extend(p.nodes.iter().cloned());
                            }
                        }
                        GraphNodeData::Server {
                            profile_id,
                            fingerprint,
                            ..
                        } => {
                            if let Some(n) =
                                resolve_server_node(self.all_profiles, profile_id, fingerprint)
                            {
                                candidates.push(n.clone());
                            }
                        }
                        GraphNodeData::Group { .. } => {
                            let mut path = visited.clone();
                            candidates.extend(
                                self.xray_group_candidates(src, &mut path)?
                                    .into_iter()
                                    .take(1),
                            );
                        }
                        _ => {}
                    }
                }
            }
            if candidates.is_empty() {
                if let Some(bg) = backing {
                    candidates = group_servers(bg, self.all_profiles)
                        .all
                        .into_iter()
                        .map(|(_, n)| n)
                        .collect();
                }
            }
            if candidates.is_empty() {
                return Err(format!("Group '{name}' has no servers."));
            }
            let mut ids = HashSet::new();
            candidates.retain(|node| ids.insert(node.id.clone()));
            if let Some(fp) = fp_hint {
                if let Some(index) = candidates
                    .iter()
                    .position(|node| node_fingerprint(node) == fp)
                {
                    if !is_xray_supported(&candidates[index]) {
                        return Err(format!(
                            "Preferred server '{}' is incompatible with Xray.",
                            candidates[index].name
                        ));
                    }
                    candidates[..=index].rotate_right(1);
                }
            }
            candidates.retain(is_xray_supported);
            if candidates.is_empty() {
                return Err(format!("Group '{name}' has no Xray-compatible servers."));
            }
            Ok(candidates)
        } else {
            Err("Expected Group node.".to_string())
        }
    }

    fn compile_hop(&mut self, node_id: &str, dialer_proxy: Option<&str>) -> Result<String, String> {
        if !self.visiting.insert(node_id.to_string()) {
            return Err("Cycle detected while compiling Xray routing graph.".to_string());
        }
        let res = self.compile_hop_inner(node_id, dialer_proxy);
        self.visiting.remove(node_id);
        res
    }

    fn compile_hop_inner(
        &mut self,
        node_id: &str,
        dialer_proxy: Option<&str>,
    ) -> Result<String, String> {
        let node = (*self
            .node_map
            .get(node_id)
            .ok_or_else(|| format!("Missing graph node '{node_id}'."))?)
        .clone();
        let mut is_balancer = false;
        let tag = match &node.data {
            GraphNodeData::Server {
                profile_id,
                fingerprint,
                ..
            } => {
                let pnode = resolve_server_node(self.all_profiles, profile_id, fingerprint)
                    .ok_or_else(|| "Server block references a missing server.".to_string())?;
                if !is_xray_supported(pnode) {
                    return Err(format!(
                        "Node '{}' uses {:?}, which is not supported by Xray core.",
                        pnode.name, pnode.protocol
                    ));
                }
                let t = self.unique_tag(&format!("x-{}", node.id));
                let ob = build_xray_node_outbound(
                    &t,
                    pnode,
                    self.settings,
                    dialer_proxy,
                    &mut self.dns_hosts,
                )?;
                self.configured_nodes.insert(pnode.id.clone());
                self.outbounds.push(ob);
                t
            }
            GraphNodeData::Subscription { .. } => {
                return Err(
                    "Profile blocks cannot carry traffic directly. Connect its Pool socket into a Group block."
                        .to_string(),
                );
            }
            GraphNodeData::Group {
                group_id,
                group_kind,
                ..
            } => {
                let candidates = self.xray_group_candidates(&node, &mut HashSet::new())?;
                let kind = group_id
                    .as_ref()
                    .and_then(|id| self.groups.iter().find(|group| group.id == *id))
                    .map(|group| &group.kind)
                    .unwrap_or(group_kind);
                let as_balancer_member = self.graph.edges.iter().any(|edge| {
                    edge.kind == GraphEdgeKind::Traffic
                        && edge.target == node.id
                        && self
                            .node_map
                            .get(edge.source.as_str())
                            .is_some_and(|source| {
                                matches!(source.data, GraphNodeData::Balancer { .. })
                            })
                });
                let next = outgoing_traffic_edge(self.graph, node_id, "next")
                    .map(|edge| edge.target.clone());
                let has_fixed_suffix = next
                    .as_deref()
                    .is_some_and(|target| self.fixed_suffix(target));
                let selectable = !as_balancer_member && candidates.len() > 1;
                if selectable {
                    let balancer = self.unique_tag(&format!("xgroup-{}", node.id));
                    let prefix = format!("{balancer}-member-");
                    let fixed = *kind == GroupKind::Select;
                    let selected_id = candidates[0].id.clone();
                    let mut ordered = candidates.clone();
                    if fixed || has_fixed_suffix {
                        ordered.sort_by(|a, b| a.id.cmp(&b.id));
                    }
                    let mut selected_tag = None;
                    for candidate in &ordered {
                        // A length prefix makes fixed member tags prefix-free,
                        // as Xray treats every selector as a prefix.
                        let name = if fixed {
                            format!("{prefix}{:08x}-{}", candidate.id.len(), candidate.id)
                        } else {
                            format!("{prefix}{}", candidate.id)
                        };
                        let tag = self.unique_tag(&name);
                        if candidate.id == selected_id {
                            selected_tag = Some(tag.clone());
                        }
                        if has_fixed_suffix {
                            // Each published member is the exit of a complete
                            // chain. Its probe traverses every fixed downstream
                            // hop and the candidate entry, never a direct path.
                            let next = next.as_deref().expect("fixed suffix implies next");
                            let entry =
                                self.unique_tag(&format!("xhop-{}-{}", node.id, candidate.id));
                            self.outbounds.push(build_xray_node_outbound(
                                &entry,
                                candidate,
                                self.settings,
                                dialer_proxy,
                                &mut self.dns_hosts,
                            )?);
                            let exit = self.compile_hop(next, Some(&entry))?;
                            let mut path = self
                                .outbounds
                                .iter()
                                .find(|outbound| outbound["tag"] == exit)
                                .cloned()
                                .ok_or("Could not compile the complete Group path.")?;
                            path["tag"] = json!(tag);
                            self.outbounds.push(path);
                        } else {
                            self.outbounds.push(build_xray_node_outbound(
                                &tag,
                                candidate,
                                self.settings,
                                dialer_proxy,
                                &mut self.dns_hosts,
                            )?);
                        }
                        self.configured_nodes.insert(candidate.id.clone());
                    }
                    if fixed {
                        let selected = selected_tag.expect("selectable groups have members");
                        // Xray selectors are prefixes. Do not allow a fixed
                        // selection to silently include another outbound.
                        let matching = self
                            .outbounds
                            .iter()
                            .filter(|out| {
                                out["tag"]
                                    .as_str()
                                    .is_some_and(|tag| tag.starts_with(&selected))
                            })
                            .count();
                        if matching != 1 {
                            return Err("Fixed Group member tags are ambiguous in Xray.".into());
                        }
                        self.balancers.push(json!({
                            "tag": balancer, "selector": [selected], "fallbackTag": "block",
                            "strategy": { "type": "random" }
                        }));
                    } else {
                        self.needs_observatory = true;
                        self.observatory_selectors.push(prefix.clone());
                        self.balancers.push(json!({
                            "tag": balancer, "selector": [prefix], "fallbackTag": "block",
                            "strategy": { "type": "leastPing" }
                        }));
                    }
                    self.balancer_tags.insert(balancer.clone());
                    if let Some(next_target) = next {
                        if has_fixed_suffix {
                            return Ok(balancer);
                        }
                        // Chained before another Group or Balancer: bridge via
                        // a loopback inbound so downstream hops dial through
                        // this Group's live balancer selection.
                        let loop_tag = self.unique_tag(&format!("xloop-{}", node.id));
                        let chain_inbound = self.unique_tag(&format!("xchain-{}", node.id));
                        self.outbounds.push(json!({
                            "tag": loop_tag,
                            "protocol": "loopback",
                            "settings": { "inboundTag": chain_inbound }
                        }));
                        self.chain_rules.push(json!({
                            "type": "field",
                            "inboundTag": [chain_inbound],
                            "balancerTag": balancer
                        }));
                        return self.compile_hop(&next_target, Some(&loop_tag));
                    }
                    is_balancer = true;
                    balancer
                } else {
                    let candidate = &candidates[0];
                    let tag = self.unique_tag(&format!("x-{}", node.id));
                    self.outbounds.push(build_xray_node_outbound(
                        &tag,
                        candidate,
                        self.settings,
                        dialer_proxy,
                        &mut self.dns_hosts,
                    )?);
                    self.configured_nodes.insert(candidate.id.clone());
                    tag
                }
            }
            GraphNodeData::Warp { .. } => {
                let base_warp =
                    self.settings.warp_config.as_ref().ok_or_else(|| {
                        "WARP block requires a registered WARP account.".to_string()
                    })?;
                let warp = apply_warp_overrides(base_warp, &node.data);
                let t = self.unique_tag(&format!("x-warp-{}", node.id));
                self.outbounds
                    .push(build_xray_warp_outbound(&t, &warp, dialer_proxy));
                t
            }
            GraphNodeData::Balancer {
                label, strategy, ..
            } => {
                let bal_node_id = node.id.clone();
                let strat = *strategy;
                let out_edges = outgoing_traffic_edges(self.graph, &bal_node_id, "out");
                if out_edges.is_empty() {
                    return Err(format!(
                        "Balancer '{}' has no connected outputs.",
                        label.as_deref().unwrap_or("Balancer")
                    ));
                }
                let target_ids: Vec<String> =
                    out_edges.into_iter().map(|e| e.target.clone()).collect();
                let mut target_tags = Vec::with_capacity(target_ids.len());
                for tid in target_ids {
                    target_tags.push(self.compile_hop(&tid, dialer_proxy)?);
                }
                let bal_tag = self.unique_tag(&format!("xbal-{bal_node_id}"));
                let strat_type = match strat {
                    BalancerStrategy::RoundRobin => "roundRobin",
                    BalancerStrategy::LeastPing | BalancerStrategy::Fallback => "leastPing",
                    BalancerStrategy::LeastLoad => "leastLoad",
                    BalancerStrategy::Random => "random",
                };
                if matches!(
                    strat,
                    BalancerStrategy::LeastPing
                        | BalancerStrategy::Fallback
                        | BalancerStrategy::LeastLoad
                ) {
                    self.needs_observatory = true;
                    self.observatory_selectors
                        .extend(target_tags.iter().cloned());
                }
                self.balancers.push(json!({
                    "tag": bal_tag,
                    "selector": target_tags,
                    "fallbackTag": "block",
                    "strategy": { "type": strat_type }
                }));
                self.balancer_tags.insert(bal_tag.clone());
                is_balancer = true;
                bal_tag
            }
            GraphNodeData::Block { .. } => "block".to_string(),
            GraphNodeData::Dns { label, .. } => {
                let out_edge =
                    outgoing_traffic_edge(self.graph, &node.id, "out").ok_or_else(|| {
                        format!(
                            "DNS '{}' has no connected output.",
                            label.as_deref().unwrap_or("DNS")
                        )
                    })?;
                return self.compile_hop(&out_edge.target, dialer_proxy);
            }
            _ => return Err("Unsupported block in Xray chain.".to_string()),
        };

        if let Some(next_edge) = outgoing_traffic_edge(self.graph, node_id, "next") {
            if is_balancer {
                return Err(
                    "Xray does not support chaining another hop after a Balancer.".to_string(),
                );
            }
            return self.compile_hop(&next_edge.target, Some(&tag));
        }
        Ok(tag)
    }
}

pub fn compile_graph_to_xray(
    graph: &RoutingGraph,
    setup: &Setup,
    all_profiles: &[Profile],
    groups: &[ProxyGroup],
    settings: &AppSettings,
) -> Result<Option<(Value, HashSet<String>)>, String> {
    if setup.default {
        return Ok(None);
    }
    let Some(setup_node) = find_setup_node(graph, &setup.id) else {
        return Ok(None);
    };
    let Some(first_edge) = outgoing_traffic_edge(graph, &setup_node.id, "out") else {
        return Ok(None);
    };

    let reachable = collect_reachable_from(graph, &setup_node.id);
    let diagnostics = validate_graph(
        graph,
        std::slice::from_ref(setup),
        all_profiles,
        groups,
        settings,
    );
    for diag in diagnostics {
        if diag.severity == "error" {
            let hits_node = diag
                .node_id
                .as_ref()
                .map(|id| reachable.contains(id))
                .unwrap_or(false);
            let hits_edge = diag
                .edge_id
                .as_ref()
                .and_then(|eid| graph.edges.iter().find(|e| &e.id == eid))
                .map(|e| reachable.contains(&e.source) || reachable.contains(&e.target))
                .unwrap_or(false);
            if hits_node || hits_edge {
                return Err(diag.message);
            }
        }
    }

    let node_map: HashMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let first_target = node_map
        .get(first_edge.target.as_str())
        .copied()
        .ok_or_else(|| "Setup connects to a missing block.".to_string())?;
    let mut effective_settings = settings.clone();
    let target_node = resolve_leading_dns(graph, &node_map, first_target, &mut effective_settings)?;
    let settings = &effective_settings;
    let mut used_tags =
        HashSet::from(["direct".to_string(), "block".to_string(), "api".to_string()]);
    if settings.tls_fragment {
        used_tags.insert("fragment".to_string());
    }
    let mut compiler = XrayCompiler {
        graph,
        node_map,
        all_profiles,
        groups,
        settings,
        outbounds: Vec::new(),
        balancers: Vec::new(),
        chain_rules: Vec::new(),
        balancer_tags: HashSet::new(),
        needs_observatory: false,
        observatory_selectors: Vec::new(),
        visiting: HashSet::new(),
        dns_hosts: std::collections::BTreeMap::new(),
        used_tags,
        configured_nodes: HashSet::new(),
        counter: 0,
    };
    let initial_dialer = if settings.tls_fragment {
        Some("fragment")
    } else {
        None
    };

    let mut route_rules = vec![json!({
        "type": "field",
        "inboundTag": ["api"],
        "outboundTag": "api"
    })];

    let set_xray_target = |rule_obj: &mut Value, target: &str, balancers: &HashSet<String>| {
        if balancers.contains(target) {
            rule_obj["balancerTag"] = json!(target);
        } else {
            rule_obj["outboundTag"] = json!(target);
        }
    };

    let final_tag = match &target_node.data {
        GraphNodeData::Router {
            region_preset,
            bypass_lan,
            rules,
            branches,
            ..
        } => {
            let direct_tag =
                if let Some(de) = outgoing_traffic_edge(graph, &target_node.id, "direct") {
                    compiler.compile_hop(&de.target, None)?
                } else {
                    "direct".to_string()
                };
            let default_tag =
                if let Some(def) = outgoing_traffic_edge(graph, &target_node.id, "default") {
                    compiler.compile_hop(&def.target, initial_dialer)?
                } else {
                    "direct".to_string()
                };

            let mut branch_tags: HashMap<String, String> = HashMap::new();
            for branch in branches {
                let handle = format!("branch:{}", branch.id);
                if let Some(be) = outgoing_traffic_edge(graph, &target_node.id, &handle) {
                    let btag = compiler.compile_hop(&be.target, initial_dialer)?;
                    branch_tags.insert(branch.id.clone(), btag);
                }
            }

            // The rules of the user come before the built-in ones: the
            // tester in the interface reads them in the same order, so the
            // tool and the core agree. The built-in rules are collected and
            // added at the end.
            let mut builtin_rules = Vec::new();

            if *bypass_lan && *region_preset != RegionPreset::Global {
                let mut r = json!({
                    "type": "field",
                    "ip": [
                        "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16",
                        "127.0.0.0/8", "::1/128", "fc00::/7", "fe80::/10"
                    ],
                });
                set_xray_target(&mut r, &direct_tag, &compiler.balancer_tags);
                builtin_rules.push(r);
            }
            match region_preset {
                RegionPreset::Iran => {
                    let mut r = json!({ "type": "field", "domain": ["domain:ir"] });
                    set_xray_target(&mut r, &direct_tag, &compiler.balancer_tags);
                    builtin_rules.push(r);
                }
                RegionPreset::China => {
                    let mut r = json!({ "type": "field", "domain": ["domain:cn"] });
                    set_xray_target(&mut r, &direct_tag, &compiler.balancer_tags);
                    builtin_rules.push(r);
                }
                RegionPreset::Russia => {
                    let mut r = json!({
                        "type": "field",
                        "domain": ["domain:ru", "domain:su", "domain:xn--p1ai"],
                    });
                    set_xray_target(&mut r, &direct_tag, &compiler.balancer_tags);
                    builtin_rules.push(r);
                }
                RegionPreset::Global | RegionPreset::BypassLan => {}
            }

            for rule in rules
                .iter()
                .filter(|r| r.enabled && !r.value.trim().is_empty())
            {
                let val = rule.value.trim();
                let target = match rule.target.as_str() {
                    "block" => "block",
                    "direct" => direct_tag.as_str(),
                    "proxy" => default_tag.as_str(),
                    branch_id => branch_tags
                        .get(branch_id)
                        .map(|s| s.as_str())
                        .unwrap_or(default_tag.as_str()),
                };
                let mut obj = match rule.match_type {
                    RuleMatchType::Domain => json!({
                        "type": "field", "domain": [format!("full:{val}")]
                    }),
                    RuleMatchType::DomainSuffix => json!({
                        "type": "field", "domain": [format!("domain:{val}")]
                    }),
                    RuleMatchType::DomainKeyword => json!({
                        "type": "field", "domain": [val]
                    }),
                    RuleMatchType::IpCidr => {
                        if crate::config_gen::is_valid_ip_cidr(val) {
                            json!({ "type": "field", "ip": [val] })
                        } else {
                            continue;
                        }
                    }
                    RuleMatchType::Port => {
                        if let Ok(port) = val.parse::<u16>() {
                            json!({ "type": "field", "port": port.to_string() })
                        } else {
                            continue;
                        }
                    }
                    RuleMatchType::ProcessName | RuleMatchType::ProcessPath => {
                        continue;
                    }
                };
                set_xray_target(&mut obj, target, &compiler.balancer_tags);
                route_rules.push(obj);
            }

            // The built-in rules come after the rules of the user.
            route_rules.extend(builtin_rules);

            default_tag
        }
        _ => compiler.compile_hop(&target_node.id, initial_dialer)?,
    };

    if !compiler.chain_rules.is_empty() {
        route_rules.splice(1..1, compiler.chain_rules);
    }

    let mut fallback_rule = json!({
        "type": "field",
        "network": "tcp,udp"
    });
    if compiler.balancer_tags.contains(&final_tag) {
        fallback_rule["balancerTag"] = json!(final_tag);
    } else {
        fallback_rule["outboundTag"] = json!(final_tag);
    }
    route_rules.push(fallback_rule);

    // Ensure final outbound is first in Xray outbounds list
    if let Some(pos) = compiler
        .outbounds
        .iter()
        .position(|o| o["tag"] == final_tag)
    {
        let ob = compiler.outbounds.remove(pos);
        compiler.outbounds.insert(0, ob);
    }

    compiler
        .outbounds
        .push(json!({ "tag": "direct", "protocol": "freedom", "settings": {} }));
    let block = json!({ "tag": "block", "protocol": "blackhole", "settings": {} });
    if compiler.balancer_tags.contains(&final_tag) {
        compiler.outbounds.insert(0, block);
    } else {
        compiler.outbounds.push(block);
    }
    compiler
        .outbounds
        .push(json!({ "tag": "api", "protocol": "freedom", "settings": {} }));
    if settings.tls_fragment {
        compiler.outbounds.push(json!({
            "tag": "fragment",
            "protocol": "freedom",
            "settings": {
                "fragment": {
                    "packets": "tlshello",
                    "length": if settings.tls_fragment_length.trim().is_empty() {
                        "10-30"
                    } else {
                        settings.tls_fragment_length.trim()
                    },
                    "interval": if settings.tls_fragment_interval.trim().is_empty() {
                        "10-20"
                    } else {
                        settings.tls_fragment_interval.trim()
                    }
                }
            }
        }));
    }

    let (listen_addr, mixed_port, http_port) = match &setup_node.data {
        GraphNodeData::Setup {
            listen_host,
            mixed_port,
            http_port,
            ..
        } => {
            let host = graph_listen_addr(settings, listen_host.as_deref(), setup);
            (
                host,
                mixed_port.unwrap_or(setup.mixed_port),
                http_port.unwrap_or(setup.http_port),
            )
        }
        _ => ("127.0.0.1".to_string(), setup.mixed_port, setup.http_port),
    };

    let mut inbounds = vec![json!({
        "tag": "api",
        "listen": "127.0.0.1",
        "port": settings.clash_api_port,
        "protocol": "dokodemo-door",
        "settings": { "address": "127.0.0.1" }
    })];
    if mixed_port == http_port {
        inbounds.push(json!({
            "tag": "mixed-in",
            "listen": listen_addr,
            "port": mixed_port,
            "protocol": "mixed",
            "settings": { "auth": "noauth", "udp": true },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"] }
        }));
    } else {
        inbounds.push(json!({
            "tag": "socks-in",
            "listen": listen_addr,
            "port": mixed_port,
            "protocol": "socks",
            "settings": { "auth": "noauth", "udp": true },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"] }
        }));
        inbounds.push(json!({
            "tag": "http-in",
            "listen": listen_addr,
            "port": http_port,
            "protocol": "http",
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"] }
        }));
    }

    if settings.proxy_mode == ProxyMode::Tun {
        inbounds.push(json!({
            "tag": "tun-in",
            "protocol": "tun",
            "settings": {
                "name": "lumina0",
                "MTU": settings.tun_mtu.clamp(1280, 65535)
            },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"] }
        }));
    }

    let domain_strategy = if settings.resolve_destination {
        "IPOnDemand"
    } else {
        "IPIfNonMatch"
    };
    let mut dns_obj = json!({
        "queryStrategy": xray_dns_query_strategy(&settings.ipv6_mode),
        "servers": [
            format_xray_dns_server(&settings.remote_dns, false),
            format_xray_dns_server(&settings.direct_dns, true)
        ]
    });
    if !compiler.dns_hosts.is_empty() {
        dns_obj["hosts"] = json!(compiler.dns_hosts);
    }

    let has_fixed_balancer = compiler.balancers.iter().any(|balancer| {
        balancer["tag"]
            .as_str()
            .is_some_and(|tag| tag.starts_with("xgroup-"))
            && balancer["strategy"]["type"] == "random"
    });
    let mut routing_obj = json!({
        "domainStrategy": domain_strategy,
        "rules": route_rules
    });
    if !compiler.balancers.is_empty() {
        routing_obj["balancers"] = json!(compiler.balancers);
    }

    let mut cfg = json!({
        "log": { "loglevel": xray_log_level_str(&settings.core_log_level) },
        "stats": {},
        "api": { "tag": "api", "services": ["StatsService"] },
        "policy": {
            "levels": { "0": { "statsUserUplink": true, "statsUserDownlink": true } },
            "system": {
                "statsInboundUplink": true, "statsInboundDownlink": true,
                "statsOutboundUplink": true, "statsOutboundDownlink": true
            }
        },
        "dns": dns_obj,
        "inbounds": inbounds,
        "outbounds": compiler.outbounds,
        "routing": routing_obj
    });
    if has_fixed_balancer {
        cfg["api"]["services"]
            .as_array_mut()
            .expect("API services")
            .push(json!("RoutingService"));
    }
    if has_fixed_balancer && compiler.observatory_selectors.is_empty() {
        // Xray requires an observatory for a balancer fallback, even with a
        // random strategy. This sentinel matches no outbound and sends no probes.
        compiler
            .observatory_selectors
            .push("lumina-unused-observatory-".to_string());
        compiler.needs_observatory = true;
    }
    if compiler.needs_observatory && !compiler.observatory_selectors.is_empty() {
        cfg["observatory"] = json!({
            "subjectSelector": compiler.observatory_selectors,
            "probeURL": if settings.connection_test_url.trim().is_empty() {
                "http://www.gstatic.com/generate_204".to_string()
            } else {
                settings.connection_test_url.trim().to_string()
            },
            "probeInterval": format!("{}s", settings.url_test_interval_secs.max(30)),
            "enableConcurrency": true
        });
    }

    Ok(Some((cfg, compiler.configured_nodes)))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        ChainConfig, GroupAutoPolicy, ProxyProtocol, TlsSettings, TransportSettings,
    };

    fn make_node(id: &str, name: &str, server: &str, port: u16) -> ProxyNode {
        ProxyNode {
            id: id.into(),
            name: name.into(),
            protocol: ProxyProtocol::Vless,
            server: server.into(),
            port,
            uuid_or_password: "11111111-1111-1111-1111-111111111111".into(),
            method: None,
            flow: None,
            obfs: None,
            obfs_password: None,
            congestion_control: None,
            transport: TransportSettings {
                network: "tcp".into(),
                path: None,
                host: None,
                service_name: None,
            },
            tls: TlsSettings {
                enabled: true,
                server_name: Some(server.into()),
                insecure: false,
                alpn: vec![],
                fingerprint: None,
                reality_public_key: None,
                reality_short_id: None,
            },
            raw_uri: String::new(),
            latency_ms: Some(40),
            speed_mbps: None,
            upload_mbps: None,
            last_error: None,
            country_code: None,
        }
    }

    fn make_profile(id: &str, nodes: Vec<ProxyNode>) -> Profile {
        Profile {
            id: id.into(),
            name: format!("Sub {id}"),
            url: None,
            active_node_id: nodes.first().map(|n| n.id.clone()),
            nodes,
            subscription_info: None,
            last_updated: "2026-01-01T00:00:00Z".into(),
            auto_update_hours: 0,
        }
    }

    fn make_setup(id: &str) -> Setup {
        Setup {
            id: id.into(),
            name: "Default".into(),
            mixed_port: 10808,
            http_port: 10809,
            clash_api_port: 17421,
            listen_host: "127.0.0.1".into(),
            profile_id: None,
            group_id: None,
            rules: vec![],
            region_preset: RegionPreset::BypassLan,
            enabled: true,
            autostart: false,
            default: false,
        }
    }

    fn make_warp() -> WarpConfig {
        WarpConfig {
            private_key: "priv".into(),
            public_key: "pub".into(),
            peer_public_key: "peer".into(),
            address_v4: "172.16.0.2/32".into(),
            address_v6: "2606:4700:110::2/128".into(),
            endpoint_host: "162.159.192.1".into(),
            endpoint_port: 2408,
            reserved: vec![1, 2, 3],
            mtu: 1280,
        }
    }

    #[test]
    fn compiles_3_hop_chain_in_singbox() {
        let n1 = make_node("n1", "Hop1", "h1.example.com", 443);
        let n2 = make_node("n2", "Hop2", "h2.example.com", 443);
        let fp1 = node_fingerprint(&n1);
        let fp2 = node_fingerprint(&n2);
        let profiles = vec![make_profile("p1", vec![n1, n2])];
        let setup = make_setup("s1");
        let settings = AppSettings {
            warp_config: Some(make_warp()),
            ..Default::default()
        };

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "srv1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp1,
                        label: None,
                    },
                },
                GraphNode {
                    id: "srv2".into(),
                    x: 400.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp2,
                        label: None,
                    },
                },
                GraphNode {
                    id: "warp1".into(),
                    x: 600.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Warp {
                        label: None,
                        endpoint_host: None,
                        endpoint_port: None,
                        mtu: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "srv1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "srv1".into(),
                    source_handle: "next".into(),
                    target: "srv2".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e3".into(),
                    source: "srv2".into(),
                    source_handle: "next".into(),
                    target: "warp1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let (cfg, _) = compile_graph_to_singbox(&graph, &setup, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        let obs = cfg["outbounds"].as_array().unwrap();
        let ep = cfg["endpoints"].as_array().unwrap();
        assert!(obs[0].get("detour").is_none());
        assert_eq!(obs[1]["detour"], obs[0]["tag"]);
        assert_eq!(ep[0]["detour"], obs[1]["tag"]);
        assert_eq!(cfg["route"]["final"], ep[0]["tag"]);
    }

    #[test]
    fn compiles_nested_groups() {
        let n1 = make_node("n1", "DE-1", "de1.example.com", 443);
        let n2 = make_node("n2", "US-1", "us1.example.com", 443);
        let profiles = vec![make_profile("p1", vec![n1]), make_profile("p2", vec![n2])];
        let setup = make_setup("s1");
        let settings = AppSettings::default();

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "sub1".into(),
                    x: 0.0,
                    y: 100.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Subscription {
                        profile_id: "p1".into(),
                        selection_mode: SubscriptionSelectionMode::Auto,
                        active_node_id: None,
                    },
                },
                GraphNode {
                    id: "sub2".into(),
                    x: 0.0,
                    y: 200.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Subscription {
                        profile_id: "p2".into(),
                        selection_mode: SubscriptionSelectionMode::Auto,
                        active_node_id: None,
                    },
                },
                GraphNode {
                    id: "g1".into(),
                    x: 200.0,
                    y: 100.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "EU".into(),
                        group_kind: GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                },
                GraphNode {
                    id: "g2".into(),
                    x: 200.0,
                    y: 200.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "US".into(),
                        group_kind: GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                },
                GraphNode {
                    id: "master".into(),
                    x: 400.0,
                    y: 150.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "Master".into(),
                        group_kind: GroupKind::Select,
                        active_fingerprint: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "m1".into(),
                    source: "sub1".into(),
                    source_handle: "pool".into(),
                    target: "g1".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "m2".into(),
                    source: "sub2".into(),
                    source_handle: "pool".into(),
                    target: "g2".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "m3".into(),
                    source: "g1".into(),
                    source_handle: "pool".into(),
                    target: "master".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "m4".into(),
                    source: "g2".into(),
                    source_handle: "pool".into(),
                    target: "master".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "t1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "master".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let (cfg, _) = compile_graph_to_singbox(&graph, &setup, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        let master_tag = cfg["route"]["final"].as_str().unwrap();
        let obs = cfg["outbounds"].as_array().unwrap();
        let master_ob = obs.iter().find(|o| o["tag"] == master_tag).unwrap();
        let children = master_ob["outbounds"].as_array().unwrap();
        assert_eq!(children.len(), 2);
        assert!(children.iter().any(|c| c == "group-node-g1"));
        assert!(children.iter().any(|c| c == "group-node-g2"));
    }

    #[test]
    fn compiles_upstream_and_downstream_hops_around_group() {
        let n1 = make_node("n1", "Main1", "m1.example.com", 443);
        let profiles = vec![make_profile("p1", vec![n1])];
        let setup = make_setup("s1");
        let settings = AppSettings {
            warp_config: Some(make_warp()),
            ..Default::default()
        };

        // Upstream: Setup -> WARP -> Group
        let upstream_graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "warp1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Warp {
                        label: None,
                        endpoint_host: None,
                        endpoint_port: None,
                        mtu: None,
                    },
                },
                GraphNode {
                    id: "sub1".into(),
                    x: 200.0,
                    y: 120.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Subscription {
                        profile_id: "p1".into(),
                        selection_mode: SubscriptionSelectionMode::Auto,
                        active_node_id: None,
                    },
                },
                GraphNode {
                    id: "g1".into(),
                    x: 400.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "Main".into(),
                        group_kind: GroupKind::Select,
                        active_fingerprint: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "m1".into(),
                    source: "sub1".into(),
                    source_handle: "pool".into(),
                    target: "g1".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "t1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "warp1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "t2".into(),
                    source: "warp1".into(),
                    source_handle: "next".into(),
                    target: "g1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let (cfg, _) = compile_graph_to_singbox(&upstream_graph, &setup, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        let member_ob = cfg["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["type"] == "vless")
            .unwrap();
        assert_eq!(member_ob["detour"], "warp-warp1");

        // Downstream: Setup -> Group -> WARP
        let downstream_graph = RoutingGraph {
            version: 1,
            nodes: upstream_graph.nodes.clone(),
            edges: vec![
                GraphEdge {
                    id: "m1".into(),
                    source: "sub1".into(),
                    source_handle: "pool".into(),
                    target: "g1".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "t1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "g1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "t2".into(),
                    source: "g1".into(),
                    source_handle: "next".into(),
                    target: "warp1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let (cfg2, _) =
            compile_graph_to_singbox(&downstream_graph, &setup, &profiles, &[], &settings)
                .unwrap()
                .unwrap();
        assert_eq!(cfg2["endpoints"][0]["detour"], "group-node-g1");
        assert_eq!(cfg2["route"]["final"], "warp-warp1");
    }

    #[test]
    fn compiles_router_split_branches() {
        let n_us = make_node("us", "US", "us.example.com", 443);
        let n_eu = make_node("eu", "EU", "eu.example.com", 443);
        let fp_us = node_fingerprint(&n_us);
        let fp_eu = node_fingerprint(&n_eu);
        let profiles = vec![make_profile("p1", vec![n_us, n_eu])];
        let setup = make_setup("s1");
        let settings = AppSettings {
            warp_config: Some(make_warp()),
            ..Default::default()
        };

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "router1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Router {
                        label: None,
                        region_preset: RegionPreset::BypassLan,
                        bypass_lan: true,
                        branches: vec![GraphBranch {
                            id: "ai".into(),
                            label: "AI".into(),
                        }],
                        rules: vec![
                            GraphRouteRule {
                                id: "r1".into(),
                                enabled: true,
                                match_type: RuleMatchType::DomainSuffix,
                                value: "openai.com".into(),
                                target: "ai".into(),
                                note: None,
                            },
                            GraphRouteRule {
                                id: "r2".into(),
                                enabled: true,
                                match_type: RuleMatchType::Domain,
                                value: "ads.example.com".into(),
                                target: "block".into(),
                                note: None,
                            },
                            GraphRouteRule {
                                id: "r3".into(),
                                enabled: true,
                                match_type: RuleMatchType::DomainSuffix,
                                value: "local.test".into(),
                                target: "direct".into(),
                                note: None,
                            },
                        ],
                    },
                },
                GraphNode {
                    id: "srv_us".into(),
                    x: 400.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp_us,
                        label: None,
                    },
                },
                GraphNode {
                    id: "warp1".into(),
                    x: 600.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Warp {
                        label: None,
                        endpoint_host: None,
                        endpoint_port: None,
                        mtu: None,
                    },
                },
                GraphNode {
                    id: "srv_eu".into(),
                    x: 400.0,
                    y: 160.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp_eu,
                        label: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "router1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "router1".into(),
                    source_handle: "branch:ai".into(),
                    target: "srv_us".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e3".into(),
                    source: "srv_us".into(),
                    source_handle: "next".into(),
                    target: "warp1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e4".into(),
                    source: "router1".into(),
                    source_handle: "default".into(),
                    target: "srv_eu".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let (cfg, _) = compile_graph_to_singbox(&graph, &setup, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        let rules = cfg["route"]["rules"].as_array().unwrap();
        let ai_rule = rules
            .iter()
            .find(|r| r.get("domain_suffix") == Some(&json!(["openai.com"])))
            .unwrap();
        assert_eq!(ai_rule["outbound"], "warp-warp1");
        let block_rule = rules
            .iter()
            .find(|r| r.get("domain") == Some(&json!(["ads.example.com"])))
            .unwrap();
        assert_eq!(block_rule["action"], "reject");
        assert_eq!(cfg["route"]["final"], "node-eu");
    }

    #[test]
    fn detects_cycles_and_missing_warp() {
        let settings = AppSettings::default(); // warp_config is None
        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "w".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Warp {
                        label: None,
                        endpoint_host: None,
                        endpoint_port: None,
                        mtu: None,
                    },
                },
                GraphNode {
                    id: "g1".into(),
                    x: 100.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "G1".into(),
                        group_kind: GroupKind::Select,
                        active_fingerprint: None,
                    },
                },
                GraphNode {
                    id: "g2".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "G2".into(),
                        group_kind: GroupKind::Select,
                        active_fingerprint: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "t1".into(),
                    source: "w".into(),
                    source_handle: "next".into(),
                    target: "g1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "t2".into(),
                    source: "g1".into(),
                    source_handle: "next".into(),
                    target: "w".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "m1".into(),
                    source: "g1".into(),
                    source_handle: "pool".into(),
                    target: "g2".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "m2".into(),
                    source: "g2".into(),
                    source_handle: "pool".into(),
                    target: "g1".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
            ],
        };

        let diags = validate_graph(&graph, &[], &[], &[], &settings);
        assert!(diags
            .iter()
            .any(|d| d.message.contains("WARP account is not registered")));
        assert!(diags
            .iter()
            .any(|d| d.message.contains("Traffic cycle detected")));
        assert!(diags
            .iter()
            .any(|d| d.message.contains("Group membership cycle detected")));
    }

    #[test]
    fn seeds_graph_from_legacy_setups_and_groups() {
        let n1 = make_node("n1", "N1", "n1.example.com", 443);
        let profiles = vec![make_profile("p1", vec![n1])];
        let group = ProxyGroup {
            id: "g1".into(),
            name: "Main Group".into(),
            kind: GroupKind::UrlTest,
            profile_ids: vec!["p1".into()],
            active_fingerprint: None,
            manual_override: false,
            auto: GroupAutoPolicy::default(),
            chain: ChainConfig {
                status: ChainStatus::ExtraSecurity,
                extra_security_mode: ChainMode::Warp,
                ..ChainConfig::default()
            },
            enabled: true,
            last_test_at: None,
            last_run_at: None,
            last_update_at: None,
            last_speed_test_at: None,
            last_summary: None,
        };
        let mut setup = make_setup("s1");
        setup.group_id = Some("g1".into());

        let graph = seed_graph_from_legacy(&[setup], &[group], &profiles, &AppSettings::default());
        assert!(graph
            .nodes
            .iter()
            .any(|n| matches!(&n.data, GraphNodeData::Setup { setup_id, .. } if setup_id == "s1")));
        assert!(graph.nodes.iter().any(
            |n| matches!(&n.data, GraphNodeData::Group { group_id: Some(gid), .. } if gid == "g1")
        ));
        assert!(graph
            .nodes
            .iter()
            .any(|n| matches!(&n.data, GraphNodeData::Warp { .. })));
        assert!(graph.edges.iter().any(|e| e.kind == GraphEdgeKind::Member));
    }

    #[test]
    fn compiles_xray_multi_hop_dialer_proxy() {
        let n1 = make_node("n1", "Hop1", "h1.example.com", 443);
        let n2 = make_node("n2", "Hop2", "h2.example.com", 443);
        let fp1 = node_fingerprint(&n1);
        let fp2 = node_fingerprint(&n2);
        let profiles = vec![make_profile("p1", vec![n1, n2])];
        let setup = make_setup("s1");
        let settings = AppSettings::default();

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "srv1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp1,
                        label: None,
                    },
                },
                GraphNode {
                    id: "srv2".into(),
                    x: 400.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp2,
                        label: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "srv1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "srv1".into(),
                    source_handle: "next".into(),
                    target: "srv2".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let (cfg, _) = compile_graph_to_xray(&graph, &setup, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        let obs = cfg["outbounds"].as_array().unwrap();
        assert_eq!(obs[0]["tag"], "x-srv2");
        assert_eq!(obs[0]["streamSettings"]["sockopt"]["dialerProxy"], "x-srv1");
    }

    #[test]
    fn compiles_input_node_ip_and_ports_and_validates_conflicts() {
        let n1 = make_node("n1", "Hop1", "h1.example.com", 443);
        let fp1 = node_fingerprint(&n1);
        let profiles = vec![make_profile("p1", vec![n1])];
        let setup1 = make_setup("s1");
        let mut setup2 = make_setup("s2");
        setup2.mixed_port = 10810;
        setup2.http_port = 10811;
        let settings = AppSettings::default();

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: Some("LAN Proxy".into()),
                        listen_host: Some("0.0.0.0".into()),
                        mixed_port: Some(20808),
                        http_port: Some(20809),
                    },
                },
                GraphNode {
                    id: "srv1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp1,
                        label: None,
                    },
                },
            ],
            edges: vec![GraphEdge {
                id: "e1".into(),
                source: "setup1".into(),
                source_handle: "out".into(),
                target: "srv1".into(),
                target_handle: "in".into(),
                kind: GraphEdgeKind::Traffic,
            }],
        };

        let (cfg, _) = compile_graph_to_singbox(&graph, &setup1, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        // Sharing the proxy with the network is off, so the address of the
        // graph can never open the proxy to the network.
        assert_eq!(cfg["inbounds"][0]["listen"], "127.0.0.1");
        assert_eq!(cfg["inbounds"][0]["listen_port"], 20808);
        assert_eq!(cfg["inbounds"][1]["listen"], "127.0.0.1");
        assert_eq!(cfg["inbounds"][1]["listen_port"], 20809);

        // With sharing on, the address of the graph is used.
        let lan_settings = AppSettings {
            allow_lan: true,
            ..Default::default()
        };
        let (lan_cfg, _) = compile_graph_to_singbox(&graph, &setup1, &profiles, &[], &lan_settings)
            .unwrap()
            .unwrap();
        assert_eq!(lan_cfg["inbounds"][0]["listen"], "0.0.0.0");
        assert_eq!(lan_cfg["inbounds"][0]["listen_port"], 20808);
        assert_eq!(lan_cfg["inbounds"][1]["listen"], "0.0.0.0");
        assert_eq!(lan_cfg["inbounds"][1]["listen_port"], 20809);

        // Port collision & invalid IP check
        let bad_graph = RoutingGraph {
            version: 1,
            nodes: vec![
                graph.nodes[0].clone(),
                GraphNode {
                    id: "setup2".into(),
                    x: 0.0,
                    y: 200.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s2".into(),
                        label: None,
                        listen_host: Some("not-an-ip".into()),
                        mixed_port: Some(20808),
                        http_port: Some(20810),
                    },
                },
            ],
            edges: vec![],
        };
        let diags = validate_graph(&bad_graph, &[setup1, setup2], &profiles, &[], &settings);
        assert!(diags
            .iter()
            .any(|d| d.message.contains("Invalid listen IP")));
        assert!(diags
            .iter()
            .any(|d| d.message.contains("Port 20808 is used")));
    }

    #[test]
    fn shared_socks_and_http_port_compiles_as_one_mixed_inbound() {
        let n1 = make_node("n1", "Hop1", "h1.example.com", 443);
        let fp1 = node_fingerprint(&n1);
        let profiles = vec![make_profile("p1", vec![n1])];
        let setup = make_setup("s1");
        let settings = AppSettings::default();
        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: Some("127.0.0.1".into()),
                        mixed_port: Some(20808),
                        http_port: Some(20808),
                    },
                },
                GraphNode {
                    id: "srv1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp1,
                        label: None,
                    },
                },
            ],
            edges: vec![GraphEdge {
                id: "e1".into(),
                source: "setup1".into(),
                source_handle: "out".into(),
                target: "srv1".into(),
                target_handle: "in".into(),
                kind: GraphEdgeKind::Traffic,
            }],
        };

        let diags =
            validate_graph(&graph, std::slice::from_ref(&setup), &profiles, &[], &settings);
        assert!(
            !diags.iter().any(|d| d.severity == "error"),
            "a shared port is one listener, not a conflict: {diags:?}"
        );

        let (singbox, _) =
            compile_graph_to_singbox(&graph, &setup, &profiles, &[], &settings)
                .unwrap()
                .unwrap();
        let inbounds = singbox["inbounds"].as_array().unwrap();
        assert_eq!(inbounds.len(), 1);
        assert_eq!(inbounds[0]["type"], "mixed");
        assert_eq!(inbounds[0]["listen_port"], 20808);

        let (xray, _) = compile_graph_to_xray(&graph, &setup, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        let inbounds = xray["inbounds"].as_array().unwrap();
        assert_eq!(inbounds.len(), 2);
        assert_eq!(inbounds[1]["tag"], "mixed-in");
        assert_eq!(inbounds[1]["protocol"], "mixed");
        assert_eq!(inbounds[1]["port"], 20808);
    }

    #[test]
    fn default_setup_is_excluded_from_graph_compilation_and_seeding() {
        let n1 = make_node("n1", "Hop1", "h1.example.com", 443);
        let fp1 = node_fingerprint(&n1);
        let profiles = vec![make_profile("p1", vec![n1])];
        let mut default_setup = make_setup("s-def");
        default_setup.default = true;
        let adv_setup = make_setup("s-adv");
        let settings = AppSettings::default();

        let seeded = seed_graph_from_legacy(
            &[default_setup.clone(), adv_setup.clone()],
            &[],
            &profiles,
            &settings,
        );
        assert!(seeded.nodes.iter().any(|n| matches!(
            &n.data,
            GraphNodeData::Setup { setup_id, .. } if setup_id == "s-adv"
        )));
        assert!(!seeded.nodes.iter().any(|n| matches!(
            &n.data,
            GraphNodeData::Setup { setup_id, .. } if setup_id == "s-def"
        )));

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s-def".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "srv1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp1,
                        label: None,
                    },
                },
            ],
            edges: vec![GraphEdge {
                id: "e1".into(),
                source: "setup1".into(),
                source_handle: "out".into(),
                target: "srv1".into(),
                target_handle: "in".into(),
                kind: GraphEdgeKind::Traffic,
            }],
        };

        assert!(
            compile_graph_to_singbox(&graph, &default_setup, &profiles, &[], &settings)
                .unwrap()
                .is_none()
        );
        assert!(
            compile_graph_to_xray(&graph, &default_setup, &profiles, &[], &settings)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn subscription_node_rejects_direct_traffic_and_feeds_group_pool() {
        let n1 = make_node("n1", "First", "first.example.com", 443);
        let n2 = make_node("n2", "Second", "second.example.com", 443);
        let profiles = vec![make_profile("p1", vec![n1, n2])];
        let setup = make_setup("s1");
        let settings = AppSettings::default();

        let bad_graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "sub1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Subscription {
                        profile_id: "p1".into(),
                        selection_mode: SubscriptionSelectionMode::Auto,
                        active_node_id: None,
                    },
                },
            ],
            edges: vec![GraphEdge {
                id: "e1".into(),
                source: "setup1".into(),
                source_handle: "out".into(),
                target: "sub1".into(),
                target_handle: "in".into(),
                kind: GraphEdgeKind::Traffic,
            }],
        };

        let diags = validate_graph(
            &bad_graph,
            std::slice::from_ref(&setup),
            &profiles,
            &[],
            &settings,
        );
        assert!(diags.iter().any(|d| d.severity == "error"));
        assert!(compile_graph_to_singbox(&bad_graph, &setup, &profiles, &[], &settings).is_err());

        let good_graph = RoutingGraph {
            version: 1,
            nodes: vec![
                bad_graph.nodes[0].clone(),
                bad_graph.nodes[1].clone(),
                GraphNode {
                    id: "g1".into(),
                    x: 400.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "PoolGroup".into(),
                        group_kind: GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "g1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "sub1".into(),
                    source_handle: "pool".into(),
                    target: "g1".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
            ],
        };

        let (cfg, configured) =
            compile_graph_to_singbox(&good_graph, &setup, &profiles, &[], &settings)
                .unwrap()
                .unwrap();
        assert!(configured.contains("n1"));
        assert!(configured.contains("n2"));
        assert!(cfg["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["type"] == "urltest"));
    }

    #[test]
    fn balancer_splits_traffic_to_multiple_outputs_and_non_balancer_rejects_multi_out() {
        let n1 = make_node("n1", "One", "one.example.com", 443);
        let n2 = make_node("n2", "Two", "two.example.com", 443);
        let fp1 = node_fingerprint(&n1);
        let fp2 = node_fingerprint(&n2);
        let profiles = vec![make_profile("p1", vec![n1, n2])];
        let setup = make_setup("s1");
        let settings = AppSettings::default();

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "bal1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Balancer {
                        label: Some("RR".into()),
                        strategy: BalancerStrategy::RoundRobin,
                        interval_secs: None,
                        tolerance_ms: None,
                    },
                },
                GraphNode {
                    id: "srv1".into(),
                    x: 400.0,
                    y: -60.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp1.clone(),
                        label: None,
                    },
                },
                GraphNode {
                    id: "srv2".into(),
                    x: 400.0,
                    y: 60.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Server {
                        profile_id: "p1".into(),
                        fingerprint: fp2.clone(),
                        label: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "bal1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "bal1".into(),
                    source_handle: "out".into(),
                    target: "srv1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e3".into(),
                    source: "bal1".into(),
                    source_handle: "out".into(),
                    target: "srv2".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let diags = validate_graph(
            &graph,
            std::slice::from_ref(&setup),
            &profiles,
            &[],
            &settings,
        );
        assert!(diags.is_empty(), "expected no diagnostics, got {diags:?}");

        let (sb_cfg, sb_nodes) =
            compile_graph_to_singbox(&graph, &setup, &profiles, &[], &settings)
                .unwrap()
                .unwrap();
        assert!(sb_nodes.contains("n1") && sb_nodes.contains("n2"));
        let bal_ob = sb_cfg["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "bal-bal1")
            .unwrap();
        assert_eq!(bal_ob["outbounds"].as_array().unwrap().len(), 2);

        let (xr_cfg, _) = compile_graph_to_xray(&graph, &setup, &profiles, &[], &settings)
            .unwrap()
            .unwrap();
        assert_eq!(
            xr_cfg["routing"]["balancers"][0]["strategy"]["type"],
            "roundRobin"
        );

        // Non-balancer node with two outgoing traffic edges on the same handle must error
        let invalid = RoutingGraph {
            version: 1,
            nodes: graph.nodes.clone(),
            edges: vec![
                GraphEdge {
                    id: "bad1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "srv1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "bad2".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "srv2".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };
        let bad_diags = validate_graph(&invalid, &[setup], &profiles, &[], &settings);
        assert!(bad_diags.iter().any(|d| d.severity == "error"));
    }

    #[test]
    fn detects_mixed_traffic_and_member_cycles_and_xray_rejects_cycles() {
        let mut setup = make_setup("setup1");
        setup.mixed_port = 2180;
        setup.http_port = 2181;
        let profiles = vec![make_profile(
            "p1",
            vec![make_node("n1", "N1", "1.2.3.4", 443)],
        )];
        let settings = AppSettings::default();

        // G2 --Member--> G1 and G2 --Traffic(next)--> G1
        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "setup1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: Some(2180),
                        http_port: Some(2181),
                    },
                },
                GraphNode {
                    id: "g1".into(),
                    x: 100.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "G1".into(),
                        group_kind: GroupKind::Select,
                        active_fingerprint: None,
                    },
                },
                GraphNode {
                    id: "g2".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "G2".into(),
                        group_kind: GroupKind::Select,
                        active_fingerprint: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "g1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "g2".into(),
                    source_handle: "member".into(),
                    target: "g1".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "e3".into(),
                    source: "g2".into(),
                    source_handle: "next".into(),
                    target: "g1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let diags = validate_graph(
            &graph,
            std::slice::from_ref(&setup),
            &profiles,
            &[],
            &settings,
        );
        assert!(
            diags
                .iter()
                .any(|d| d.severity == "error" && d.message.contains("cycle")),
            "expected mixed cycle diagnostic, got {diags:?}"
        );
        assert!(compile_graph_to_singbox(&graph, &setup, &profiles, &[], &settings).is_err());
        assert!(compile_graph_to_xray(&graph, &setup, &profiles, &[], &settings).is_err());
    }

    #[test]
    fn compiles_dns_override_and_block_sinkhole_in_singbox() {
        let setup = Setup {
            id: "s1".into(),
            default: false,
            ..Default::default()
        };
        let profiles = vec![make_profile(
            "p1",
            vec![make_node("n1", "Node1", "1.2.3.4", 443)],
        )];
        let settings = AppSettings::default();
        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".into(),
                        label: None,
                        listen_host: None,
                        mixed_port: Some(12334),
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "dns1".into(),
                    x: 100.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Dns {
                        label: Some("Custom DNS".into()),
                        remote_dns: Some("https://9.9.9.9/dns-query".into()),
                        direct_dns: Some("9.9.9.9".into()),
                        fake_ip: true,
                    },
                },
                GraphNode {
                    id: "router1".into(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Router {
                        label: None,
                        region_preset: RegionPreset::Global,
                        bypass_lan: false,
                        rules: vec![GraphRouteRule {
                            id: "r1".into(),
                            enabled: true,
                            match_type: RuleMatchType::DomainSuffix,
                            value: "ads.example".into(),
                            target: "ads".into(),
                            note: None,
                        }],
                        branches: vec![GraphBranch {
                            id: "ads".into(),
                            label: "Ads".into(),
                        }],
                    },
                },
                GraphNode {
                    id: "block1".into(),
                    x: 300.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Block {
                        label: Some("Sinkhole".into()),
                        response: Some("reject".into()),
                    },
                },
                GraphNode {
                    id: "sub1".into(),
                    x: 200.0,
                    y: 220.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Subscription {
                        profile_id: "p1".into(),
                        selection_mode: SubscriptionSelectionMode::Auto,
                        active_node_id: None,
                    },
                },
                GraphNode {
                    id: "g1".into(),
                    x: 300.0,
                    y: 120.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "G1".into(),
                        group_kind: GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "dns1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "dns1".into(),
                    source_handle: "out".into(),
                    target: "router1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e3".into(),
                    source: "router1".into(),
                    source_handle: "branch:ads".into(),
                    target: "block1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e4".into(),
                    source: "router1".into(),
                    source_handle: "default".into(),
                    target: "g1".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e5".into(),
                    source: "sub1".into(),
                    source_handle: "pool".into(),
                    target: "g1".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
            ],
        };

        let compiled = compile_graph_to_singbox(&graph, &setup, &profiles, &[], &settings)
            .expect("compile ok")
            .expect("some config");
        let compiled_str = compiled.0.to_string();
        assert!(compiled_str.contains("9.9.9.9"));
        assert!(compiled_str.contains("\"action\":\"reject\""));
    }

    #[test]
    fn compiles_upstream_group_chained_to_downstream_group_in_xray() {
        let up_a = make_node("up-a", "Up A", "up-a.example.com", 443);
        let up_b = make_node("up-b", "Up B", "up-b.example.com", 443);
        let down_a = make_node("down-a", "Down A", "down-a.example.com", 443);
        let down_b = make_node("down-b", "Down B", "down-b.example.com", 443);

        let profiles = vec![
            make_profile("p-up", vec![up_a, up_b]),
            make_profile("p-down", vec![down_a, down_b]),
        ];
        let setup = make_setup("s-xray");
        let settings = AppSettings {
            core_type: crate::models::CoreType::Xray,
            ..Default::default()
        };
        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup1".into(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: setup.id.clone(),
                        label: None,
                        listen_host: None,
                        mixed_port: None,
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "g-up".into(),
                    x: 1.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "Upstream".into(),
                        group_kind: GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                },
                GraphNode {
                    id: "g-down".into(),
                    x: 2.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "Downstream".into(),
                        group_kind: GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                },
                GraphNode {
                    id: "sub-up".into(),
                    x: 1.0,
                    y: 1.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Subscription {
                        profile_id: "p-up".into(),
                        selection_mode: SubscriptionSelectionMode::Auto,
                        active_node_id: None,
                    },
                },
                GraphNode {
                    id: "sub-down".into(),
                    x: 2.0,
                    y: 1.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Subscription {
                        profile_id: "p-down".into(),
                        selection_mode: SubscriptionSelectionMode::Auto,
                        active_node_id: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".into(),
                    source: "setup1".into(),
                    source_handle: "out".into(),
                    target: "g-up".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".into(),
                    source: "g-up".into(),
                    source_handle: "next".into(),
                    target: "g-down".into(),
                    target_handle: "in".into(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e3".into(),
                    source: "sub-up".into(),
                    source_handle: "pool".into(),
                    target: "g-up".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
                GraphEdge {
                    id: "e4".into(),
                    source: "sub-down".into(),
                    source_handle: "pool".into(),
                    target: "g-down".into(),
                    target_handle: "members".into(),
                    kind: GraphEdgeKind::Member,
                },
            ],
        };

        let (mut cfg, _) = compile_graph_to_xray(&graph, &setup, &profiles, &[], &settings)
            .expect("compile ok")
            .expect("some config");
        let balancers = cfg["routing"]["balancers"].as_array().unwrap();
        assert!(balancers.iter().any(|b| b["tag"] == "xgroup-g-up"));
        assert!(balancers.iter().any(|b| b["tag"] == "xgroup-g-down"));
        let outbounds = cfg["outbounds"].as_array().unwrap();
        assert!(outbounds
            .iter()
            .any(|o| o["tag"] == "xloop-g-up" && o["protocol"] == "loopback"));
        let down_members: Vec<_> = outbounds
            .iter()
            .filter(|o| {
                o["tag"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("xgroup-g-down-member-"))
            })
            .collect();
        assert_eq!(down_members.len(), 2);
        for m in down_members {
            assert_eq!(m["streamSettings"]["sockopt"]["dialerProxy"], "xloop-g-up");
        }
        let rules = cfg["routing"]["rules"].as_array().unwrap();
        assert!(rules
            .iter()
            .any(|r| r["inboundTag"] == json!(["xchain-g-up"]) && r["balancerTag"] == "xgroup-g-up"));

        // Verify HealthPlan::attach_xray includes probe rules for both upstream and downstream groups.
        let plan = crate::health::HealthPlan::attach_xray(&mut cfg)
            .expect("health attach")
            .expect("some plan");
        let _ = plan;
        let rules = cfg["routing"]["rules"].as_array().unwrap();
        assert_eq!(
            rules
                .iter()
                .filter(|r| {
                    r["inboundTag"] == json!(["lumina-health"])
                        && r["outboundTag"].as_str().is_some_and(|t| t != "block")
                })
                .count(),
            4
        );
    }
}
