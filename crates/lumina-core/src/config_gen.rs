use serde_json::{json, Value};

use crate::groups::group_tag;
use crate::models::{
    AppSettings, ChainMode, ChainStatus, CoreLogLevel, GroupKind, GroupPlan, Ipv6Mode, MuxProtocol,
    Profile, ProxyMode, ProxyNode, ProxyProtocol, RegionPreset, RouteRule, RuleAction,
    RuleMatchType, TunStack, WarpConfig,
};

/// The address the proxy of a setup listens on. Sharing the proxy with the
/// network has to be switched on in the settings: without it the address is
/// the loopback, so the proxy never reaches the network by accident. The host
/// that comes with it is the address of the setup, or the one of the settings
/// when the setup has none.
pub fn effective_listen_addr(allow_lan: bool, host: &str) -> String {
    if !allow_lan {
        return "127.0.0.1".to_string();
    }
    let host = host.trim();
    if host.is_empty() {
        return "0.0.0.0".to_string();
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        host.to_string()
    } else {
        "127.0.0.1".to_string()
    }
}

pub(crate) fn ipv6_strategy_str(mode: &Ipv6Mode) -> &'static str {
    match mode {
        Ipv6Mode::Disable => "ipv4_only",
        Ipv6Mode::PreferIpv4 => "prefer_ipv4",
        Ipv6Mode::PreferIpv6 => "prefer_ipv6",
        Ipv6Mode::Ipv6Only => "ipv6_only",
    }
}

pub(crate) fn core_log_level_str(level: &CoreLogLevel) -> &'static str {
    match level {
        CoreLogLevel::Trace => "trace",
        CoreLogLevel::Debug => "debug",
        CoreLogLevel::Info => "info",
        CoreLogLevel::Warn => "warn",
        CoreLogLevel::Error => "error",
    }
}

fn mux_protocol_str(proto: &MuxProtocol) -> &'static str {
    match proto {
        MuxProtocol::H2mux => "h2mux",
        MuxProtocol::Smux => "smux",
        MuxProtocol::Yamux => "yamux",
    }
}

pub(crate) fn tun_stack_str(stack: &TunStack) -> &'static str {
    match stack {
        TunStack::System => "system",
        TunStack::Gvisor => "gvisor",
        TunStack::Mixed => "mixed",
    }
}

pub fn node_tag(node: &ProxyNode) -> String {
    format!("node-{}", node.id)
}

fn sanitize_url_path(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < bytes.len() {
        let ch = path[i..].chars().next().unwrap();
        if ch == '%' {
            let valid_escape = i + 2 < bytes.len()
                && bytes[i + 1].is_ascii_hexdigit()
                && bytes[i + 2].is_ascii_hexdigit();
            if valid_escape {
                out.push('%');
            } else {
                // sing-box parses transport paths as URLs and rejects bare '%'.
                out.push_str("%25");
            }
        } else {
            out.push(ch);
        }
        i += ch.len_utf8();
    }
    out
}

pub(crate) const SINGBOX_VLESS_ENC_ERR: &str =
    "Uses VLESS encryption, which sing-box doesn't support. Switch the core to Xray or PattCore.";

/// Returns whether sing-box supports the given node's protocol/encryption options.
pub(crate) fn is_singbox_supported(node: &ProxyNode) -> bool {
    !(node.protocol == ProxyProtocol::Vless
        && node
            .method
            .as_deref()
            .is_some_and(|m| !m.is_empty() && !m.eq_ignore_ascii_case("none")))
}

fn is_supported_singbox_utls_fp(fp: &str) -> bool {
    matches!(
        fp,
        "chrome"
            | "firefox"
            | "edge"
            | "safari"
            | "360"
            | "qq"
            | "ios"
            | "android"
            | "random"
            | "randomized"
    )
}

fn build_transport(node: &ProxyNode) -> Option<Value> {
    match node.transport.network.as_str() {
        "ws" => {
            let mut ws = json!({ "type": "ws" });
            if let Some(path) = &node.transport.path {
                ws["path"] = json!(sanitize_url_path(path));
            }
            if let Some(host) = &node.transport.host {
                ws["headers"] = json!({ "Host": host });
            }
            Some(ws)
        }
        "grpc" => {
            let mut grpc = json!({ "type": "grpc" });
            if let Some(svc) = &node.transport.service_name {
                grpc["service_name"] = json!(svc);
            }
            Some(grpc)
        }
        "http" | "h2" => {
            let mut http = json!({ "type": "http" });
            if let Some(path) = &node.transport.path {
                http["path"] = json!(sanitize_url_path(path));
            }
            if let Some(host) = &node.transport.host {
                http["host"] = json!([host]);
            }
            Some(http)
        }
        "httpupgrade" => {
            let mut hu = json!({ "type": "httpupgrade" });
            if let Some(path) = &node.transport.path {
                hu["path"] = json!(sanitize_url_path(path));
            }
            if let Some(host) = &node.transport.host {
                hu["host"] = json!(host);
            }
            Some(hu)
        }
        _ => None,
    }
}

fn build_tls(node: &ProxyNode, settings: &AppSettings) -> Option<Value> {
    if !node.tls.enabled {
        return None;
    }
    let mut tls = json!({
        "enabled": true,
        "insecure": node.tls.insecure || settings.allow_insecure,
    });
    if let Some(sni) = &node.tls.server_name {
        if !sni.is_empty() {
            tls["server_name"] = json!(sni);
        }
    }
    if !node.tls.alpn.is_empty() {
        tls["alpn"] = json!(node.tls.alpn);
    }
    let reality_pbk = node
        .tls
        .reality_public_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let fingerprint = node
        .tls
        .fingerprint
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && is_supported_singbox_utls_fp(s))
        // sing-box rejects reality outbounds unless uTLS is enabled.
        .or_else(|| reality_pbk.map(|_| "chrome".to_string()));
    if let Some(fp) = fingerprint {
        tls["utls"] = json!({
            "enabled": true,
            "fingerprint": fp
        });
    }
    if let Some(pbk) = reality_pbk {
        tls["reality"] = json!({
            "enabled": true,
            "public_key": pbk,
            "short_id": node.tls.reality_short_id.clone().unwrap_or_default()
        });
    }
    if settings.tls_fragment {
        tls["fragment"] = json!(true);
        tls["fragment_fallback_delay"] = json!("500ms");
    }
    Some(tls)
}

pub(crate) fn build_node_outbound(node: &ProxyNode, settings: &AppSettings) -> Value {
    let tag = node_tag(node);
    let mut out = match node.protocol {
        ProxyProtocol::Vless => {
            let mut obj = json!({
                "type": "vless",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "uuid": node.uuid_or_password,
            });
            if let Some(flow) = &node.flow {
                if !flow.is_empty() {
                    obj["flow"] = json!(flow);
                }
            }
            if let Some(transport) = build_transport(node) {
                obj["transport"] = transport;
            }
            if let Some(tls) = build_tls(node, settings) {
                obj["tls"] = tls;
            }
            obj
        }
        ProxyProtocol::Vmess => {
            let mut obj = json!({
                "type": "vmess",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "uuid": node.uuid_or_password,
                "security": node.method.clone().unwrap_or_else(|| "auto".to_string()),
                "alter_id": 0,
            });
            if let Some(transport) = build_transport(node) {
                obj["transport"] = transport;
            }
            if let Some(tls) = build_tls(node, settings) {
                obj["tls"] = tls;
            }
            obj
        }
        ProxyProtocol::Trojan => {
            let mut obj = json!({
                "type": "trojan",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "password": node.uuid_or_password,
            });
            if let Some(transport) = build_transport(node) {
                obj["transport"] = transport;
            }
            if let Some(tls) = build_tls(node, settings) {
                obj["tls"] = tls;
            }
            obj
        }
        ProxyProtocol::Shadowsocks => {
            json!({
                "type": "shadowsocks",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "method": node.method.clone().unwrap_or_else(|| "aes-256-gcm".to_string()),
                "password": node.uuid_or_password,
            })
        }
        ProxyProtocol::Hysteria2 => {
            let mut obj = json!({
                "type": "hysteria2",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "password": node.uuid_or_password,
            });
            if let Some(obfs) = &node.obfs {
                if !obfs.is_empty() {
                    obj["obfs"] = json!({
                        "type": obfs,
                        "password": node.obfs_password.clone().unwrap_or_default()
                    });
                }
            }
            if let Some(tls) = build_tls(node, settings) {
                obj["tls"] = tls;
            }
            obj
        }
        ProxyProtocol::Tuic => {
            let (uuid, password) = match node.uuid_or_password.split_once(':') {
                Some((u, p)) => (u.to_string(), p.to_string()),
                None => (node.uuid_or_password.clone(), String::new()),
            };
            let mut obj = json!({
                "type": "tuic",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "uuid": uuid,
                "password": password,
                "congestion_control": node.congestion_control.clone().unwrap_or_else(|| "bbr".to_string()),
            });
            if let Some(tls) = build_tls(node, settings) {
                obj["tls"] = tls;
            }
            obj
        }
        ProxyProtocol::Wireguard => {
            let peer_pk = node.tls.server_name.as_deref().unwrap_or("");
            let mut ob = json!({
                "type": "wireguard",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "local_address": ["10.0.0.2/32"],
                "private_key": node.uuid_or_password,
            });
            if !peer_pk.is_empty() {
                ob["peer_public_key"] = json!(peer_pk);
            }
            ob
        }
    };

    if settings.enable_mux
        && matches!(
            node.protocol,
            ProxyProtocol::Vless
                | ProxyProtocol::Vmess
                | ProxyProtocol::Trojan
                | ProxyProtocol::Shadowsocks
        )
        && node.flow.as_deref().unwrap_or("").is_empty()
    {
        out["multiplex"] = json!({
            "enabled": true,
            "protocol": mux_protocol_str(&settings.mux_protocol),
            "max_connections": settings.mux_max_connections.max(1),
            "padding": settings.mux_padding
        });
    }

    out
}

pub(crate) fn is_valid_ip_cidr(val: &str) -> bool {
    let trimmed = val.trim();
    if let Ok(_ip) = trimmed.parse::<std::net::IpAddr>() {
        return true;
    }
    let Some((ip_part, prefix_part)) = trimmed.split_once('/') else {
        return false;
    };
    let Ok(ip) = ip_part.parse::<std::net::IpAddr>() else {
        return false;
    };
    let Ok(prefix) = prefix_part.parse::<u8>() else {
        return false;
    };
    match ip {
        std::net::IpAddr::V4(_) => prefix <= 32,
        std::net::IpAddr::V6(_) => prefix <= 128,
    }
}

pub(crate) fn build_dns_server(tag: &str, raw: &str, detour: Option<&str>) -> Value {
    let trimmed = raw.trim();
    let domain_fallback = if tag == "direct-dns" {
        "local-dns"
    } else {
        "direct-dns"
    };
    let mut obj = if trimmed.eq_ignore_ascii_case("local") {
        json!({
            "type": "local",
            "tag": tag
        })
    } else if let Ok(parsed) = url::Url::parse(trimmed) {
        let host = parsed.host_str().unwrap_or("1.1.1.1").to_string();
        match parsed.scheme() {
            "https" => {
                let path = parsed.path();
                let mut o = json!({
                    "type": "https",
                    "tag": tag,
                    "server": host,
                    "server_port": parsed.port().unwrap_or(443),
                    "path": if path.is_empty() { "/dns-query" } else { path }
                });
                if host.parse::<std::net::IpAddr>().is_err() {
                    o["domain_resolver"] = json!(domain_fallback);
                }
                o
            }
            "tls" => {
                let mut o = json!({
                    "type": "tls",
                    "tag": tag,
                    "server": host,
                    "server_port": parsed.port().unwrap_or(853)
                });
                if host.parse::<std::net::IpAddr>().is_err() {
                    o["domain_resolver"] = json!(domain_fallback);
                }
                o
            }
            "tcp" => json!({
                "type": "tcp",
                "tag": tag,
                "server": host,
                "server_port": parsed.port().unwrap_or(53)
            }),
            _ => json!({
                "type": "udp",
                "tag": tag,
                "server": host,
                "server_port": parsed.port().unwrap_or(53)
            }),
        }
    } else {
        json!({
            "type": "udp",
            "tag": tag,
            "server": trimmed
        })
    };

    if let Some(d) = detour {
        if d != "direct" {
            obj["detour"] = json!(d);
        }
    }
    obj
}

pub(crate) fn build_warp_endpoint(tag: &str, warp: &WarpConfig, detour: Option<&str>) -> Value {
    let mut peer = json!({
        "address": warp.endpoint_host,
        "port": warp.endpoint_port,
        "public_key": warp.peer_public_key,
        "allowed_ips": ["0.0.0.0/0", "::/0"]
    });
    if !warp.reserved.is_empty() {
        peer["reserved"] = json!(warp.reserved);
    }

    let mut endpoint = json!({
        "type": "wireguard",
        "tag": tag,
        "address": [warp.address_v4, warp.address_v6],
        "private_key": warp.private_key,
        "peers": [peer],
        "mtu": warp.mtu
    });
    if let Some(d) = detour {
        endpoint["detour"] = json!(d);
    }
    endpoint
}

fn resolve_chain_profile_node<'a>(
    all_profiles: &'a [Profile],
    profile_id: Option<&String>,
    main_profile_id: &str,
) -> Option<&'a ProxyNode> {
    let pid = profile_id?;
    if pid == main_profile_id {
        return None;
    }
    let p = all_profiles.iter().find(|p| &p.id == pid)?;
    p.active_node_id
        .as_ref()
        .and_then(|nid| p.nodes.iter().find(|n| &n.id == nid))
        .or_else(|| p.nodes.first())
}

pub(crate) fn group_outbound(
    tag: &str,
    mut members: Vec<String>,
    preferred: Option<&str>,
    kind: &GroupKind,
    settings: &AppSettings,
    test_url: &str,
) -> Value {
    if let Some(index) = members
        .iter()
        .position(|member| Some(member.as_str()) == preferred)
    {
        members[..=index].rotate_right(1);
    }
    if *kind == GroupKind::Select {
        json!({ "type": "selector", "tag": tag, "default": members[0],
                "outbounds": members, "interrupt_exist_connections": false })
    } else {
        json!({ "type": "urltest", "tag": tag, "outbounds": members, "url": test_url,
                "interval": format!("{}s", settings.url_test_interval_secs.max(30)),
                "tolerance": settings.url_test_tolerance_ms })
    }
}

fn build_chain_group_outbound(
    tag: &str,
    node_prefix: &str,
    detour: Option<&str>,
    plan: &GroupPlan,
    settings: &AppSettings,
    test_url: &str,
    outbounds: &mut Vec<Value>,
) -> bool {
    if plan.members.is_empty() {
        return false;
    }
    let mut hop_tags = Vec::with_capacity(plan.members.len());
    for member in &plan.members {
        let mtag = format!("{node_prefix}{}", node_tag(member));
        let mut ob = build_node_outbound(member, settings);
        ob["tag"] = json!(mtag);
        if let Some(d) = detour {
            ob["detour"] = json!(d);
        }
        outbounds.push(ob);
        hop_tags.push(mtag);
    }
    let preferred = plan
        .default_tag
        .as_ref()
        .map(|tag| format!("{node_prefix}{tag}"));
    outbounds.push(group_outbound(
        tag,
        hop_tags,
        preferred.as_deref(),
        &plan.kind,
        settings,
        test_url,
    ));
    true
}

#[allow(clippy::too_many_arguments)]
fn apply_chain_profile_hop(
    tag: &str,
    node_prefix: &str,
    detour: Option<&str>,
    target_id: Option<&String>,
    main_profile_id: &str,
    all_profiles: &[Profile],
    groups: &[GroupPlan],
    active_group_id: Option<&str>,
    settings: &AppSettings,
    test_url: &str,
    outbounds: &mut Vec<Value>,
) -> bool {
    if let Some(gid) = target_id.and_then(|id| id.strip_prefix("group:")) {
        if active_group_id == Some(gid) {
            return false;
        }
        if let Some(plan) = groups.iter().find(|g| g.id == gid) {
            return build_chain_group_outbound(
                tag,
                node_prefix,
                detour,
                plan,
                settings,
                test_url,
                outbounds,
            );
        }
        return false;
    }
    if let Some(node) = resolve_chain_profile_node(all_profiles, target_id, main_profile_id) {
        let mut ob = build_node_outbound(node, settings);
        ob["tag"] = json!(tag);
        if let Some(d) = detour {
            ob["detour"] = json!(d);
        }
        outbounds.push(ob);
        return true;
    }
    false
}

/// Selects and orders the candidate servers for the automatic best-server pool.
pub(crate) fn select_auto_candidates<'a>(
    nodes: &'a [ProxyNode],
    settings: &AppSettings,
) -> Vec<&'a ProxyNode> {
    let mut candidates: Vec<&ProxyNode> = if let Some(ref cc) = settings.preferred_country {
        let matched: Vec<&ProxyNode> = nodes
            .iter()
            .filter(|n| n.country_code.as_deref() == Some(cc.as_str()))
            .collect();
        if matched.is_empty() {
            nodes.iter().collect()
        } else {
            matched
        }
    } else {
        nodes.iter().collect()
    };

    candidates.sort_by_key(|n| (n.last_error.is_some(), n.latency_ms.unwrap_or(u32::MAX)));

    if settings.max_active_servers > 0 {
        candidates.truncate(settings.max_active_servers as usize);
    }

    candidates
}

pub fn generate_singbox_config(
    profile: &Profile,
    all_profiles: &[Profile],
    settings: &AppSettings,
    rules: &[RouteRule],
    groups: &[GroupPlan],
    active_group_id: Option<&str>,
) -> Value {
    let listen_addr = effective_listen_addr(settings.allow_lan, &settings.proxy_listen_host);

    let mut inbounds = vec![json!({
        "type": "mixed",
        "tag": "mixed-in",
        "listen": listen_addr,
        "listen_port": settings.mixed_port
    })];
    // A mixed inbound already speaks both SOCKS and HTTP. When the HTTP port
    // is the same, a second inbound would try to bind the same socket again.
    if settings.http_port != settings.mixed_port {
        inbounds.push(json!({
            "type": "http",
            "tag": "http-in",
            "listen": listen_addr,
            "listen_port": settings.http_port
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

    let all_node_tags: Vec<String> = profile.nodes.iter().map(node_tag).collect();

    // A group brings its own servers, and those may live in other profiles.
    let test_url = if settings.connection_test_url.trim().is_empty() {
        "http://www.gstatic.com/generate_204"
    } else {
        settings.connection_test_url.trim()
    };
    let mut group_outbounds: Vec<Value> = Vec::new();
    let mut group_tags: Vec<String> = Vec::new();
    let mut group_nodes: Vec<ProxyNode> = Vec::new();
    for plan in groups {
        let tags: Vec<String> = plan.members.iter().map(node_tag).collect();
        if tags.is_empty() {
            continue;
        }
        let tag = group_tag(&plan.id);
        group_outbounds.push(group_outbound(
            &tag,
            tags,
            plan.default_tag.as_deref(),
            &plan.kind,
            settings,
            test_url,
        ));
        group_tags.push(tag);
        let mut known_node_ids: std::collections::HashSet<&str> =
            profile.nodes.iter().map(|n| n.id.as_str()).collect();
        for n in &group_nodes {
            known_node_ids.insert(n.id.as_str());
        }
        let mut new_members = Vec::new();
        for member in &plan.members {
            if known_node_ids.insert(member.id.as_str()) {
                new_members.push(member.clone());
            }
        }
        group_nodes.extend(new_members);
    }

    let mut selector_outbounds = vec!["auto".to_string()];
    selector_outbounds.extend(group_tags.clone());
    selector_outbounds.extend(all_node_tags.clone());
    selector_outbounds.extend(group_nodes.iter().map(node_tag));
    if !selector_outbounds.iter().any(|t| t == "direct") {
        selector_outbounds.push("direct".to_string());
    }

    // Filter candidates for the "auto" (urltest) group by country, latency, and max_active_servers
    let auto_candidates = select_auto_candidates(&profile.nodes, settings);

    let auto_tags: Vec<String> = auto_candidates.into_iter().map(node_tag).collect();

    let default_tag = match active_group_id
        .and_then(|gid| groups.iter().find(|plan| plan.id == gid))
        .map(|plan| group_tag(&plan.id))
        .filter(|tag| group_tags.contains(tag))
    {
        Some(tag) => tag,
        None if settings.auto_select => "auto".to_string(),
        None => profile
            .active_node_id
            .as_ref()
            .and_then(|id| profile.nodes.iter().find(|n| &n.id == id))
            .map(node_tag)
            .or_else(|| all_node_tags.first().cloned())
            .unwrap_or_else(|| "direct".to_string()),
    };

    let mut outbounds = vec![
        json!({
            "type": "selector",
            "tag": "proxy",
            "outbounds": selector_outbounds,
            "default": default_tag
        }),
        json!({
            "type": "urltest",
            "tag": "auto",
            "outbounds": if auto_tags.is_empty() { vec!["direct".to_string()] } else { auto_tags },
            "url": test_url,
            "interval": format!("{}s", settings.url_test_interval_secs.max(30)),
            "tolerance": settings.url_test_tolerance_ms
        }),
    ];
    outbounds.extend(group_outbounds);

    let mut endpoints: Vec<Value> = Vec::new();
    let mut route_final = "proxy".to_string();
    let mut main_detour: Option<String> = None;

    match settings.chain_status {
        ChainStatus::Unblocker => match settings.unblocker_mode {
            ChainMode::Warp => {
                if let Some(warp) = &settings.warp_config {
                    endpoints.push(build_warp_endpoint("unblocker-out", warp, None));
                    main_detour = Some("unblocker-out".to_string());
                }
            }
            ChainMode::Profile => {
                if apply_chain_profile_hop(
                    "unblocker-out",
                    "unblocker-",
                    None,
                    settings.unblocker_profile_id.as_ref(),
                    &profile.id,
                    all_profiles,
                    groups,
                    active_group_id,
                    settings,
                    test_url,
                    &mut outbounds,
                ) {
                    main_detour = Some("unblocker-out".to_string());
                }
            }
        },
        ChainStatus::ExtraSecurity => match settings.extra_security_mode {
            ChainMode::Warp => {
                if let Some(warp) = &settings.warp_config {
                    endpoints.push(build_warp_endpoint(
                        "extra-security-out",
                        warp,
                        Some("proxy"),
                    ));
                    route_final = "extra-security-out".to_string();
                }
            }
            ChainMode::Profile => {
                if apply_chain_profile_hop(
                    "extra-security-out",
                    "extra-security-",
                    Some("proxy"),
                    settings.extra_security_profile_id.as_ref(),
                    &profile.id,
                    all_profiles,
                    groups,
                    active_group_id,
                    settings,
                    test_url,
                    &mut outbounds,
                ) {
                    route_final = "extra-security-out".to_string();
                }
            }
        },
        ChainStatus::None => {}
    }

    for node in profile.nodes.iter().chain(group_nodes.iter()) {
        let mut ob = build_node_outbound(node, settings);
        if let Some(ref d) = main_detour {
            ob["detour"] = json!(d);
        }
        outbounds.push(ob);
    }

    outbounds.push(json!({ "type": "direct", "tag": "direct" }));

    let mut route_rules = vec![
        json!({
            "action": "sniff"
        }),
        json!({
            "protocol": "dns",
            "action": "hijack-dns"
        }),
    ];

    // The rules of the user come before the built-in ones: the tester in
    // the interface reads them in the same order, so the tool and the core
    // agree. The built-in rules are collected and added at the end.
    let mut builtin_rules = Vec::new();

    if settings.bypass_lan && settings.region_preset != RegionPreset::Global {
        builtin_rules.push(json!({
            "ip_is_private": true,
            "outbound": "direct"
        }));
    }

    match settings.region_preset {
        RegionPreset::Iran => {
            builtin_rules.push(json!({
                "domain_suffix": [".ir"],
                "outbound": "direct"
            }));
        }
        RegionPreset::China => {
            builtin_rules.push(json!({
                "domain_suffix": [".cn"],
                "outbound": "direct"
            }));
        }
        RegionPreset::Russia => {
            builtin_rules.push(json!({
                "domain_suffix": [".ru", ".su", ".xn--p1ai"],
                "outbound": "direct"
            }));
        }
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
                if is_valid_ip_cidr(val) {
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
        match rule.action {
            RuleAction::Proxy => obj["outbound"] = json!("proxy"),
            RuleAction::Direct => obj["outbound"] = json!("direct"),
            RuleAction::Block => obj["action"] = json!("reject"),
        }
        route_rules.push(obj);
    }

    // The built-in rules come after the rules of the user.
    route_rules.extend(builtin_rules);

    let mut rule_sets_cfg = Vec::new();
    for rs in settings
        .rule_sets
        .iter()
        .filter(|r| r.enabled && !r.tag.trim().is_empty() && !r.url.trim().is_empty())
    {
        let fmt = if rs.format == "source" {
            "source"
        } else {
            "binary"
        };
        rule_sets_cfg.push(json!({
            "tag": rs.tag.trim(),
            "type": "remote",
            "format": fmt,
            "url": rs.url.trim(),
            "download_detour": "proxy",
            "update_interval": format!("{}h", rs.update_interval_hours.max(1)),
        }));
        let mut rule_obj = json!({ "rule_set": [rs.tag.trim()] });
        match rs.action {
            RuleAction::Proxy => rule_obj["outbound"] = json!("proxy"),
            RuleAction::Direct => rule_obj["outbound"] = json!("direct"),
            RuleAction::Block => rule_obj["action"] = json!("reject"),
        }
        route_rules.push(rule_obj);
    }

    let remote_dns_obj = build_dns_server(
        "remote-dns",
        &settings.remote_dns,
        Some(route_final.as_str()),
    );
    let direct_dns_obj = build_dns_server("direct-dns", &settings.direct_dns, None);
    let mut dns_servers = vec![remote_dns_obj, direct_dns_obj.clone()];
    if direct_dns_obj.get("domain_resolver").is_some() {
        dns_servers.push(json!({
            "type": "local",
            "tag": "local-dns"
        }));
    }

    let mut dns_rules = Vec::new();
    for (idx, dr) in settings
        .dns_rules
        .iter()
        .filter(|d| d.enabled && !d.domain_suffix.trim().is_empty())
        .enumerate()
    {
        let srv = dr.server.trim();
        let target_tag = if srv == "direct" || srv == "direct-dns" {
            "direct-dns".to_string()
        } else if srv.is_empty() || srv == "remote" || srv == "remote-dns" {
            "remote-dns".to_string()
        } else {
            let custom_tag = format!("custom-dns-{idx}");
            dns_servers.push(build_dns_server(
                &custom_tag,
                srv,
                Some(route_final.as_str()),
            ));
            custom_tag
        };
        dns_rules.push(json!({
            "domain_suffix": [dr.domain_suffix.trim()],
            "server": target_tag,
        }));
    }

    let mut dns_config = json!({
        "servers": dns_servers,
        "final": "remote-dns",
        "strategy": ipv6_strategy_str(&settings.ipv6_mode),
        "independent_cache": settings.independent_dns_cache
    });
    if !dns_rules.is_empty() {
        dns_config["rules"] = json!(dns_rules);
    }

    let mut route_obj = json!({
        "rules": route_rules,
        "auto_detect_interface": true,
        "default_domain_resolver": "direct-dns",
        "final": route_final
    });
    if !rule_sets_cfg.is_empty() {
        route_obj["rule_set"] = json!(rule_sets_cfg);
    }

    let mut cfg = json!({
        "log": {
            "level": core_log_level_str(&settings.core_log_level),
            "timestamp": true
        },
        "dns": dns_config,
        "inbounds": inbounds,
        "outbounds": outbounds,
        "route": route_obj,
        "experimental": {
            "clash_api": {
                "external_controller": format!("127.0.0.1:{}", settings.clash_api_port)
            }
        }
    });

    if !endpoints.is_empty() {
        cfg["endpoints"] = json!(endpoints);
    }

    cfg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{TlsSettings, TransportSettings};

    fn sample_profile() -> Profile {
        Profile {
            id: "p1".into(),
            name: "Test".into(),
            url: None,
            nodes: vec![
                ProxyNode {
                    id: "n1".into(),
                    name: "VLESS Reality".into(),
                    protocol: ProxyProtocol::Vless,
                    server: "1.2.3.4".into(),
                    port: 443,
                    uuid_or_password: "uuid-1".into(),
                    method: None,
                    flow: Some("xtls-rprx-vision".into()),
                    obfs: None,
                    obfs_password: None,
                    congestion_control: None,
                    transport: TransportSettings {
                        network: "tcp".into(),
                        ..Default::default()
                    },
                    tls: TlsSettings {
                        enabled: true,
                        server_name: Some("www.google.com".into()),
                        insecure: false,
                        alpn: vec![],
                        fingerprint: Some("chrome".into()),
                        reality_public_key: Some("pbk123".into()),
                        reality_short_id: Some("ab12".into()),
                    },
                    raw_uri: "vless://...".into(),
                    latency_ms: None,
                    speed_mbps: None,
                    upload_mbps: None,
                    last_error: None,
                    country_code: Some("DE".into()),
                },
                ProxyNode {
                    id: "n2".into(),
                    name: "Hy2".into(),
                    protocol: ProxyProtocol::Hysteria2,
                    server: "5.6.7.8".into(),
                    port: 8443,
                    uuid_or_password: "pwd".into(),
                    method: None,
                    flow: None,
                    obfs: Some("salamander".into()),
                    obfs_password: Some("opwd".into()),
                    congestion_control: None,
                    transport: TransportSettings {
                        network: "udp".into(),
                        ..Default::default()
                    },
                    tls: TlsSettings {
                        enabled: true,
                        server_name: Some("hy.example.com".into()),
                        insecure: true,
                        ..Default::default()
                    },
                    raw_uri: "hy2://...".into(),
                    latency_ms: None,
                    speed_mbps: None,
                    upload_mbps: None,
                    last_error: None,
                    country_code: Some("NL".into()),
                },
            ],
            active_node_id: Some("n1".into()),
            subscription_info: None,
            last_updated: "2026-12-03T00:00:00Z".into(),
            auto_update_hours: 0,
        }
    }

    #[test]
    fn generates_valid_singbox_config() {
        let profile = sample_profile();
        let settings = AppSettings {
            region_preset: RegionPreset::Iran,
            auto_select: false,
            ..Default::default()
        };
        let rules = vec![RouteRule {
            id: "r1".into(),
            enabled: true,
            match_type: RuleMatchType::DomainSuffix,
            value: "ads.example.com".into(),
            action: RuleAction::Block,
            note: None,
        }];

        let cfg = generate_singbox_config(
            &profile,
            std::slice::from_ref(&profile),
            &settings,
            &rules,
            &[],
            None,
        );
        assert_eq!(cfg["inbounds"].as_array().unwrap().len(), 1);
        assert_eq!(cfg["inbounds"][0]["type"], "mixed");
        assert_eq!(cfg["dns"]["servers"][0]["type"], "https");
        assert_eq!(cfg["dns"]["servers"][1]["type"], "udp");
        assert_eq!(cfg["route"]["default_domain_resolver"], "direct-dns");
        assert_eq!(cfg["route"]["rules"][0]["action"], "sniff");
        assert_eq!(cfg["route"]["rules"][1]["action"], "hijack-dns");
        let outbounds = cfg["outbounds"].as_array().unwrap();
        assert_eq!(outbounds[0]["tag"], "proxy");
        assert_eq!(outbounds[0]["default"], "node-n1");
        assert_eq!(outbounds[2]["type"], "vless");
        assert_eq!(outbounds[2]["tls"]["insecure"], false);
        assert_eq!(outbounds[2]["tls"]["reality"]["public_key"], "pbk123");
        assert_eq!(outbounds[3]["type"], "hysteria2");
        assert_eq!(outbounds[3]["obfs"]["type"], "salamander");
        assert_eq!(
            cfg["experimental"]["clash_api"]["external_controller"],
            "127.0.0.1:16756"
        );
    }

    #[test]
    fn defaults_reality_utls_fingerprint_to_chrome_when_missing() {
        let mut profile = sample_profile();
        for missing in [None, Some(String::new()), Some("  ".into())] {
            profile.nodes[0].tls.fingerprint = missing;
            let cfg = generate_singbox_config(
                &profile,
                std::slice::from_ref(&profile),
                &AppSettings::default(),
                &[],
                &[],
                None,
            );
            let node = cfg["outbounds"]
                .as_array()
                .unwrap()
                .iter()
                .find(|ob| ob["tag"] == "node-n1")
                .unwrap();
            assert_eq!(node["tls"]["reality"]["enabled"], true);
            assert_eq!(node["tls"]["utls"]["enabled"], true);
            assert_eq!(node["tls"]["utls"]["fingerprint"], "chrome");
        }
    }

    #[test]
    fn omits_utls_for_plain_tls_without_fingerprint() {
        let profile = sample_profile();
        let cfg = generate_singbox_config(
            &profile,
            std::slice::from_ref(&profile),
            &AppSettings::default(),
            &[],
            &[],
            None,
        );
        let node = cfg["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|ob| ob["tag"] == "node-n2")
            .unwrap();
        assert_eq!(node["tls"]["enabled"], true);
        assert!(node["tls"].get("utls").is_none());
    }

    #[test]
    fn escapes_bare_percent_in_ws_path_while_keeping_valid_escapes() {
        assert_eq!(
            sanitize_url_path("/%------MTMVPN--?ed=2560"),
            "/%25------MTMVPN--?ed=2560"
        );
        assert_eq!(sanitize_url_path("/api%20v1/%2Fws?x=%"), "/api%20v1/%2Fws?x=%25");
        assert_eq!(sanitize_url_path("/%2g/test"), "/%252g/test");

        let mut profile = sample_profile();
        profile.nodes[0].transport.network = "ws".into();
        profile.nodes[0].transport.path = Some("/%------MTMVPN--?ed=2560".into());
        let cfg = generate_singbox_config(
            &profile,
            std::slice::from_ref(&profile),
            &AppSettings::default(),
            &[],
            &[],
            None,
        );
        let node = cfg["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|ob| ob["tag"] == "node-n1")
            .unwrap();
        assert_eq!(node["transport"]["path"], "/%25------MTMVPN--?ed=2560");
    }

    #[test]
    fn drops_unsupported_singbox_utls_fingerprint_and_falls_back_for_reality() {
        let mut profile = sample_profile();
        profile.nodes[0].tls.fingerprint = Some("unsafe".into());
        profile.nodes[1].tls.fingerprint = Some("unsafe".into());
        let cfg = generate_singbox_config(
            &profile,
            std::slice::from_ref(&profile),
            &AppSettings::default(),
            &[],
            &[],
            None,
        );
        let outbounds = cfg["outbounds"].as_array().unwrap();
        let reality = outbounds.iter().find(|ob| ob["tag"] == "node-n1").unwrap();
        assert_eq!(reality["tls"]["utls"]["fingerprint"], "chrome");
        let plain = outbounds.iter().find(|ob| ob["tag"] == "node-n2").unwrap();
        assert!(plain["tls"].get("utls").is_none());
    }

    #[test]
    fn shares_one_mixed_inbound_when_socks_and_http_use_the_same_port() {
        let profile = sample_profile();
        let settings = AppSettings {
            mixed_port: 12334,
            http_port: 12334,
            ..Default::default()
        };
        let cfg = generate_singbox_config(&profile, &[], &settings, &[], &[], None);
        let inbounds = cfg["inbounds"].as_array().unwrap();
        assert_eq!(inbounds.len(), 1);
        assert_eq!(inbounds[0]["type"], "mixed");
        assert_eq!(inbounds[0]["tag"], "mixed-in");
        assert_eq!(inbounds[0]["listen_port"], 12334);
    }

    #[test]
    fn generates_extra_security_and_unblocker_warp_chains() {
        let profile = sample_profile();
        let warp = WarpConfig {
            private_key: "priv".into(),
            public_key: "pub".into(),
            peer_public_key: "peer".into(),
            address_v4: "172.16.0.2/32".into(),
            address_v6: "2606:4700::1/128".into(),
            endpoint_host: "162.159.192.1".into(),
            endpoint_port: 2408,
            reserved: vec![1, 2, 3],
            mtu: 1280,
        };

        let extra_settings = AppSettings {
            chain_status: ChainStatus::ExtraSecurity,
            extra_security_mode: ChainMode::Warp,
            warp_config: Some(warp.clone()),
            ..Default::default()
        };
        let extra_cfg = generate_singbox_config(&profile, &[], &extra_settings, &[], &[], None);
        assert_eq!(extra_cfg["route"]["final"], "extra-security-out");
        assert_eq!(extra_cfg["endpoints"][0]["tag"], "extra-security-out");
        assert_eq!(extra_cfg["endpoints"][0]["detour"], "proxy");

        let unblocker_settings = AppSettings {
            chain_status: ChainStatus::Unblocker,
            unblocker_mode: ChainMode::Warp,
            warp_config: Some(warp),
            ..Default::default()
        };
        let unblocker_cfg =
            generate_singbox_config(&profile, &[], &unblocker_settings, &[], &[], None);
        assert_eq!(unblocker_cfg["route"]["final"], "proxy");
        assert_eq!(unblocker_cfg["endpoints"][0]["tag"], "unblocker-out");
        assert!(unblocker_cfg["endpoints"][0].get("detour").is_none());
        assert_eq!(unblocker_cfg["outbounds"][2]["detour"], "unblocker-out");
    }

    #[test]
    fn filters_auto_group_by_country_and_limit() {
        let profile = sample_profile();
        let settings = AppSettings {
            auto_select: true,
            preferred_country: Some("NL".into()),
            max_active_servers: 1,
            ..Default::default()
        };
        let cfg = generate_singbox_config(&profile, &[], &settings, &[], &[], None);
        let outbounds = cfg["outbounds"].as_array().unwrap();
        assert_eq!(outbounds[0]["default"], "auto");
        assert_eq!(outbounds[1]["outbounds"], json!(["node-n2"]));
    }

    #[test]
    fn adds_a_group_outbound_and_points_the_proxy_at_it() {
        let profile = sample_profile();
        let settings = AppSettings {
            auto_select: true,
            ..Default::default()
        };
        let plan = GroupPlan {
            id: "g1".into(),
            name: "My group".into(),
            kind: GroupKind::Select,
            members: vec![profile.nodes[1].clone()],
            default_tag: Some("node-n2".into()),
            managed: true,
        };
        let cfg = generate_singbox_config(&profile, &[], &settings, &[], &[plan], Some("g1"));
        let outbounds = cfg["outbounds"].as_array().unwrap();

        assert_eq!(outbounds[0]["default"], "group-g1");
        let group = outbounds
            .iter()
            .find(|o| o["tag"] == "group-g1")
            .expect("group outbound");
        assert_eq!(group["type"], "selector");
        assert_eq!(group["outbounds"], json!(["node-n2"]));
        assert_eq!(group["default"], "node-n2");
        assert!(outbounds.iter().any(|o| o["tag"] == "node-n2"));
    }

    #[test]
    fn a_url_test_group_picks_the_fastest_server() {
        let profile = sample_profile();
        let settings = AppSettings::default();
        let plan = GroupPlan {
            id: "g2".into(),
            name: "Fastest".into(),
            kind: GroupKind::UrlTest,
            members: profile.nodes.clone(),
            default_tag: None,
            managed: false,
        };
        let cfg = generate_singbox_config(&profile, &[], &settings, &[], &[plan], None);
        let outbounds = cfg["outbounds"].as_array().unwrap();
        let group = outbounds
            .iter()
            .find(|o| o["tag"] == "group-g2")
            .expect("group outbound");
        assert_eq!(group["type"], "urltest");
        assert_eq!(group["outbounds"], json!(["node-n1", "node-n2"]));
    }

    #[test]
    fn generates_group_hop_for_unblocker_and_extra_security() {
        let profile = sample_profile();
        let plan = GroupPlan {
            id: "g-hop".into(),
            name: "Hop Group".into(),
            kind: GroupKind::Select,
            members: vec![profile.nodes[1].clone()],
            default_tag: Some("node-n2".into()),
            managed: false,
        };

        let unblocker_settings = AppSettings {
            chain_status: ChainStatus::Unblocker,
            unblocker_mode: ChainMode::Profile,
            unblocker_profile_id: Some("group:g-hop".into()),
            ..Default::default()
        };
        let u_cfg = generate_singbox_config(
            &profile,
            &[],
            &unblocker_settings,
            &[],
            std::slice::from_ref(&plan),
            None,
        );
        let u_outbounds = u_cfg["outbounds"].as_array().unwrap();
        let u_group = u_outbounds
            .iter()
            .find(|o| o["tag"] == "unblocker-out")
            .expect("unblocker-out");
        assert_eq!(u_group["type"], "selector");
        assert_eq!(u_group["outbounds"], json!(["unblocker-node-n2"]));
        assert_eq!(u_group["default"], "unblocker-node-n2");
        let u_member = u_outbounds
            .iter()
            .find(|o| o["tag"] == "unblocker-node-n2")
            .expect("unblocker-node-n2");
        assert!(u_member.get("detour").is_none());
        let main_n1 = u_outbounds
            .iter()
            .find(|o| o["tag"] == "node-n1")
            .expect("node-n1");
        assert_eq!(main_n1["detour"], "unblocker-out");

        let extra_settings = AppSettings {
            chain_status: ChainStatus::ExtraSecurity,
            extra_security_mode: ChainMode::Profile,
            extra_security_profile_id: Some("group:g-hop".into()),
            ..Default::default()
        };
        let e_cfg = generate_singbox_config(
            &profile,
            &[],
            &extra_settings,
            &[],
            std::slice::from_ref(&plan),
            None,
        );
        assert_eq!(e_cfg["route"]["final"], "extra-security-out");
        let e_outbounds = e_cfg["outbounds"].as_array().unwrap();
        let e_group = e_outbounds
            .iter()
            .find(|o| o["tag"] == "extra-security-out")
            .expect("extra-security-out");
        assert_eq!(e_group["type"], "selector");
        assert_eq!(e_group["outbounds"], json!(["extra-security-node-n2"]));
        let e_member = e_outbounds
            .iter()
            .find(|o| o["tag"] == "extra-security-node-n2")
            .expect("extra-security-node-n2");
        assert_eq!(e_member["detour"], "proxy");

        // Self-loop guard: active_group_id matching hop group is ignored.
        let self_cfg = generate_singbox_config(
            &profile,
            &[],
            &extra_settings,
            &[],
            std::slice::from_ref(&plan),
            Some("g-hop"),
        );
        assert_eq!(self_cfg["route"]["final"], "proxy");
        assert!(!self_cfg["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["tag"] == "extra-security-out"));
    }

    #[test]
    fn emits_process_rules_split_dns_and_rule_sets() {
        let profile = sample_profile();
        let settings = AppSettings {
            dns_rules: vec![crate::models::DnsRule {
                id: "d1".into(),
                enabled: true,
                domain_suffix: "corp.internal".into(),
                server: "direct".into(),
            }],
            rule_sets: vec![crate::models::RuleSetSubscription {
                id: "rs1".into(),
                tag: "oisd-ads".into(),
                name: "OISD".into(),
                url: "https://example.com/oisd.srs".into(),
                format: "binary".into(),
                action: RuleAction::Block,
                enabled: true,
                update_interval_hours: 24,
                last_updated: None,
            }],
            ..Default::default()
        };
        let rules = vec![RouteRule {
            id: "r1".into(),
            enabled: true,
            match_type: RuleMatchType::ProcessName,
            value: "firefox".into(),
            action: RuleAction::Direct,
            note: None,
        }];
        let cfg = generate_singbox_config(&profile, &[], &settings, &rules, &[], None);
        let cfg_str = cfg.to_string();
        assert!(cfg_str.contains("\"process_name\":[\"firefox\"]"));
        assert!(cfg_str.contains("\"domain_suffix\":[\"corp.internal\"]"));
        assert!(cfg_str.contains("\"tag\":\"oisd-ads\""));
        assert!(cfg_str.contains("\"rule_set\":[\"oisd-ads\"]"));
    }

    #[test]
    fn the_rules_of_the_user_come_before_the_built_in_ones() {
        // The tester in the interface reads the rules of the user first, so
        // the file that is written has to put them first as well. Otherwise
        // the tool tells the user something different from what the core does.
        let profile = sample_profile();
        let settings = AppSettings {
            region_preset: RegionPreset::Iran,
            ..Default::default()
        };
        let rules = vec![RouteRule {
            id: "r1".into(),
            enabled: true,
            match_type: RuleMatchType::DomainSuffix,
            value: "shop.ir".into(),
            action: RuleAction::Block,
            note: None,
        }];
        let cfg = generate_singbox_config(&profile, &[], &settings, &rules, &[], None);
        let route_rules = cfg["route"]["rules"].as_array().expect("route rules");

        let position_of = |suffix: &str| {
            route_rules.iter().position(|rule| {
                rule.get("domain_suffix")
                    .and_then(|list| list.as_array())
                    .map(|list| list.iter().any(|value| value == suffix))
                    .unwrap_or(false)
            })
        };
        let user = position_of("shop.ir").expect("the rule of the user");
        let preset = position_of(".ir").expect("the rule of the preset");
        assert!(
            user < preset,
            "the rule of the user has to come before the rule of the preset"
        );
    }

    #[test]
    fn the_proxy_only_reaches_the_network_when_the_sharing_is_on() {
        // The address of a setup is only used when the sharing with the
        // network is switched on: without it the proxy stays on the loopback.
        assert_eq!(effective_listen_addr(false, "0.0.0.0"), "127.0.0.1");
        assert_eq!(effective_listen_addr(false, "192.168.1.10"), "127.0.0.1");
        assert_eq!(effective_listen_addr(true, "0.0.0.0"), "0.0.0.0");
        assert_eq!(effective_listen_addr(true, "127.0.0.1"), "127.0.0.1");
        // An address that is not one keeps the proxy on the loopback.
        assert_eq!(effective_listen_addr(true, "not-an-ip"), "127.0.0.1");
        // Without an address of its own the proxy listens on every address
        // of the machine, but only when the sharing is on.
        assert_eq!(effective_listen_addr(true, ""), "0.0.0.0");
        assert_eq!(effective_listen_addr(false, ""), "127.0.0.1");
    }

    #[test]
    fn the_generated_config_does_not_open_the_ports_of_the_machine() {
        let profile = sample_profile();

        // The address asks for the network, but the sharing with the network
        // is off: the ports stay on the loopback.
        let settings = AppSettings {
            allow_lan: false,
            proxy_listen_host: "0.0.0.0".into(),
            ..Default::default()
        };
        let cfg = generate_singbox_config(&profile, &[], &settings, &[], &[], None);
        let inbounds = cfg["inbounds"].as_array().expect("inbounds");
        assert!(!inbounds.is_empty());
        for inbound in inbounds {
            if let Some(listen) = inbound.get("listen").and_then(|v| v.as_str()) {
                assert_eq!(
                    listen, "127.0.0.1",
                    "the port of the machine stays on the loopback"
                );
            }
        }

        // With the sharing on, the ports open where the address asks to.
        let open_settings = AppSettings {
            allow_lan: true,
            proxy_listen_host: "0.0.0.0".into(),
            ..Default::default()
        };
        let open_cfg = generate_singbox_config(&profile, &[], &open_settings, &[], &[], None);
        let open_inbounds = open_cfg["inbounds"].as_array().expect("inbounds");
        assert!(open_inbounds
            .iter()
            .filter(|inbound| inbound.get("listen").is_some())
            .all(|inbound| inbound["listen"] == "0.0.0.0"));
    }

    #[test]
    fn auto_group_sorts_by_latency_even_without_limit_and_deprioritizes_errors() {
        let mut profile = sample_profile();
        profile.nodes[0].latency_ms = Some(250);
        profile.nodes[1].latency_ms = Some(40);
        let mut errored = profile.nodes[0].clone();
        errored.id = "n3".into();
        errored.latency_ms = Some(10);
        errored.last_error = Some("Timeout".into());
        profile.nodes.push(errored);

        let settings = AppSettings {
            auto_select: true,
            max_active_servers: 0,
            ..Default::default()
        };
        let cfg = generate_singbox_config(&profile, &[], &settings, &[], &[], None);
        let auto = cfg["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "auto")
            .expect("auto outbound");
        assert_eq!(auto["outbounds"], json!(["node-n2", "node-n1", "node-n3"]));
    }

    #[test]
    fn singbox_support_rejects_vless_encryption() {
        let mut node = sample_profile().nodes[0].clone();
        assert!(is_singbox_supported(&node));

        node.method = Some("none".into());
        assert!(is_singbox_supported(&node));

        node.method = Some("mlkem768x25519plus.native.0rtt.abc".into());
        assert!(!is_singbox_supported(&node));
    }
}
