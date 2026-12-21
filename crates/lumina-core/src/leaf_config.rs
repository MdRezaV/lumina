use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::graph::RoutingGraph;
use crate::models::{
    AppSettings, CoreLogLevel, GroupKind, GroupPlan, Profile, ProxyGroup, ProxyMode, ProxyNode,
    ProxyProtocol, RegionPreset, RouteRule, RuleAction, RuleMatchType, Setup, XrayGroupPlan,
};

pub const LEAF_UNSUPPORTED_ERR: &str =
    "This server uses a protocol or transport that Leaf doesn't support. Switch to sing-box or Xray.";

/// Returns whether a parsed proxy node can be represented as a Leaf outbound.
pub fn is_leaf_supported(node: &ProxyNode) -> bool {
    let proto_ok = matches!(
        node.protocol,
        ProxyProtocol::Vless
            | ProxyProtocol::Vmess
            | ProxyProtocol::Trojan
            | ProxyProtocol::Shadowsocks
    );
    if !proto_ok {
        return false;
    }

    if node.protocol == ProxyProtocol::Vless && has_non_empty_vless_encryption(&node.raw_uri) {
        return false;
    }

    let net = node.transport.network.trim().to_ascii_lowercase();
    matches!(net.as_str(), "" | "tcp" | "raw" | "ws" | "websocket")
}

fn has_non_empty_vless_encryption(raw_uri: &str) -> bool {
    let Some((_, query)) = raw_uri.split_once('?') else {
        return false;
    };
    let query = query.split('#').next().unwrap_or(query);
    for pair in query.split('&') {
        if let Some((key, val)) = pair.split_once('=') {
            if key.eq_ignore_ascii_case("encryption") {
                let v = val.trim().to_ascii_lowercase();
                if !v.is_empty() && v != "none" {
                    return true;
                }
            }
        }
    }
    false
}

fn extract_dns_ip(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| trimmed.strip_prefix("tls://"))
        .or_else(|| trimmed.strip_prefix("quic://"))
        .or_else(|| trimmed.strip_prefix("udp://"))
        .or_else(|| trimmed.strip_prefix("tcp://"))
        .unwrap_or(trimmed);
    let host_port = without_scheme.split('/').next().unwrap_or(without_scheme);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or(host_port)
    } else if host_port.matches(':').count() == 1 {
        host_port.split(':').next().unwrap_or(host_port)
    } else {
        host_port
    };
    let host = host.trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

fn leaf_log_level(level: &CoreLogLevel) -> &'static str {
    match level {
        CoreLogLevel::Trace => "trace",
        CoreLogLevel::Debug => "debug",
        CoreLogLevel::Info => "info",
        CoreLogLevel::Warn => "warn",
        CoreLogLevel::Error => "error",
    }
}

/// Builds Leaf JSON outbound(s) for a single proxy node.
/// The outer outbound is always tagged with `outer_tag`.
pub fn build_leaf_node_outbounds(
    outer_tag: &str,
    node: &ProxyNode,
    allow_insecure: bool,
) -> Result<Vec<Value>, String> {
    if !is_leaf_supported(node) {
        return Err(format!("{}: {}", node.name, LEAF_UNSUPPORTED_ERR));
    }

    let mut components: Vec<Value> = Vec::new();
    let mut actors: Vec<String> = Vec::new();

    if node.protocol == ProxyProtocol::Shadowsocks {
        let method = node
            .method
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or("aes-256-gcm");
        return Ok(vec![json!({
            "tag": outer_tag,
            "protocol": "shadowsocks",
            "settings": {
                "address": node.server,
                "port": node.port,
                "method": method,
                "password": node.uuid_or_password,
            }
        })]);
    }

    // Security layer (Reality or TLS) — outermost in Leaf's chain actor list.
    let reality_pk = node
        .tls
        .reality_public_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(public_key) = reality_pk {
        let reality_tag = format!("{outer_tag}-reality");
        let sni = node
            .tls
            .server_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&node.server);
        let mut settings = json!({
            "serverName": sni,
            "publicKey": public_key,
        });
        if let Some(sid) = node
            .tls
            .reality_short_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            settings["shortId"] = json!(sid);
        }
        components.push(json!({
            "tag": reality_tag,
            "protocol": "reality",
            "settings": settings,
        }));
        actors.push(reality_tag);
    } else if node.tls.enabled {
        let tls_tag = format!("{outer_tag}-tls");
        let sni = node
            .tls
            .server_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&node.server);
        let mut settings = json!({
            "serverName": sni,
            "insecure": allow_insecure || node.tls.insecure,
        });
        if !node.tls.alpn.is_empty() {
            settings["alpn"] = json!(node.tls.alpn);
        }
        components.push(json!({
            "tag": tls_tag,
            "protocol": "tls",
            "settings": settings,
        }));
        actors.push(tls_tag);
    }

    // Transport layer (WebSocket).
    let net = node.transport.network.trim().to_ascii_lowercase();
    if matches!(net.as_str(), "ws" | "websocket") {
        let ws_tag = format!("{outer_tag}-ws");
        let mut settings = serde_json::Map::new();
        let path = node
            .transport
            .path
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or("/");
        settings.insert("path".to_string(), json!(path));
        if let Some(host) = node
            .transport
            .host
            .as_deref()
            .filter(|h| !h.trim().is_empty())
            .or_else(|| {
                node.tls
                    .server_name
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
            })
        {
            let mut headers = HashMap::new();
            headers.insert("Host".to_string(), host.to_string());
            settings.insert("headers".to_string(), json!(headers));
        }
        components.push(json!({
            "tag": ws_tag,
            "protocol": "websocket",
            "settings": Value::Object(settings),
        }));
        actors.push(ws_tag);
    }

    // Core protocol layer.
    let core_tag = if actors.is_empty() {
        outer_tag.to_string()
    } else {
        format!("{outer_tag}-core")
    };

    let core_outbound = match node.protocol {
        ProxyProtocol::Vless => json!({
            "tag": core_tag,
            "protocol": "vless",
            "settings": {
                "address": node.server,
                "port": node.port,
                "uuid": node.uuid_or_password,
            }
        }),
        ProxyProtocol::Vmess => json!({
            "tag": core_tag,
            "protocol": "vmess",
            "settings": {
                "address": node.server,
                "port": node.port,
                "uuid": node.uuid_or_password,
                "security": node
                    .method
                    .as_deref()
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or("auto"),
            }
        }),
        ProxyProtocol::Trojan => json!({
            "tag": core_tag,
            "protocol": "trojan",
            "settings": {
                "address": node.server,
                "port": node.port,
                "password": node.uuid_or_password,
            }
        }),
        _ => unreachable!("checked by is_leaf_supported"),
    };

    if actors.is_empty() {
        return Ok(vec![core_outbound]);
    }

    actors.push(core_tag);
    let mut outbounds = vec![json!({
        "tag": outer_tag,
        "protocol": "chain",
        "settings": {
            "actors": actors,
        }
    })];
    outbounds.extend(components);
    outbounds.push(core_outbound);
    Ok(outbounds)
}

fn action_to_leaf_target(action: &RuleAction) -> &'static str {
    match action {
        RuleAction::Proxy => "proxy",
        RuleAction::Direct => "direct",
        RuleAction::Block => "block",
    }
}

fn build_leaf_rules(rules: &[RouteRule], settings: &AppSettings) -> Vec<Value> {
    let mut out = Vec::new();

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let value = rule.value.trim();
        if value.is_empty() {
            continue;
        }
        let target = action_to_leaf_target(&rule.action);
        let obj = match rule.match_type {
            RuleMatchType::Domain => json!({ "domain": [value], "target": target }),
            RuleMatchType::DomainSuffix => json!({ "domainSuffix": [value], "target": target }),
            RuleMatchType::DomainKeyword => json!({ "domainKeyword": [value], "target": target }),
            RuleMatchType::IpCidr => json!({ "ip": [value], "target": target }),
            RuleMatchType::Port => {
                let range = if value.contains('-') {
                    value.to_string()
                } else {
                    format!("{value}-{value}")
                };
                json!({ "portRange": [range], "target": target })
            }
            RuleMatchType::ProcessName | RuleMatchType::ProcessPath => {
                json!({ "processName": [value], "target": target })
            }
        };
        out.push(obj);
    }

    if settings.bypass_lan || matches!(settings.region_preset, RegionPreset::BypassLan) {
        out.push(json!({
            "ip": [
                "10.0.0.0/8",
                "127.0.0.0/8",
                "169.254.0.0/16",
                "172.16.0.0/12",
                "192.168.0.0/16",
                "::1/128",
                "fc00::/7",
                "fe80::/10"
            ],
            "target": "direct",
        }));
    }

    out
}

/// Generates a Leaf JSON configuration for a single setup.
#[allow(clippy::too_many_arguments)]
pub fn generate_leaf_config(
    profile: &Profile,
    _all_profiles: &[Profile],
    settings: &AppSettings,
    rules: &[RouteRule],
    preferred_node: Option<&ProxyNode>,
    group_plan: Option<&XrayGroupPlan>,
    _group_plans: &[GroupPlan],
    _active_group_id: Option<&str>,
) -> Result<Value, String> {
    let mut dns_servers: Vec<String> = Vec::new();
    for raw in [&settings.remote_dns, &settings.direct_dns] {
        if let Some(ip) = extract_dns_ip(raw) {
            if ip.parse::<std::net::IpAddr>().is_ok() && !dns_servers.contains(&ip) {
                dns_servers.push(ip);
            }
        }
    }
    if dns_servers.is_empty() {
        dns_servers.push("1.1.1.1".to_string());
        dns_servers.push("8.8.8.8".to_string());
    }

    let listen_host = if settings.allow_lan {
        let host = settings.proxy_listen_host.trim();
        if host.is_empty() {
            "0.0.0.0".to_string()
        } else {
            host.to_string()
        }
    } else {
        "127.0.0.1".to_string()
    };

    let mut inbounds: Vec<Value> = Vec::new();
    if settings.proxy_mode == ProxyMode::Tun {
        inbounds.push(json!({
            "tag": "tun-in",
            "protocol": "tun",
            "settings": {
                "auto": true,
                "mtu": settings.tun_mtu,
                "dnsServers": dns_servers,
            }
        }));
    }
    inbounds.push(json!({
        "tag": "socks-in",
        "address": listen_host,
        "port": settings.mixed_port,
        "protocol": "socks",
    }));
    if settings.http_port != 0 && settings.http_port != settings.mixed_port {
        inbounds.push(json!({
            "tag": "http-in",
            "address": listen_host,
            "port": settings.http_port,
            "protocol": "http",
        }));
    }

    // Build proxy outbound(s).
    let mut outbounds: Vec<Value> = Vec::new();
    let use_failover = match group_plan {
        Some(gp) => matches!(gp.kind, GroupKind::UrlTest | GroupKind::Fallback),
        None => preferred_node.is_none() && settings.auto_select,
    };

    let candidate_nodes: Vec<&ProxyNode> = if let Some(gp) = group_plan {
        if let Some(active) = gp.active_node.as_ref().filter(|n| is_leaf_supported(n)) {
            if use_failover {
                let mut list: Vec<&ProxyNode> = gp
                    .members
                    .iter()
                    .filter(|n| is_leaf_supported(n))
                    .collect();
                if list.is_empty() {
                    list.push(active);
                }
                list
            } else {
                vec![active]
            }
        } else {
            gp.members.iter().filter(|n| is_leaf_supported(n)).collect()
        }
    } else if let Some(node) = preferred_node {
        if !is_leaf_supported(node) {
            return Err(format!("{}: {}", node.name, LEAF_UNSUPPORTED_ERR));
        }
        vec![node]
    } else if settings.auto_select {
        profile
            .nodes
            .iter()
            .filter(|n| is_leaf_supported(n))
            .collect()
    } else {
        let picked = profile
            .active_node_id
            .as_ref()
            .and_then(|id| profile.nodes.iter().find(|n| &n.id == id))
            .filter(|n| is_leaf_supported(n))
            .or_else(|| profile.nodes.iter().find(|n| is_leaf_supported(n)));
        picked.into_iter().collect()
    };

    if candidate_nodes.is_empty() {
        return Err(
            "No Leaf-compatible servers found in this profile. Switch to sing-box or Xray."
                .to_string(),
        );
    }

    if use_failover && candidate_nodes.len() > 1 {
        let cap = if settings.max_active_servers > 0 {
            settings.max_active_servers as usize
        } else {
            16
        };
        let mut actors: Vec<String> = Vec::new();
        let mut member_outbounds: Vec<Value> = Vec::new();
        for (idx, node) in candidate_nodes.into_iter().take(cap).enumerate() {
            let tag = format!("node-{idx}");
            let obs = build_leaf_node_outbounds(&tag, node, settings.allow_insecure)?;
            actors.push(tag);
            member_outbounds.extend(obs);
        }
        outbounds.push(json!({
            "tag": "proxy",
            "protocol": "failover",
            "settings": {
                "actors": actors,
                "healthCheck": true,
                "checkInterval": settings.url_test_interval_secs.max(30),
                "healthCheckTimeout": (settings.latency_test_timeout_ms / 1000).max(2),
            }
        }));
        outbounds.extend(member_outbounds);
    } else {
        let obs = build_leaf_node_outbounds("proxy", candidate_nodes[0], settings.allow_insecure)?;
        outbounds.extend(obs);
    }

    // In Leaf, the first outbound is the default when no rule matches.
    outbounds.push(json!({
        "tag": "direct",
        "protocol": "direct",
    }));
    outbounds.push(json!({
        "tag": "block",
        "protocol": "drop",
    }));

    let leaf_rules = build_leaf_rules(rules, settings);

    Ok(json!({
        "log": {
            "level": leaf_log_level(&settings.core_log_level),
            "output": "console",
        },
        "dns": {
            "servers": dns_servers,
        },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "router": {
            "domainResolve": settings.resolve_destination,
            "rules": leaf_rules,
        }
    }))
}

/// Placeholder graph compiler for Leaf. Returns `Ok(None)` when the setup is
/// not wired into the routing graph so the standard profile/group generator
/// handles it.
pub fn compile_graph_to_leaf(
    graph: &RoutingGraph,
    setup: &Setup,
    _profiles: &[Profile],
    _groups: &[ProxyGroup],
    _settings: &AppSettings,
) -> Result<Option<(Value, HashSet<String>)>, String> {
    let setup_in_graph = graph.nodes.iter().any(|node| {
        matches!(
            &node.data,
            crate::graph::GraphNodeData::Setup { setup_id, .. } if setup_id == &setup.id
        )
    });
    if !setup_in_graph {
        return Ok(None);
    }
    Err("Graph routing is not yet supported on Leaf. Switch to sing-box or Xray, or remove this setup from the graph.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{TlsSettings, TransportSettings};

    fn sample_node(protocol: ProxyProtocol, network: &str, tls: bool) -> ProxyNode {
        ProxyNode {
            id: "n1".into(),
            name: "Test Node".into(),
            protocol,
            server: "example.com".into(),
            port: 443,
            uuid_or_password: "11111111-2222-3333-4444-555555555555".into(),
            method: Some("aes-256-gcm".into()),
            flow: None,
            obfs: None,
            obfs_password: None,
            congestion_control: None,
            transport: TransportSettings {
                network: network.into(),
                path: Some("/ws".into()),
                host: Some("cdn.example.com".into()),
                service_name: None,
            },
            tls: TlsSettings {
                enabled: tls,
                server_name: Some("sni.example.com".into()),
                insecure: false,
                alpn: vec!["h2".into()],
                fingerprint: None,
                reality_public_key: None,
                reality_short_id: None,
            },
            raw_uri: String::new(),
            latency_ms: None,
            speed_mbps: None,
            upload_mbps: None,
            last_error: None,
            country_code: None,
        }
    }

    #[test]
    fn supports_leaf_protocols_and_rejects_others() {
        assert!(is_leaf_supported(&sample_node(ProxyProtocol::Shadowsocks, "tcp", false)));
        assert!(is_leaf_supported(&sample_node(ProxyProtocol::Trojan, "tcp", true)));
        assert!(is_leaf_supported(&sample_node(ProxyProtocol::Vmess, "ws", true)));
        assert!(is_leaf_supported(&sample_node(ProxyProtocol::Vless, "ws", true)));
        assert!(!is_leaf_supported(&sample_node(ProxyProtocol::Hysteria2, "udp", true)));
        assert!(!is_leaf_supported(&sample_node(ProxyProtocol::Tuic, "udp", true)));
        assert!(!is_leaf_supported(&sample_node(ProxyProtocol::Wireguard, "udp", false)));
        assert!(!is_leaf_supported(&sample_node(ProxyProtocol::Vless, "grpc", true)));
    }

    #[test]
    fn builds_chain_for_tls_ws_vmess_in_outer_to_inner_order() {
        let node = sample_node(ProxyProtocol::Vmess, "ws", true);
        let obs = build_leaf_node_outbounds("proxy", &node, false).unwrap();
        assert_eq!(obs[0]["protocol"], "chain");
        assert_eq!(
            obs[0]["settings"]["actors"],
            json!(["proxy-tls", "proxy-ws", "proxy-core"])
        );
        assert_eq!(obs[1]["protocol"], "tls");
        assert_eq!(obs[2]["protocol"], "websocket");
        assert_eq!(obs[3]["protocol"], "vmess");
    }

    #[test]
    fn generates_valid_leaf_config_with_first_outbound_as_proxy() {
        let profile = Profile {
            id: "p1".into(),
            name: "Sub".into(),
            url: None,
            nodes: vec![sample_node(ProxyProtocol::Shadowsocks, "tcp", false)],
            active_node_id: Some("n1".into()),
            subscription_info: None,
            last_updated: String::new(),
            auto_update_hours: 0,
        };
        let settings = AppSettings::default();
        let cfg = generate_leaf_config(&profile, &[], &settings, &[], None, None, &[], None).unwrap();
        assert_eq!(cfg["outbounds"][0]["tag"], "proxy");
        assert_eq!(cfg["inbounds"][0]["protocol"], "socks");
        assert_eq!(cfg["dns"]["servers"], json!(["1.1.1.1"]));
    }
}
