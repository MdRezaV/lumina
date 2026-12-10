use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::graph::{
    GraphEdge, GraphEdgeKind, GraphNode, GraphNodeData, GraphRouteRule, RoutingGraph,
};
use crate::groups::{group_chosen_node, group_servers, node_fingerprint};
use crate::models::{
    AppSettings, ChainMode, ChainStatus, Profile, ProxyGroup, ProxyNode, RegionPreset, RouteRule,
    RouteTestResult, RouteTestStep, RuleAction, RuleMatchType, Setup,
};

/// Parses a user query (URL, `host:port`, `[ipv6]:port`, bare IP, or domain)
/// into `(host, ip, port)`.
pub fn parse_query(
    query: &str,
    port_override: Option<u16>,
) -> (Option<String>, Option<IpAddr>, Option<u16>) {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return (None, None, port_override);
    }

    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);

    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme)
        .trim();

    let authority = authority
        .rsplit_once('@')
        .map(|(_, host_part)| host_part)
        .unwrap_or(authority);

    let (raw_host, parsed_port) = if let Some(stripped) = authority.strip_prefix('[') {
        if let Some((inside, rest)) = stripped.split_once(']') {
            let p = rest.strip_prefix(':').and_then(|s| s.parse::<u16>().ok());
            (inside, p)
        } else {
            (authority, None)
        }
    } else if let Ok(_ip) = authority.parse::<IpAddr>() {
        (authority, None)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        if let Ok(p) = p_str.parse::<u16>() {
            (h, Some(p))
        } else {
            (authority, None)
        }
    } else {
        (authority, None)
    };

    let cleaned_host = raw_host.trim().trim_end_matches('.').to_lowercase();
    let final_port = port_override.or(parsed_port);

    if cleaned_host.is_empty() {
        return (None, None, final_port);
    }

    if let Ok(ip) = cleaned_host.parse::<IpAddr>() {
        (None, Some(ip), final_port)
    } else {
        (Some(cleaned_host), None, final_port)
    }
}

pub fn is_lan_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 0b0100_0000)
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || ((v6.segments()[0] & 0xfe00) == 0xfc00)
                || ((v6.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

fn match_cidr_v4(ip: Ipv4Addr, net: Ipv4Addr, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    if prefix > 32 {
        return false;
    }
    let mask = u32::MAX.checked_shl((32 - prefix) as u32).unwrap_or(0);
    (u32::from(ip) & mask) == (u32::from(net) & mask)
}

fn match_cidr_v6(ip: Ipv6Addr, net: Ipv6Addr, prefix: u8) -> bool {
    if prefix == 0 {
        return true;
    }
    if prefix > 128 {
        return false;
    }
    let mask = u128::MAX.checked_shl((128 - prefix) as u32).unwrap_or(0);
    (u128::from(ip) & mask) == (u128::from(net) & mask)
}

fn match_ip_cidr(pattern: &str, ip: IpAddr) -> bool {
    let trimmed = pattern.trim();
    if let Some((addr_str, prefix_str)) = trimmed.split_once('/') {
        let Ok(prefix) = prefix_str.trim().parse::<u8>() else {
            return false;
        };
        let Ok(net) = addr_str.trim().parse::<IpAddr>() else {
            return false;
        };
        match (ip, net) {
            (IpAddr::V4(a), IpAddr::V4(b)) => match_cidr_v4(a, b, prefix),
            (IpAddr::V6(a), IpAddr::V6(b)) => match_cidr_v6(a, b, prefix),
            _ => false,
        }
    } else if let Ok(exact) = trimmed.parse::<IpAddr>() {
        ip == exact
    } else {
        false
    }
}

fn match_port(pattern: &str, port: u16) -> bool {
    let trimmed = pattern.trim();
    if let Some((start_s, end_s)) = trimmed.split_once('-') {
        if let (Ok(start), Ok(end)) = (start_s.trim().parse::<u16>(), end_s.trim().parse::<u16>()) {
            return port >= start && port <= end;
        }
        return false;
    }
    if let Some((start_s, end_s)) = trimmed.split_once(':') {
        if let (Ok(start), Ok(end)) = (start_s.trim().parse::<u16>(), end_s.trim().parse::<u16>()) {
            return port >= start && port <= end;
        }
        return false;
    }
    trimmed.parse::<u16>().map(|p| p == port).unwrap_or(false)
}

/// Whether the route tester can judge a rule of this kind. A rule on the
/// name of a program depends on the process that made the request, which the
/// tester does not know, so it cannot say whether the rule matches.
pub fn rule_type_is_evaluable(match_type: RuleMatchType) -> bool {
    !matches!(
        match_type,
        RuleMatchType::ProcessName | RuleMatchType::ProcessPath
    )
}

pub fn match_rule(
    match_type: RuleMatchType,
    value: &str,
    host: Option<&str>,
    ip: Option<IpAddr>,
    port: Option<u16>,
) -> bool {
    let val = value.trim();
    if val.is_empty() {
        return false;
    }
    match match_type {
        RuleMatchType::Domain => host
            .map(|h| h == val.trim_end_matches('.').to_lowercase())
            .unwrap_or(false),
        RuleMatchType::DomainSuffix => {
            let suffix = val
                .trim_start_matches('.')
                .trim_end_matches('.')
                .to_lowercase();
            if suffix.is_empty() {
                return false;
            }
            host.map(|h| h == suffix || h.ends_with(&format!(".{suffix}")))
                .unwrap_or(false)
        }
        RuleMatchType::DomainKeyword => {
            let kw = val.to_lowercase();
            host.map(|h| h.contains(&kw)).unwrap_or(false)
        }
        RuleMatchType::IpCidr => ip.map(|addr| match_ip_cidr(val, addr)).unwrap_or(false),
        RuleMatchType::Port => port.map(|p| match_port(val, p)).unwrap_or(false),
        RuleMatchType::ProcessName | RuleMatchType::ProcessPath => false,
    }
}

fn match_region_preset(preset: RegionPreset, host: Option<&str>) -> Option<&'static str> {
    let h = host?;
    match preset {
        RegionPreset::Iran => {
            if h == "ir" || h.ends_with(".ir") {
                Some("Iran preset (.ir)")
            } else {
                None
            }
        }
        RegionPreset::China => {
            if h == "cn" || h.ends_with(".cn") {
                Some("China preset (.cn)")
            } else {
                None
            }
        }
        RegionPreset::Russia => {
            if h == "ru" || h.ends_with(".ru") || h == "su" || h.ends_with(".su") {
                Some("Russia preset (.ru/.su)")
            } else {
                None
            }
        }
        RegionPreset::Global | RegionPreset::BypassLan => None,
    }
}

fn action_str(action: RuleAction) -> &'static str {
    match action {
        RuleAction::Proxy => "proxy",
        RuleAction::Direct => "direct",
        RuleAction::Block => "block",
    }
}

fn resolve_profile_node<'a>(
    profile: &'a Profile,
    preferred_id: Option<&str>,
) -> Option<&'a ProxyNode> {
    if let Some(id) = preferred_id {
        if let Some(n) = profile.nodes.iter().find(|n| n.id == id) {
            return Some(n);
        }
    }
    if let Some(id) = profile.active_node_id.as_deref() {
        if let Some(n) = profile.nodes.iter().find(|n| n.id == id) {
            return Some(n);
        }
    }
    profile
        .nodes
        .iter()
        .filter(|n| n.latency_ms.is_some())
        .min_by_key(|n| n.latency_ms.unwrap_or(u32::MAX))
        .or_else(|| profile.nodes.first())
}

fn resolve_setup_outbound_label(
    setup: &Setup,
    profiles: &[Profile],
    groups: &[ProxyGroup],
    settings: &AppSettings,
) -> String {
    if let Some(gid) = setup.group_id.as_deref() {
        if let Some(group) = groups.iter().find(|g| g.id == gid) {
            let servers = group_servers(group, profiles);
            let chosen = group_chosen_node(group, &servers.kept);
            let node_part = chosen
                .as_ref()
                .map(|n| n.name.as_str())
                .unwrap_or("no active server");
            let mut label = format!("{} ({node_part})", group.name);
            if group.chain.status == ChainStatus::ExtraSecurity {
                let hop = match group.chain.extra_security_mode {
                    ChainMode::Warp => "WARP",
                    ChainMode::Profile => "Chain profile",
                };
                label = format!("{label} -> {hop}");
            } else if group.chain.status == ChainStatus::Unblocker {
                let hop = match group.chain.unblocker_mode {
                    ChainMode::Warp => "WARP",
                    ChainMode::Profile => "Chain profile",
                };
                label = format!("{label} -> {hop}");
            }
            return label;
        }
    }
    let prof_id = setup
        .profile_id
        .as_deref()
        .or(settings.preferred_country.as_deref());
    let profile = prof_id
        .and_then(|pid| profiles.iter().find(|p| p.id == pid))
        .or_else(|| profiles.first());
    if let Some(p) = profile {
        let node = resolve_profile_node(p, None);
        let mut label = match node {
            Some(n) => format!("{} / {}", p.name, n.name),
            None => p.name.clone(),
        };
        if settings.chain_status == ChainStatus::ExtraSecurity {
            let hop = match settings.extra_security_mode {
                ChainMode::Warp => "WARP",
                ChainMode::Profile => "Chain profile",
            };
            label = format!("{label} -> {hop}");
        } else if settings.chain_status == ChainStatus::Unblocker {
            let hop = match settings.unblocker_mode {
                ChainMode::Warp => "WARP",
                ChainMode::Profile => "Chain profile",
            };
            label = format!("{label} -> {hop}");
        }
        return label;
    }
    "Default proxy".to_string()
}

pub fn evaluate_route(
    setup: &Setup,
    query: &str,
    port_override: Option<u16>,
    profiles: &[Profile],
    groups: &[ProxyGroup],
    graph: &RoutingGraph,
    settings: &AppSettings,
) -> RouteTestResult {
    let (host, ip, port) = parse_query(query, port_override);

    let setup_node = graph.nodes.iter().find(|n| match &n.data {
        GraphNodeData::Setup { setup_id, .. } => setup_id == &setup.id,
        _ => false,
    });

    if let Some(start_node) = setup_node {
        return evaluate_graph_route(
            start_node, setup, query, host, ip, port, profiles, groups, graph, settings,
        );
    }

    evaluate_legacy_route(setup, query, host, ip, port, profiles, groups, settings)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_legacy_route(
    setup: &Setup,
    query: &str,
    host: Option<String>,
    ip: Option<IpAddr>,
    port: Option<u16>,
    profiles: &[Profile],
    groups: &[ProxyGroup],
    settings: &AppSettings,
) -> RouteTestResult {
    let mut path = vec![RouteTestStep {
        node_id: None,
        kind: "setup".to_string(),
        label: setup.name.clone(),
        detail: format!("Inbound :{}", setup.mixed_port),
    }];

    // A rule the tester cannot judge is not a rule that did not match. It
    // is remembered, so the answer says that the route is unknown instead of
    // naming the default route, which the core may well not take.
    let mut unevaluated: Option<&RouteRule> = None;
    for rule in setup.rules.iter().filter(|r| r.enabled) {
        if !rule_type_is_evaluable(rule.match_type) {
            if unevaluated.is_none() {
                unevaluated = Some(rule);
            }
            continue;
        }
        if match_rule(rule.match_type, &rule.value, host.as_deref(), ip, port) {
            let act = action_str(rule.action).to_string();
            let outbound = match rule.action {
                RuleAction::Direct => "Direct".to_string(),
                RuleAction::Block => "Block".to_string(),
                RuleAction::Proxy => {
                    resolve_setup_outbound_label(setup, profiles, groups, settings)
                }
            };
            path.push(RouteTestStep {
                node_id: None,
                kind: "rule".to_string(),
                label: rule.value.clone(),
                detail: format!("Matched custom rule -> {act}"),
            });
            path.push(RouteTestStep {
                node_id: None,
                kind: "outbound".to_string(),
                label: outbound.clone(),
                detail: act.clone(),
            });
            return RouteTestResult {
                query: query.to_string(),
                host,
                ip: ip.map(|a| a.to_string()),
                port,
                action: act,
                matched_rule: rule.value.clone(),
                matched_source: "customRule".to_string(),
                outbound_label: outbound,
                path,
            };
        }
    }

    // A rule the tester cannot judge makes the whole route unknown: the
    // rule could match the program that made the request and would then be
    // the first rule the core looks at.
    if let Some(rule) = unevaluated {
        path.push(RouteTestStep {
            node_id: None,
            kind: "rule".to_string(),
            label: rule.value.clone(),
            detail: "This rule depends on the program that makes the request, so the route tester cannot judge it"
                .to_string(),
        });
        return RouteTestResult {
            query: query.to_string(),
            host,
            ip: ip.map(|a| a.to_string()),
            port,
            action: "unknown".to_string(),
            matched_rule: rule.value.clone(),
            matched_source: "ruleTypeNotEvaluated".to_string(),
            outbound_label: "Cannot be judged".to_string(),
            path,
        };
    }

    if settings.bypass_lan && setup.region_preset != RegionPreset::Global {
        if let Some(addr) = ip {
            if is_lan_ip(addr) {
                path.push(RouteTestStep {
                    node_id: None,
                    kind: "outbound".to_string(),
                    label: "Direct".to_string(),
                    detail: "Bypass LAN".to_string(),
                });
                return RouteTestResult {
                    query: query.to_string(),
                    host,
                    ip: ip.map(|a| a.to_string()),
                    port,
                    action: "direct".to_string(),
                    matched_rule: "Private / LAN IP".to_string(),
                    matched_source: "bypassLan".to_string(),
                    outbound_label: "Direct".to_string(),
                    path,
                };
            }
        }
    }

    if let Some(preset_label) = match_region_preset(setup.region_preset, host.as_deref()) {
        path.push(RouteTestStep {
            node_id: None,
            kind: "outbound".to_string(),
            label: "Direct".to_string(),
            detail: preset_label.to_string(),
        });
        return RouteTestResult {
            query: query.to_string(),
            host,
            ip: ip.map(|a| a.to_string()),
            port,
            action: "direct".to_string(),
            matched_rule: preset_label.to_string(),
            matched_source: "regionPreset".to_string(),
            outbound_label: "Direct".to_string(),
            path,
        };
    }

    let outbound = resolve_setup_outbound_label(setup, profiles, groups, settings);
    path.push(RouteTestStep {
        node_id: None,
        kind: "outbound".to_string(),
        label: outbound.clone(),
        detail: "Default proxy".to_string(),
    });

    RouteTestResult {
        query: query.to_string(),
        host,
        ip: ip.map(|a| a.to_string()),
        port,
        action: "proxy".to_string(),
        matched_rule: "Default route".to_string(),
        matched_source: "default".to_string(),
        outbound_label: outbound,
        path,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_graph_route(
    start_node: &GraphNode,
    setup: &Setup,
    query: &str,
    host: Option<String>,
    ip: Option<IpAddr>,
    port: Option<u16>,
    profiles: &[Profile],
    groups: &[ProxyGroup],
    graph: &RoutingGraph,
    settings: &AppSettings,
) -> RouteTestResult {
    let nodes_by_id: HashMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut traffic_out: HashMap<&str, Vec<&GraphEdge>> = HashMap::new();
    for e in &graph.edges {
        if e.kind == GraphEdgeKind::Traffic {
            traffic_out.entry(e.source.as_str()).or_default().push(e);
        }
    }

    let mut path = Vec::new();
    let mut visited = HashSet::new();
    let mut current_id: Option<&str> = Some(start_node.id.as_str());
    let mut matched_rule = "Default route".to_string();
    let mut matched_source = "default".to_string();
    let mut action = "proxy".to_string();
    let mut last_outbound = String::new();

    while let Some(nid) = current_id {
        if !visited.insert(nid.to_string()) {
            break;
        }
        let Some(node) = nodes_by_id.get(nid).copied() else {
            break;
        };

        let next_handle: Option<String> = match &node.data {
            GraphNodeData::Setup {
                label, mixed_port, ..
            } => {
                let lbl = label.clone().unwrap_or_else(|| setup.name.clone());
                let mp = mixed_port.unwrap_or(setup.mixed_port);
                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "setup".to_string(),
                    label: lbl,
                    detail: format!("Inbound :{mp}"),
                });
                Some("out".to_string())
            }
            GraphNodeData::Router {
                label,
                region_preset,
                bypass_lan,
                rules,
                ..
            } => {
                let router_lbl = label.clone().unwrap_or_else(|| "Router".to_string());
                let mut target = "default".to_string();
                let mut detail = "Default branch".to_string();

                let mut rule_matched = false;
                // A rule the tester cannot judge is not a rule that did not
                // match: it is remembered, so the answer says that the route
                // is unknown instead of naming the default branch.
                let mut unevaluated: Option<&GraphRouteRule> = None;
                for r in rules.iter().filter(|r| r.enabled) {
                    if !rule_type_is_evaluable(r.match_type) {
                        if unevaluated.is_none() {
                            unevaluated = Some(r);
                        }
                        continue;
                    }
                    if match_rule(r.match_type, &r.value, host.as_deref(), ip, port) {
                        target = r.target.clone();
                        matched_rule = r.value.clone();
                        matched_source = "canvasRouter".to_string();
                        detail = format!("Matched rule: {}", r.value);
                        rule_matched = true;
                        break;
                    }
                }

                if !rule_matched {
                    if let Some(rule) = unevaluated {
                        matched_rule = rule.value.clone();
                        matched_source = "ruleTypeNotEvaluated".to_string();
                        detail = "This rule depends on the program that makes the request, so the route tester cannot judge it"
                            .to_string();
                        rule_matched = true;
                    }
                }

                if !rule_matched && *bypass_lan && *region_preset != RegionPreset::Global {
                    if let Some(addr) = ip {
                        if is_lan_ip(addr) {
                            target = "direct".to_string();
                            matched_rule = "Private / LAN IP".to_string();
                            matched_source = "bypassLan".to_string();
                            detail = "Bypass LAN".to_string();
                            rule_matched = true;
                        }
                    }
                }

                if !rule_matched {
                    if let Some(preset_lbl) = match_region_preset(*region_preset, host.as_deref()) {
                        target = "direct".to_string();
                        matched_rule = preset_lbl.to_string();
                        matched_source = "regionPreset".to_string();
                        detail = preset_lbl.to_string();
                    }
                }

                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "router".to_string(),
                    label: router_lbl,
                    detail,
                });

                if target == "direct" {
                    action = "direct".to_string();
                    last_outbound = "Direct".to_string();
                    path.push(RouteTestStep {
                        node_id: None,
                        kind: "outbound".to_string(),
                        label: "Direct".to_string(),
                        detail: "Direct connection".to_string(),
                    });
                    None
                } else if target == "block" {
                    action = "block".to_string();
                    last_outbound = "Block".to_string();
                    path.push(RouteTestStep {
                        node_id: None,
                        kind: "outbound".to_string(),
                        label: "Block".to_string(),
                        detail: "Blocked".to_string(),
                    });
                    None
                } else {
                    Some(target)
                }
            }
            GraphNodeData::Group {
                group_id,
                name,
                group_kind,
                ..
            } => {
                let resolved_group = group_id
                    .as_deref()
                    .and_then(|gid| groups.iter().find(|g| g.id == gid));
                let chosen = resolved_group.and_then(|g| {
                    let servers = group_servers(g, profiles);
                    group_chosen_node(g, &servers.kept)
                });
                let group_label = resolved_group
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| name.clone());
                let detail = match &chosen {
                    Some(n) => format!("{group_kind:?} -> {}", n.name),
                    None => format!("{group_kind:?}"),
                };
                last_outbound = match &chosen {
                    Some(n) => format!("{group_label} ({})", n.name),
                    None => group_label.clone(),
                };
                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "group".to_string(),
                    label: group_label,
                    detail,
                });
                Some("next".to_string())
            }
            GraphNodeData::Balancer {
                label, strategy, ..
            } => {
                let lbl = label.clone().unwrap_or_else(|| "Balancer".to_string());
                let targets = traffic_out.get(nid).map(|v| v.len()).unwrap_or(0);
                last_outbound = format!("{lbl} ({strategy:?})");
                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "balancer".to_string(),
                    label: lbl,
                    detail: format!("{strategy:?} ({targets} targets)"),
                });
                Some("out".to_string())
            }
            GraphNodeData::Subscription { .. } => None,
            GraphNodeData::Server {
                profile_id,
                fingerprint,
                label,
            } => {
                let node_match = profiles
                    .iter()
                    .find(|p| p.id == *profile_id)
                    .and_then(|p| p.nodes.iter().find(|n| node_fingerprint(n) == *fingerprint));
                let (lbl, detail) = match node_match {
                    Some(n) => (n.name.clone(), format!("{:?}", n.protocol)),
                    None => (
                        label.clone().unwrap_or_else(|| "Server".to_string()),
                        "Server".to_string(),
                    ),
                };
                last_outbound = lbl.clone();
                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "server".to_string(),
                    label: lbl,
                    detail,
                });
                Some("next".to_string())
            }
            GraphNodeData::Warp {
                label,
                endpoint_host,
                endpoint_port,
                ..
            } => {
                let lbl = label
                    .clone()
                    .unwrap_or_else(|| "Cloudflare WARP".to_string());
                let detail = match (endpoint_host, endpoint_port) {
                    (Some(h), Some(p)) => format!("{h}:{p}"),
                    _ => "WARP tunnel".to_string(),
                };
                last_outbound = if last_outbound.is_empty() {
                    lbl.clone()
                } else {
                    format!("{last_outbound} -> {lbl}")
                };
                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "warp".to_string(),
                    label: lbl,
                    detail,
                });
                Some("next".to_string())
            }
            GraphNodeData::Block { label, response } => {
                let lbl = label.clone().unwrap_or_else(|| "Block".to_string());
                action = "block".to_string();
                last_outbound = lbl.clone();
                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "block".to_string(),
                    label: lbl,
                    detail: response.clone().unwrap_or_else(|| "reject".to_string()),
                });
                None
            }
            GraphNodeData::Dns {
                label,
                remote_dns,
                fake_ip,
                ..
            } => {
                let lbl = label.clone().unwrap_or_else(|| "DNS".to_string());
                let detail = match (remote_dns.as_deref(), *fake_ip) {
                    (Some(r), true) if !r.is_empty() => format!("{r} (Fake-IP)"),
                    (Some(r), false) if !r.is_empty() => r.to_string(),
                    (_, true) => "Fake-IP".to_string(),
                    _ => "Custom DNS".to_string(),
                };
                path.push(RouteTestStep {
                    node_id: Some(node.id.clone()),
                    kind: "dns".to_string(),
                    label: lbl,
                    detail,
                });
                Some("out".to_string())
            }
            GraphNodeData::Frame { .. } => None,
        };

        let Some(handle) = next_handle else {
            break;
        };
        let outs = traffic_out.get(nid).map(Vec::as_slice).unwrap_or(&[]);
        let chosen_edge = outs
            .iter()
            .find(|e| e.source_handle == handle)
            .or_else(|| outs.iter().find(|e| e.source_handle == "default"))
            .or_else(|| outs.first());
        current_id = chosen_edge.map(|e| e.target.as_str());
    }

    if last_outbound.is_empty() {
        last_outbound = resolve_setup_outbound_label(setup, profiles, groups, settings);
    }

    // A rule the tester cannot judge leaves the route unknown: the answer
    // must not name a route the core may well not take.
    let unknown = matched_source == "ruleTypeNotEvaluated";

    RouteTestResult {
        query: query.to_string(),
        host,
        ip: ip.map(|a| a.to_string()),
        port,
        action: if unknown {
            "unknown".to_string()
        } else {
            action
        },
        matched_rule,
        matched_source,
        outbound_label: if unknown {
            "Cannot be judged".to_string()
        } else {
            last_outbound
        },
        path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ProxyProtocol, RouteRule, TlsSettings, TransportSettings};

    fn dummy_node(id: &str, name: &str) -> ProxyNode {
        ProxyNode {
            id: id.to_string(),
            name: name.to_string(),
            protocol: ProxyProtocol::Vless,
            server: "1.2.3.4".to_string(),
            port: 443,
            uuid_or_password: "uuid".to_string(),
            method: None,
            flow: None,
            obfs: None,
            obfs_password: None,
            congestion_control: None,
            transport: TransportSettings::default(),
            tls: TlsSettings::default(),
            raw_uri: String::new(),
            latency_ms: Some(42),
            speed_mbps: None,
            upload_mbps: None,
            last_error: None,
            country_code: Some("DE".to_string()),
        }
    }

    #[test]
    fn parses_urls_hosts_ips_and_ports() {
        let (h, ip, p) = parse_query("https://Example.COM:8443/path?a=1", None);
        assert_eq!(h.as_deref(), Some("example.com"));
        assert_eq!(ip, None);
        assert_eq!(p, Some(8443));

        let (h, ip, p) = parse_query("192.168.1.50:8080", None);
        assert_eq!(h, None);
        assert_eq!(ip, Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50))));
        assert_eq!(p, Some(8080));

        let (h, ip, p) = parse_query("[2001:db8::1]:443", None);
        assert_eq!(h, None);
        assert_eq!(ip, Some(IpAddr::V6("2001:db8::1".parse().unwrap())));
        assert_eq!(p, Some(443));

        let (h, ip, p) = parse_query("sub.domain.ir", Some(443));
        assert_eq!(h.as_deref(), Some("sub.domain.ir"));
        assert_eq!(ip, None);
        assert_eq!(p, Some(443));
    }

    #[test]
    fn matches_domain_ip_and_port_rules() {
        assert!(match_rule(
            RuleMatchType::Domain,
            "example.com",
            Some("example.com"),
            None,
            None
        ));
        assert!(!match_rule(
            RuleMatchType::Domain,
            "example.com",
            Some("a.example.com"),
            None,
            None
        ));
        assert!(match_rule(
            RuleMatchType::DomainSuffix,
            ".example.com",
            Some("a.b.example.com"),
            None,
            None
        ));
        assert!(match_rule(
            RuleMatchType::DomainKeyword,
            "google",
            Some("apis.google.com"),
            None,
            None
        ));
        assert!(match_rule(
            RuleMatchType::IpCidr,
            "10.0.0.0/8",
            None,
            Some("10.24.1.2".parse().unwrap()),
            None
        ));
        assert!(match_rule(
            RuleMatchType::IpCidr,
            "2001:db8::/32",
            None,
            Some("2001:db8::9".parse().unwrap()),
            None
        ));
        assert!(match_rule(
            RuleMatchType::Port,
            "8000-9000",
            None,
            None,
            Some(8443)
        ));
    }

    #[test]
    fn evaluates_legacy_rules_lan_and_presets() {
        let setup = Setup {
            region_preset: RegionPreset::Iran,
            rules: vec![RouteRule {
                id: "r1".to_string(),
                enabled: true,
                match_type: RuleMatchType::DomainSuffix,
                value: "ads.example".to_string(),
                action: RuleAction::Block,
                note: None,
            }],
            ..Default::default()
        };
        let profile = Profile {
            id: "p1".to_string(),
            name: "Main".to_string(),
            url: None,
            nodes: vec![dummy_node("n1", "Frankfurt")],
            active_node_id: Some("n1".to_string()),
            last_updated: "".to_string(),
            subscription_info: None,
            auto_update_hours: 0,
        };
        let settings = AppSettings::default();

        let blocked = evaluate_route(
            &setup,
            "tracker.ads.example",
            None,
            std::slice::from_ref(&profile),
            &[],
            &RoutingGraph::default(),
            &settings,
        );
        assert_eq!(blocked.action, "block");
        assert_eq!(blocked.matched_source, "customRule");

        let lan = evaluate_route(
            &setup,
            "192.168.1.1",
            None,
            std::slice::from_ref(&profile),
            &[],
            &RoutingGraph::default(),
            &settings,
        );
        assert_eq!(lan.action, "direct");
        assert_eq!(lan.matched_source, "bypassLan");

        let iran = evaluate_route(
            &setup,
            "https://bank.ir",
            None,
            std::slice::from_ref(&profile),
            &[],
            &RoutingGraph::default(),
            &settings,
        );
        assert_eq!(iran.action, "direct");
        assert_eq!(iran.matched_source, "regionPreset");

        let proxied = evaluate_route(
            &setup,
            "https://github.com",
            None,
            &[profile],
            &[],
            &RoutingGraph::default(),
            &settings,
        );
        assert_eq!(proxied.action, "proxy");
        assert_eq!(proxied.matched_source, "default");
    }

    #[test]
    fn a_rule_the_tester_cannot_judge_leaves_the_route_unknown() {
        // A rule on the name of a program depends on the program that makes
        // the request. The tester cannot know it, so it must not name the
        // default route: sing-box would apply the rule, Xray drops it.
        let setup = Setup {
            rules: vec![RouteRule {
                id: "r1".to_string(),
                enabled: true,
                match_type: RuleMatchType::ProcessName,
                value: "firefox".to_string(),
                action: RuleAction::Block,
                note: None,
            }],
            ..Default::default()
        };
        let profile = Profile {
            id: "p1".to_string(),
            name: "Main".to_string(),
            url: None,
            nodes: vec![dummy_node("n1", "Frankfurt")],
            active_node_id: Some("n1".to_string()),
            last_updated: "".to_string(),
            subscription_info: None,
            auto_update_hours: 0,
        };
        let settings = AppSettings::default();

        let result = evaluate_route(
            &setup,
            "https://example.com",
            None,
            std::slice::from_ref(&profile),
            &[],
            &RoutingGraph::default(),
            &settings,
        );
        assert_eq!(result.action, "unknown");
        assert_eq!(result.matched_source, "ruleTypeNotEvaluated");
        assert_eq!(result.matched_rule, "firefox");
    }

    #[test]
    fn evaluates_canvas_router_group_and_warp_chain() {
        let setup = Setup {
            id: "s1".to_string(),
            name: "Primary".to_string(),
            ..Setup::default()
        };
        let profile = Profile {
            id: "p1".to_string(),
            name: "Main".to_string(),
            url: None,
            nodes: vec![dummy_node("n1", "Frankfurt")],
            active_node_id: Some("n1".to_string()),
            last_updated: "".to_string(),
            subscription_info: None,
            auto_update_hours: 0,
        };
        let graph = RoutingGraph {
            version: 1,
            nodes: vec![
                GraphNode {
                    id: "setup-1".to_string(),
                    x: 0.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Setup {
                        setup_id: "s1".to_string(),
                        label: Some("Primary".to_string()),
                        listen_host: None,
                        mixed_port: Some(12334),
                        http_port: None,
                    },
                },
                GraphNode {
                    id: "router-1".to_string(),
                    x: 100.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Router {
                        label: Some("Router".to_string()),
                        region_preset: RegionPreset::Russia,
                        bypass_lan: true,
                        rules: vec![],
                        branches: vec![],
                    },
                },
                GraphNode {
                    id: "sub-1".to_string(),
                    x: 200.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Group {
                        group_id: None,
                        name: "MainGroup".to_string(),
                        group_kind: crate::models::GroupKind::UrlTest,
                        active_fingerprint: None,
                    },
                },
                GraphNode {
                    id: "warp-1".to_string(),
                    x: 300.0,
                    y: 0.0,
                    width: None,
                    height: None,
                    parent_id: None,
                    data: GraphNodeData::Warp {
                        label: Some("WARP".to_string()),
                        endpoint_host: Some("engage.cloudflareclient.com".to_string()),
                        endpoint_port: Some(2408),
                        mtu: None,
                    },
                },
            ],
            edges: vec![
                GraphEdge {
                    id: "e1".to_string(),
                    source: "setup-1".to_string(),
                    source_handle: "out".to_string(),
                    target: "router-1".to_string(),
                    target_handle: "in".to_string(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e2".to_string(),
                    source: "router-1".to_string(),
                    source_handle: "default".to_string(),
                    target: "sub-1".to_string(),
                    target_handle: "in".to_string(),
                    kind: GraphEdgeKind::Traffic,
                },
                GraphEdge {
                    id: "e3".to_string(),
                    source: "sub-1".to_string(),
                    source_handle: "next".to_string(),
                    target: "warp-1".to_string(),
                    target_handle: "in".to_string(),
                    kind: GraphEdgeKind::Traffic,
                },
            ],
        };

        let res = evaluate_route(
            &setup,
            "https://example.org:443",
            None,
            &[profile],
            &[],
            &graph,
            &AppSettings::default(),
        );
        assert_eq!(res.action, "proxy");
        assert_eq!(res.path.len(), 4);
        assert_eq!(res.path[0].kind, "setup");
        assert_eq!(res.path[1].kind, "router");
        assert_eq!(res.path[2].kind, "group");
        assert_eq!(res.path[3].kind, "warp");
        assert!(res.outbound_label.contains("WARP"));
    }
}
