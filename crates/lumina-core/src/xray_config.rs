use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

use crate::config_gen::{effective_listen_addr, node_tag, select_auto_candidates};
use crate::models::{
    AppSettings, ChainMode, ChainStatus, CoreLogLevel, GroupKind, GroupPlan, Ipv6Mode, Profile,
    ProxyMode, ProxyNode, ProxyProtocol, RegionPreset, RouteRule, RuleAction, RuleMatchType,
    WarpConfig, XrayGroupPlan,
};

fn is_private_host(host: &str) -> bool {
    let h = host
        .trim()
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".local") || h.ends_with(".internal") {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            std::net::IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local(),
        };
    }
    false
}

pub(crate) fn xray_log_level_str(level: &CoreLogLevel) -> &'static str {
    match level {
        CoreLogLevel::Trace | CoreLogLevel::Debug => "debug",
        CoreLogLevel::Info => "info",
        CoreLogLevel::Warn => "warning",
        CoreLogLevel::Error => "error",
    }
}

pub(crate) fn xray_dns_query_strategy(mode: &Ipv6Mode) -> &'static str {
    match mode {
        Ipv6Mode::Disable => "UseIPv4",
        Ipv6Mode::Ipv6Only => "UseIPv6",
        Ipv6Mode::PreferIpv4 | Ipv6Mode::PreferIpv6 => "UseIP",
    }
}

pub(crate) fn is_xray_supported(node: &ProxyNode) -> bool {
    !matches!(
        node.protocol,
        ProxyProtocol::Hysteria2 | ProxyProtocol::Tuic
    )
}

fn build_xray_stream_settings(
    node: &ProxyNode,
    dialer_proxy: Option<&str>,
    force_use_ip: bool,
) -> Value {
    let network = match node.transport.network.as_str() {
        "ws" => "ws",
        "grpc" => "grpc",
        "httpupgrade" => "httpupgrade",
        "h2" | "http" | "xhttp" | "splithttp" => "xhttp",
        _ => "raw",
    };

    let mut stream = json!({
        "network": network,
    });

    match network {
        "ws" => {
            let mut ws = json!({});
            if let Some(path) = &node.transport.path {
                ws["path"] = json!(path);
            }
            if let Some(host) = &node.transport.host {
                ws["headers"] = json!({ "Host": host });
            }
            stream["wsSettings"] = ws;
        }
        "grpc" => {
            let mut grpc = json!({});
            if let Some(svc) = &node.transport.service_name {
                grpc["serviceName"] = json!(svc);
            }
            stream["grpcSettings"] = grpc;
        }
        "httpupgrade" => {
            let mut hu = json!({});
            if let Some(path) = &node.transport.path {
                hu["path"] = json!(path);
            }
            if let Some(host) = &node.transport.host {
                hu["host"] = json!(host);
            }
            stream["httpupgradeSettings"] = hu;
        }
        "xhttp" => {
            let mut xh = json!({});
            if matches!(node.transport.network.as_str(), "h2" | "http") {
                xh["mode"] = json!("stream-one");
            }
            if let Some(path) = &node.transport.path {
                xh["path"] = json!(path);
            }
            if let Some(host) = &node.transport.host {
                xh["host"] = json!(host);
            }
            stream["xhttpSettings"] = xh;
        }
        _ => {}
    }

    if node.tls.enabled {
        if let Some(pbk) = node
            .tls
            .reality_public_key
            .as_deref()
            .filter(|s| !s.is_empty())
        {
            stream["security"] = json!("reality");
            let fp = node
                .tls
                .fingerprint
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("chrome");
            let mut reality = json!({
                "publicKey": pbk,
                "shortId": node.tls.reality_short_id.clone().unwrap_or_default(),
                "fingerprint": fp,
            });
            if let Some(sni) = node.tls.server_name.as_deref().filter(|s| !s.is_empty()) {
                reality["serverName"] = json!(sni);
            }
            stream["realitySettings"] = reality;
        } else {
            stream["security"] = json!("tls");
            let mut tls = json!({});
            if let Some(sni) = node.tls.server_name.as_deref().filter(|s| !s.is_empty()) {
                tls["serverName"] = json!(sni);
            }
            if !node.tls.alpn.is_empty() {
                tls["alpn"] = json!(node.tls.alpn);
            }
            if let Some(fp) = node.tls.fingerprint.as_deref().filter(|s| !s.is_empty()) {
                tls["fingerprint"] = json!(fp);
            }
            // Note: Xray-core removed `allowInsecure` (replaced by
            // `verifyPeerCertByName` / `pinnedPeerCertSha256`) and rejects
            // configs containing it.
            stream["tlsSettings"] = tls;
        }
    } else {
        stream["security"] = json!("none");
    }

    if dialer_proxy.is_some() || force_use_ip {
        let mut sockopt = json!({});
        if let Some(dp) = dialer_proxy {
            sockopt["dialerProxy"] = json!(dp);
        }
        if force_use_ip {
            sockopt["domainStrategy"] = json!("UseIP");
        }
        stream["sockopt"] = sockopt;
    }

    stream
}

pub(crate) fn build_xray_node_outbound(
    tag: &str,
    node: &ProxyNode,
    settings: &AppSettings,
    dialer_proxy: Option<&str>,
    dns_hosts: &mut BTreeMap<String, String>,
) -> Result<Value, String> {
    let mut out = match node.protocol {
        ProxyProtocol::Vless => {
            let encryption = node
                .method
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("none");
            let needs_local_alias =
                !node.tls.enabled && encryption == "none" && !is_private_host(&node.server);
            let address = if needs_local_alias {
                // The alias has to stay short: a name longer than a DNS
                // label is not a domain Xray accepts.
                let alias = format!("lumina-vless-{}", node.id);
                dns_hosts.insert(alias.clone(), node.server.clone());
                alias
            } else {
                node.server.clone()
            };
            let mut user = json!({
                "id": node.uuid_or_password,
                "encryption": encryption,
            });
            if let Some(flow) = node.flow.as_deref().filter(|s| !s.is_empty()) {
                user["flow"] = json!(flow);
            }
            json!({
                "tag": tag,
                "protocol": "vless",
                "settings": {
                    "address": address,
                    "port": node.port,
                    "id": node.uuid_or_password,
                    "encryption": encryption,
                    "flow": node.flow.clone().unwrap_or_default(),
                    "vnext": [{
                        "address": address,
                        "port": node.port,
                        "users": [user]
                    }]
                },
                "streamSettings": build_xray_stream_settings(node, dialer_proxy, needs_local_alias)
            })
        }
        ProxyProtocol::Vmess => {
            json!({
                "tag": tag,
                "protocol": "vmess",
                "settings": {
                    "address": node.server,
                    "port": node.port,
                    "id": node.uuid_or_password,
                    "security": node.method.clone().unwrap_or_else(|| "auto".to_string()),
                    "vnext": [{
                        "address": node.server,
                        "port": node.port,
                        "users": [{
                            "id": node.uuid_or_password,
                            "security": node.method.clone().unwrap_or_else(|| "auto".to_string()),
                        }]
                    }]
                },
                "streamSettings": build_xray_stream_settings(node, dialer_proxy, false)
            })
        }
        ProxyProtocol::Trojan => {
            json!({
                "tag": tag,
                "protocol": "trojan",
                "settings": {
                    "address": node.server,
                    "port": node.port,
                    "password": node.uuid_or_password,
                    "servers": [{
                        "address": node.server,
                        "port": node.port,
                        "password": node.uuid_or_password,
                    }]
                },
                "streamSettings": build_xray_stream_settings(node, dialer_proxy, false)
            })
        }
        ProxyProtocol::Shadowsocks => {
            let mut obj = json!({
                "tag": tag,
                "protocol": "shadowsocks",
                "settings": {
                    "address": node.server,
                    "port": node.port,
                    "method": node.method.clone().unwrap_or_else(|| "aes-256-gcm".to_string()),
                    "password": node.uuid_or_password,
                    "servers": [{
                        "address": node.server,
                        "port": node.port,
                        "method": node.method.clone().unwrap_or_else(|| "aes-256-gcm".to_string()),
                        "password": node.uuid_or_password,
                    }]
                }
            });
            if let Some(dp) = dialer_proxy {
                obj["streamSettings"] = json!({
                    "sockopt": { "dialerProxy": dp }
                });
            }
            obj
        }
        ProxyProtocol::Wireguard => {
            let mut obj = json!({
                "tag": tag,
                "protocol": "wireguard",
                "settings": {
                    "secretKey": node.uuid_or_password,
                    "address": ["10.0.0.2/32"],
                    "peers": [{
                        "publicKey": node.tls.server_name.clone().unwrap_or_default(),
                        "endpoint": crate::latency::format_host_port(&node.server, node.port),
                    }]
                }
            });
            if let Some(dp) = dialer_proxy {
                obj["streamSettings"] = json!({
                    "sockopt": { "dialerProxy": dp }
                });
            }
            obj
        }
        ProxyProtocol::Hysteria2 | ProxyProtocol::Tuic => {
            return Err(format!(
                "Node '{}' uses {:?}, which is not supported by Xray core. Switch to sing-box core or select another node.",
                node.name, node.protocol
            ));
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
        out["mux"] = json!({
            "enabled": true,
            "concurrency": settings.mux_max_connections.max(1)
        });
    }

    Ok(out)
}

pub(crate) fn build_xray_warp_outbound(
    tag: &str,
    warp: &WarpConfig,
    dialer_proxy: Option<&str>,
) -> Value {
    let mut obj = json!({
        "tag": tag,
        "protocol": "wireguard",
        "settings": {
            "secretKey": warp.private_key,
            "address": [warp.address_v4, warp.address_v6],
            "peers": [{
                "publicKey": warp.peer_public_key,
                "endpoint": crate::latency::format_host_port(&warp.endpoint_host, warp.endpoint_port),
                "allowedIPs": ["0.0.0.0/0", "::/0"]
            }],
            "reserved": warp.reserved,
            "mtu": warp.mtu
        }
    });
    if let Some(dp) = dialer_proxy {
        obj["streamSettings"] = json!({
            "sockopt": { "dialerProxy": dp }
        });
    }
    obj
}

fn resolve_chain_profile_node<'a>(
    all_profiles: &'a [Profile],
    groups: &'a [GroupPlan],
    profile_id: Option<&String>,
    main_profile_id: &str,
    active_group_id: Option<&str>,
) -> Option<&'a ProxyNode> {
    let pid = profile_id?;
    if let Some(gid) = pid.strip_prefix("group:") {
        if active_group_id == Some(gid) {
            return None;
        }
        let plan = groups.iter().find(|g| g.id == gid)?;
        return plan
            .default_tag
            .as_ref()
            .and_then(|dt| {
                plan.members
                    .iter()
                    .find(|n| node_tag(n) == *dt && is_xray_supported(n))
            })
            .or_else(|| plan.members.iter().find(|n| is_xray_supported(n)));
    }
    if pid == main_profile_id {
        return None;
    }
    let p = all_profiles.iter().find(|p| &p.id == pid)?;
    p.active_node_id
        .as_ref()
        .and_then(|nid| p.nodes.iter().find(|n| &n.id == nid))
        .or_else(|| p.nodes.first())
}

pub(crate) fn format_xray_dns_server(raw: &str, is_direct: bool) -> Value {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("local") {
        json!("localhost")
    } else if is_direct && trimmed.starts_with("https://") {
        json!(trimmed.replacen("https://", "https+local://", 1))
    } else {
        json!(trimmed)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn generate_xray_config(
    profile: &Profile,
    all_profiles: &[Profile],
    settings: &AppSettings,
    rules: &[RouteRule],
    group_node: Option<&ProxyNode>,
    group: Option<&XrayGroupPlan>,
    groups: &[GroupPlan],
    active_group_id: Option<&str>,
) -> Result<Value, String> {
    let mut auto_group_plan: Option<XrayGroupPlan> = None;
    let active_node = match group_node {
        // A group points at one of its servers: that server carries the traffic.
        Some(node) => {
            if !is_xray_supported(node) {
                return Err(format!(
                    "Node '{}' uses {:?}, which is not supported by Xray core. Switch to sing-box core or select another node.",
                    node.name, node.protocol
                ));
            }
            node.clone()
        }
        None => {
            if group.is_none() && active_group_id.is_none() && settings.auto_select {
                let supported: Vec<ProxyNode> = profile
                    .nodes
                    .iter()
                    .filter(|n| is_xray_supported(n))
                    .cloned()
                    .collect();
                if supported.is_empty() {
                    return Err(
                        "No Xray-compatible nodes found in active profile (Hysteria2/TUIC require sing-box)."
                            .to_string(),
                    );
                }
                let candidates: Vec<ProxyNode> = select_auto_candidates(&supported, settings)
                    .into_iter()
                    .cloned()
                    .collect();
                let first = candidates[0].clone();
                if candidates.len() > 1 {
                    auto_group_plan = Some(XrayGroupPlan {
                        id: "auto".to_string(),
                        kind: GroupKind::UrlTest,
                        members: candidates,
                        active_node: None,
                    });
                }
                first
            } else {
                let node = profile
                    .active_node_id
                    .as_ref()
                    .and_then(|id| profile.nodes.iter().find(|n| &n.id == id))
                    .filter(|n| is_xray_supported(n))
                    .or_else(|| profile.nodes.iter().find(|n| is_xray_supported(n)))
                    .ok_or_else(|| {
                        "No Xray-compatible nodes found in active profile (Hysteria2/TUIC require sing-box)."
                            .to_string()
                    })?;

                // If the user explicitly selected an unsupported node while auto_select is off, tell them clearly
                if !settings.auto_select {
                    if let Some(selected_id) = &profile.active_node_id {
                        if let Some(selected) = profile.nodes.iter().find(|n| &n.id == selected_id) {
                            if !is_xray_supported(selected) {
                                return Err(format!(
                                    "Node '{}' uses {:?}, which is not supported by Xray core. Switch to sing-box core or select another node.",
                                    selected.name, selected.protocol
                                ));
                            }
                        }
                    }
                }
                node.clone()
            }
        }
    };
    let effective_group = group.or(auto_group_plan.as_ref());

    let listen_addr = effective_listen_addr(settings.allow_lan, &settings.proxy_listen_host);

    let mut inbounds = vec![json!({
        "tag": "api",
        "listen": "127.0.0.1",
        "port": settings.clash_api_port,
        "protocol": "dokodemo-door",
        "settings": { "address": "127.0.0.1" }
    })];
    if settings.http_port == settings.mixed_port {
        // One listener for both protocols on the shared port.
        inbounds.push(json!({
            "tag": "mixed-in",
            "listen": listen_addr,
            "port": settings.mixed_port,
            "protocol": "mixed",
            "settings": { "auth": "noauth", "udp": true },
            "sniffing": {
                "enabled": true,
                "destOverride": ["http", "tls", "quic"]
            }
        }));
    } else {
        inbounds.push(json!({
            "tag": "socks-in",
            "listen": listen_addr,
            "port": settings.mixed_port,
            "protocol": "socks",
            "settings": { "auth": "noauth", "udp": true },
            "sniffing": {
                "enabled": true,
                "destOverride": ["http", "tls", "quic"]
            }
        }));
        inbounds.push(json!({
            "tag": "http-in",
            "listen": listen_addr,
            "port": settings.http_port,
            "protocol": "http",
            "sniffing": {
                "enabled": true,
                "destOverride": ["http", "tls", "quic"]
            }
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
            "sniffing": {
                "enabled": true,
                "destOverride": ["http", "tls", "quic"]
            }
        }));
    }

    let mut outbounds: Vec<Value> = Vec::new();
    let mut dns_hosts: BTreeMap<String, String> = BTreeMap::new();
    let mut main_dialer: Option<String> = None;
    let mut final_outbound = "proxy".to_string();

    if settings.tls_fragment {
        main_dialer = Some("fragment".to_string());
    }

    match settings.chain_status {
        ChainStatus::Unblocker => {
            let unblocker_dialer = if settings.tls_fragment {
                Some("fragment")
            } else {
                None
            };
            match settings.unblocker_mode {
                ChainMode::Warp => {
                    if let Some(warp) = &settings.warp_config {
                        outbounds.push(build_xray_warp_outbound(
                            "unblocker-out",
                            warp,
                            unblocker_dialer,
                        ));
                        main_dialer = Some("unblocker-out".to_string());
                    }
                }
                ChainMode::Profile => {
                    if let Some(node) = resolve_chain_profile_node(
                        all_profiles,
                        groups,
                        settings.unblocker_profile_id.as_ref(),
                        &profile.id,
                        active_group_id,
                    ) {
                        outbounds.push(build_xray_node_outbound(
                            "unblocker-out",
                            node,
                            settings,
                            unblocker_dialer,
                            &mut dns_hosts,
                        )?);
                        main_dialer = Some("unblocker-out".to_string());
                    }
                }
            }
        }
        ChainStatus::ExtraSecurity => match settings.extra_security_mode {
            ChainMode::Warp => {
                if let Some(warp) = &settings.warp_config {
                    outbounds.push(build_xray_warp_outbound(
                        "extra-security-out",
                        warp,
                        Some("proxy"),
                    ));
                    final_outbound = "extra-security-out".to_string();
                }
            }
            ChainMode::Profile => {
                if let Some(node) = resolve_chain_profile_node(
                    all_profiles,
                    groups,
                    settings.extra_security_profile_id.as_ref(),
                    &profile.id,
                    active_group_id,
                ) {
                    outbounds.push(build_xray_node_outbound(
                        "extra-security-out",
                        node,
                        settings,
                        Some("proxy"),
                        &mut dns_hosts,
                    )?);
                    final_outbound = "extra-security-out".to_string();
                }
            }
        },
        ChainStatus::None => {}
    }

    if (settings.chain_status == ChainStatus::Unblocker
        && main_dialer.as_deref() != Some("unblocker-out"))
        || (settings.chain_status == ChainStatus::ExtraSecurity
            && final_outbound != "extra-security-out")
    {
        return Err("The configured chain hop is unavailable.".into());
    }

    // Xray can select complete outbound paths. For Extra Security, each
    // candidate is the exit with a different, explicitly bound entry hop.
    let balancer = effective_group.filter(|group| {
        group.kind != GroupKind::Select
            || group
                .members
                .iter()
                .filter(|node| is_xray_supported(node))
                .count()
                > 1
    });
    let fixed_balancer = balancer.is_some_and(|group| group.kind == GroupKind::Select);
    let balancer_tag = balancer.map(|group| format!("bal-{}", group.id));
    let mut balancer_prefix = None;
    let mut fixed_selector = None;
    if let Some(balancer) = balancer {
        let exit = outbounds
            .iter()
            .find(|out| out["tag"] == "extra-security-out")
            .cloned();
        let prefix = if exit.is_some() {
            format!("chain-{}-", balancer.id)
        } else {
            format!("g-{}-", balancer.id)
        };
        let mut members: Vec<_> = balancer
            .members
            .iter()
            .filter(|node| is_xray_supported(node))
            .collect();
        if fixed_balancer {
            members.sort_by(|a, b| a.id.cmp(&b.id));
        }
        let mut count = 0;
        for node in members {
            let member_id = if fixed_balancer {
                format!("{:08x}-{}", node.id.len(), node.id)
            } else {
                node.id.clone()
            };
            let tag = format!("g-{}-{member_id}", balancer.id);
            if fixed_balancer && node.id == active_node.id {
                fixed_selector = Some(format!("{prefix}{member_id}"));
            }
            outbounds.push(build_xray_node_outbound(
                &tag,
                node,
                settings,
                main_dialer.as_deref(),
                &mut dns_hosts,
            )?);
            if let Some(mut exit) = exit.clone() {
                exit["tag"] = json!(format!("{prefix}{member_id}"));
                exit["streamSettings"]["sockopt"]["dialerProxy"] = json!(tag);
                outbounds.push(exit);
            }
            count += 1;
        }
        if count == 0 {
            return Err("The automatic Group has no Xray-compatible members.".into());
        }
        if fixed_balancer && fixed_selector.is_none() {
            return Err("The selected Group server is not available in this configuration.".into());
        }
        balancer_prefix = Some(prefix);
    }

    // This fallback outbound is not used by a fixed balancer's route. Keep
    // it stable across selections so a graph refresh does not restart Xray.
    let primary_node = if fixed_balancer {
        balancer
            .and_then(|group| {
                group
                    .members
                    .iter()
                    .filter(|node| is_xray_supported(node))
                    .min_by(|a, b| a.id.cmp(&b.id))
            })
            .unwrap_or(&active_node)
    } else {
        &active_node
    };
    let primary_outbound = build_xray_node_outbound(
        "proxy",
        primary_node,
        settings,
        main_dialer.as_deref(),
        &mut dns_hosts,
    )?;
    // Ensure the default outbound is first if not ExtraSecurity
    if final_outbound == "proxy" {
        outbounds.insert(0, primary_outbound);
    } else {
        outbounds.push(primary_outbound);
    }

    if settings.tls_fragment {
        let packets = if settings.tls_fragment_packets.trim().is_empty() {
            "tlshello"
        } else {
            settings.tls_fragment_packets.trim()
        };
        outbounds.push(json!({
            "tag": "fragment",
            "protocol": "freedom",
            "settings": {
                "fragment": {
                    "packets": packets,
                    "length": settings.tls_fragment_length,
                    "interval": settings.tls_fragment_interval
                }
            }
        }));
    }

    outbounds.push(json!({
        "tag": "direct",
        "protocol": "freedom",
        "settings": {}
    }));
    let block = json!({ "tag": "block", "protocol": "blackhole", "settings": {} });
    if balancer_tag.is_some() {
        outbounds.insert(0, block);
    } else {
        outbounds.push(block);
    }
    outbounds.push(json!({
        "tag": "api",
        "protocol": "freedom",
        "settings": {}
    }));

    let mut route_rules = vec![json!({
        "type": "field",
        "inboundTag": ["api"],
        "outboundTag": "api"
    })];

    // The rules of the user come before the built-in ones: the tester in
    // the interface reads them in the same order, so the tool and the core
    // agree. The built-in rules are collected and added at the end.
    let mut builtin_rules = Vec::new();

    if settings.bypass_lan && settings.region_preset != RegionPreset::Global {
        builtin_rules.push(json!({
            "type": "field",
            "ip": [
                "10.0.0.0/8",
                "172.16.0.0/12",
                "192.168.0.0/16",
                "127.0.0.0/8",
                "::1/128",
                "fc00::/7",
                "fe80::/10"
            ],
            "outboundTag": "direct"
        }));
    }

    match settings.region_preset {
        RegionPreset::Iran => {
            builtin_rules.push(json!({
                "type": "field",
                "domain": ["domain:ir"],
                "outboundTag": "direct"
            }));
        }
        RegionPreset::China => {
            builtin_rules.push(json!({
                "type": "field",
                "domain": ["domain:cn"],
                "outboundTag": "direct"
            }));
        }
        RegionPreset::Russia => {
            builtin_rules.push(json!({
                "type": "field",
                "domain": ["domain:ru", "domain:su", "domain:xn--p1ai"],
                "outboundTag": "direct"
            }));
        }
        RegionPreset::Global | RegionPreset::BypassLan => {}
    }

    for rule in rules
        .iter()
        .filter(|r| r.enabled && !r.value.trim().is_empty())
    {
        let val = rule.value.trim();
        let target = match rule.action {
            RuleAction::Proxy => match &balancer_tag {
                Some(tag) => tag.as_str(),
                None => final_outbound.as_str(),
            },
            RuleAction::Direct => "direct",
            RuleAction::Block => "block",
        };
        let target_key = if balancer_tag.as_deref() == Some(target) {
            "balancerTag"
        } else {
            "outboundTag"
        };
        let mut obj = match rule.match_type {
            RuleMatchType::Domain => json!({
                "type": "field",
                "domain": [format!("full:{val}")]
            }),
            RuleMatchType::DomainSuffix => json!({
                "type": "field",
                "domain": [format!("domain:{val}")]
            }),
            RuleMatchType::DomainKeyword => json!({
                "type": "field",
                "domain": [val]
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
                    json!({
                        "type": "field",
                        "port": port.to_string()
                    })
                } else {
                    continue;
                }
            }
            RuleMatchType::ProcessName | RuleMatchType::ProcessPath => {
                continue;
            }
        };
        obj[target_key] = json!(target);
        route_rules.push(obj);
    }

    // The built-in rules come after the rules of the user.
    route_rules.extend(builtin_rules);

    match &balancer_tag {
        Some(tag) => route_rules.push(json!({
            "type": "field",
            "network": "tcp,udp",
            "balancerTag": tag
        })),
        None => route_rules.push(json!({
            "type": "field",
            "network": "tcp,udp",
            "outboundTag": final_outbound
        })),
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
    if !dns_hosts.is_empty() {
        dns_obj["hosts"] = json!(dns_hosts);
    }

    let mut config = json!({
        "log": {
            "loglevel": xray_log_level_str(&settings.core_log_level)
        },
        "stats": {},
        "api": {
            "tag": "api",
            "services": ["StatsService"]
        },
        "policy": {
            "levels": {
                "0": {
                    "statsUserUplink": true,
                    "statsUserDownlink": true
                }
            },
            "system": {
                "statsInboundUplink": true,
                "statsInboundDownlink": true,
                "statsOutboundUplink": true,
                "statsOutboundDownlink": true
            }
        },
        "dns": dns_obj,
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": {
            "domainStrategy": domain_strategy,
            "rules": route_rules
        }
    });

    if let (Some(tag), Some(prefix)) = (balancer_tag, balancer_prefix) {
        let selector = fixed_selector.unwrap_or_else(|| prefix.clone());
        config["observatory"] = json!({
            "subjectSelector": [if fixed_balancer { "lumina-unused-observatory-" } else { &prefix }],
            "probeURL": if settings.connection_test_url.trim().is_empty() {
                "http://www.gstatic.com/generate_204".to_string()
            } else {
                settings.connection_test_url.trim().to_string()
            },
            "probeInterval": format!("{}s", settings.url_test_interval_secs.max(30)),
            "enableConcurrency": true
        });
        config["routing"]["balancers"] = json!([{
            "tag": tag,
            "selector": [selector],
            "fallbackTag": "block",
            "strategy": { "type": if fixed_balancer { "random" } else { "leastPing" } }
        }]);
        if fixed_balancer {
            config["api"]["services"]
                .as_array_mut()
                .expect("API services")
                .push(json!("RoutingService"));
        }
    }

    Ok(config)
}

/// Builds a multi-inbound Xray/PattCore config that maps each HTTP inbound
/// `127.0.0.1:{ports[i]}` directly to `nodes[i]`, returning the config JSON and
/// a map of `node_id -> error` for nodes whose outbound could not be built.
pub(crate) fn build_xray_latency_probe_config(
    nodes: &[ProxyNode],
    ports: &[u16],
    settings: &AppSettings,
) -> (Value, HashMap<String, String>) {
    let mut probe_settings = settings.clone();
    probe_settings.enable_mux = false;

    let mut dns_hosts: BTreeMap<String, String> = BTreeMap::new();
    let mut inbounds: Vec<Value> = Vec::new();
    let mut outbounds: Vec<Value> = Vec::new();
    let mut rules: Vec<Value> = Vec::new();
    let mut errors: HashMap<String, String> = HashMap::new();

    for (i, (node, &port)) in nodes.iter().zip(ports.iter()).enumerate() {
        let in_tag = format!("in-{i}");
        let out_tag = format!("out-{i}");
        match build_xray_node_outbound(&out_tag, node, &probe_settings, None, &mut dns_hosts) {
            Ok(outbound) => {
                inbounds.push(json!({
                    "tag": in_tag,
                    "listen": "127.0.0.1",
                    "port": port,
                    "protocol": "http",
                }));
                outbounds.push(outbound);
                rules.push(json!({
                    "type": "field",
                    "inboundTag": [in_tag],
                    "outboundTag": out_tag,
                }));
            }
            Err(err) => {
                errors.insert(node.id.clone(), err);
            }
        }
    }

    let mut dns = json!({
        "servers": ["localhost"],
    });
    if !dns_hosts.is_empty() {
        dns["hosts"] = json!(dns_hosts);
    }

    let config = json!({
        "log": {
            "loglevel": "warning",
        },
        "dns": dns,
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": {
            "domainStrategy": "AsIs",
            "rules": rules,
        },
    });
    (config, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CoreType, TlsSettings, TransportSettings};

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
                    obfs: None,
                    obfs_password: None,
                    congestion_control: None,
                    transport: TransportSettings {
                        network: "udp".into(),
                        ..Default::default()
                    },
                    tls: TlsSettings::default(),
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
    fn outbound_formats_are_accepted_by_xray_and_pattcore() {
        for binary in ["LUMINA_TEST_XRAY", "LUMINA_TEST_PATTCORE"]
            .into_iter()
            .filter_map(std::env::var_os)
        {
            for protocol in [
                ProxyProtocol::Vless,
                ProxyProtocol::Vmess,
                ProxyProtocol::Trojan,
                ProxyProtocol::Shadowsocks,
            ] {
                let mut node = sample_profile().nodes.remove(0);
                node.protocol = protocol.clone();
                node.server = "127.0.0.1".into();
                node.port = 8443;
                node.tls = TlsSettings::default();
                node.flow = None;
                node.method = match protocol {
                    ProxyProtocol::Shadowsocks => Some("aes-256-gcm".into()),
                    _ => None,
                };
                node.uuid_or_password = match protocol {
                    ProxyProtocol::Vless | ProxyProtocol::Vmess => {
                        "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into()
                    }
                    _ => "fixture-password".into(),
                };
                let outbound = build_xray_node_outbound(
                    "fixture",
                    &node,
                    &AppSettings::default(),
                    None,
                    &mut BTreeMap::new(),
                )
                .unwrap();
                let config = json!({ "log": { "loglevel": "error" }, "inbounds": [], "outbounds": [outbound] });
                let path = std::env::temp_dir()
                    .join(format!("lumina-format-{}.json", uuid::Uuid::new_v4()));
                std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
                let result = std::process::Command::new(&binary)
                    .args(["run", "-test", "-c"])
                    .arg(&path)
                    .output()
                    .unwrap();
                std::fs::remove_file(path).unwrap();
                assert!(
                    result.status.success(),
                    "{} {:?}: {}{}",
                    std::path::Path::new(&binary).display(),
                    protocol,
                    String::from_utf8_lossy(&result.stdout),
                    String::from_utf8_lossy(&result.stderr)
                );
            }
        }
    }

    #[test]
    fn generates_valid_xray_config() {
        let profile = sample_profile();
        let settings = AppSettings {
            core_type: CoreType::Xray,
            region_preset: RegionPreset::Iran,
            tls_fragment: true,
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

        let cfg = generate_xray_config(
            &profile,
            std::slice::from_ref(&profile),
            &settings,
            &rules,
            None,
            None,
            &[],
            None,
        )
        .expect("should generate xray config");
        assert_eq!(cfg["inbounds"].as_array().unwrap().len(), 2);
        assert_eq!(cfg["inbounds"][1]["protocol"], "mixed");
        assert_eq!(cfg["outbounds"][0]["tag"], "proxy");
        assert_eq!(cfg["outbounds"][0]["protocol"], "vless");
        assert_eq!(cfg["outbounds"][0]["streamSettings"]["security"], "reality");
        assert_eq!(
            cfg["outbounds"][0]["streamSettings"]["sockopt"]["dialerProxy"],
            "fragment"
        );
        assert_eq!(cfg["outbounds"][1]["tag"], "fragment");
    }

    #[test]
    fn shares_one_mixed_inbound_when_socks_and_http_use_the_same_port() {
        let profile = sample_profile();
        let settings = AppSettings {
            core_type: CoreType::Xray,
            mixed_port: 12334,
            http_port: 12334,
            ..Default::default()
        };
        let cfg =
            generate_xray_config(&profile, &[], &settings, &[], None, None, &[], None).unwrap();
        let inbounds = cfg["inbounds"].as_array().unwrap();
        assert_eq!(inbounds.len(), 2);
        assert_eq!(inbounds[0]["tag"], "api");
        assert_eq!(inbounds[1]["tag"], "mixed-in");
        assert_eq!(inbounds[1]["protocol"], "mixed");
        assert_eq!(inbounds[1]["port"], 12334);
        assert_eq!(inbounds[1]["settings"]["udp"], true);
    }

    #[test]
    fn rejects_hysteria2_when_explicitly_selected_on_xray() {
        let mut profile = sample_profile();
        profile.active_node_id = Some("n2".into());
        let settings = AppSettings {
            core_type: CoreType::Xray,
            auto_select: false,
            ..Default::default()
        };
        let err =
            generate_xray_config(&profile, &[], &settings, &[], None, None, &[], None).unwrap_err();
        assert!(err.contains("not supported by Xray core"));
    }

    #[test]
    fn maps_h2_transport_to_xhttp_stream_one() {
        let mut profile = sample_profile();
        profile.nodes[0].transport = TransportSettings {
            network: "h2".into(),
            path: Some("/h2path".into()),
            host: Some("cdn.example.com".into()),
            service_name: None,
        };
        let settings = AppSettings {
            core_type: CoreType::Xray,
            ..Default::default()
        };
        let cfg =
            generate_xray_config(&profile, &[], &settings, &[], None, None, &[], None).unwrap();
        let stream = &cfg["outbounds"][0]["streamSettings"];
        assert_eq!(stream["network"], "xhttp");
        assert_eq!(stream["xhttpSettings"]["mode"], "stream-one");
        assert_eq!(stream["xhttpSettings"]["path"], "/h2path");
        assert_eq!(stream["xhttpSettings"]["host"], "cdn.example.com");
        assert!(stream.get("httpSettings").is_none());
    }

    #[test]
    fn extra_security_balancer_has_only_complete_paths_and_fails_closed() {
        let mut profile = sample_profile();
        profile.nodes[0].uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        profile.nodes[0].tls.reality_public_key = None;
        profile.nodes[0].tls.reality_short_id = None;
        profile.nodes[0].flow = None;
        let mut exit = profile.clone();
        exit.id = "extra-hop".into();
        let mut second = profile.nodes[0].clone();
        second.id = "second".into();
        let group = XrayGroupPlan {
            id: "auto".into(),
            kind: GroupKind::UrlTest,
            members: vec![profile.nodes[0].clone(), second],
            active_node: Some(profile.nodes[0].clone()),
        };
        let settings = AppSettings {
            core_type: CoreType::Xray,
            chain_status: ChainStatus::ExtraSecurity,
            extra_security_mode: ChainMode::Profile,
            extra_security_profile_id: Some(exit.id.clone()),
            ..Default::default()
        };
        let config = generate_xray_config(
            &profile,
            &[exit],
            &settings,
            &[],
            None,
            Some(&group),
            &[],
            Some(&group.id),
        )
        .unwrap();
        assert_eq!(config["routing"]["balancers"][0]["fallbackTag"], "block");
        assert_eq!(
            config["routing"]["balancers"][0]["selector"][0],
            "chain-auto-"
        );
        for id in ["n1", "second"] {
            let hop = config["outbounds"]
                .as_array()
                .unwrap()
                .iter()
                .find(|out| out["tag"] == format!("chain-auto-{id}"))
                .unwrap();
            assert_eq!(
                hop["streamSettings"]["sockopt"]["dialerProxy"],
                format!("g-auto-{id}")
            );
        }
        if let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") {
            let file =
                std::env::temp_dir().join(format!("lumina-xray-{}.json", uuid::Uuid::new_v4()));
            std::fs::write(&file, serde_json::to_vec(&config).unwrap()).unwrap();
            let mut command = std::process::Command::new(&binary);
            if let Some(parent) = std::path::Path::new(&binary).parent() {
                command.env("XRAY_LOCATION_ASSET", parent);
            }
            let output = command.args(["run", "-test", "-c"]).arg(&file).output();
            std::fs::remove_file(file).unwrap();
            let output = output.unwrap();
            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    fn fixed_extra_security_members_are_complete_paths_and_fail_closed() {
        let mut profile = sample_profile();
        profile.nodes[0].uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        profile.nodes[0].tls.reality_public_key = None;
        profile.nodes[0].tls.reality_short_id = None;
        profile.nodes[0].flow = None;
        let mut exit = profile.clone();
        exit.id = "extra-hop".into();
        let mut second = profile.nodes[0].clone();
        second.id = "second".into();
        second.server = "2.3.4.5".into();
        let group = XrayGroupPlan {
            id: "fixed".into(),
            kind: GroupKind::Select,
            members: vec![profile.nodes[0].clone(), second.clone()],
            active_node: Some(second.clone()),
        };
        let settings = AppSettings {
            core_type: CoreType::Xray,
            chain_status: ChainStatus::ExtraSecurity,
            extra_security_mode: ChainMode::Profile,
            extra_security_profile_id: Some(exit.id.clone()),
            ..Default::default()
        };
        let config = generate_xray_config(
            &profile,
            &[exit],
            &settings,
            &[],
            Some(&second),
            Some(&group),
            &[],
            Some(&group.id),
        )
        .unwrap();
        let balancer = &config["routing"]["balancers"][0];
        assert_eq!(balancer["fallbackTag"], "block");
        assert_eq!(balancer["strategy"]["type"], "random");
        assert_eq!(balancer["selector"][0], "chain-fixed-00000006-second");
        assert_eq!(config["outbounds"][0]["tag"], "block");
        for (id, len) in [("n1", "00000002"), ("second", "00000006")] {
            let exit = config["outbounds"]
                .as_array()
                .unwrap()
                .iter()
                .find(|out| out["tag"] == format!("chain-fixed-{len}-{id}"))
                .unwrap();
            assert_eq!(
                exit["streamSettings"]["sockopt"]["dialerProxy"],
                format!("g-fixed-{len}-{id}")
            );
        }
        for variable in ["LUMINA_TEST_XRAY", "LUMINA_TEST_PATTCORE"] {
            if let Some(binary) = std::env::var_os(variable) {
                let file = std::env::temp_dir()
                    .join(format!("lumina-fixed-chain-{}.json", uuid::Uuid::new_v4()));
                std::fs::write(&file, serde_json::to_vec(&config).unwrap()).unwrap();
                let mut command = std::process::Command::new(&binary);
                if let Some(parent) = std::path::Path::new(&binary).parent() {
                    command.env("XRAY_LOCATION_ASSET", parent);
                }
                let output = command
                    .args(["run", "-test", "-c"])
                    .arg(&file)
                    .output()
                    .unwrap();
                std::fs::remove_file(file).unwrap();
                assert!(
                    output.status.success(),
                    "{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
    }

    #[test]
    fn resolves_group_hop_profile_for_xray() {
        let profile = sample_profile();
        let plan = GroupPlan {
            id: "g-hop".into(),
            name: "Hop Group".into(),
            kind: GroupKind::Select,
            members: vec![profile.nodes[0].clone()],
            default_tag: Some("node-n1".into()),
            managed: false,
        };
        let settings = AppSettings {
            core_type: CoreType::Xray,
            chain_status: ChainStatus::Unblocker,
            unblocker_mode: ChainMode::Profile,
            unblocker_profile_id: Some("group:g-hop".into()),
            ..Default::default()
        };
        let cfg = generate_xray_config(
            &profile,
            &[],
            &settings,
            &[],
            None,
            None,
            std::slice::from_ref(&plan),
            None,
        )
        .expect("should generate xray config with group hop");
        let outbounds = cfg["outbounds"].as_array().unwrap();
        assert!(outbounds.iter().any(|o| o["tag"] == "unblocker-out"));
        let proxy = outbounds
            .iter()
            .find(|o| o["tag"] == "proxy")
            .expect("proxy outbound");
        assert_eq!(
            proxy["streamSettings"]["sockopt"]["dialerProxy"],
            "unblocker-out"
        );
    }

    #[test]
    fn unencrypted_vless_with_numeric_or_cgnat_host_uses_local_dns_alias() {
        let mut node = sample_profile().nodes[0].clone();
        node.id = "n-num".into();
        node.name = "Numeric Host".into();
        node.server = "1".into();
        node.port = 800;
        node.tls.enabled = false;
        node.method = Some("none".into());
        node.flow = None;
        node.transport.network = "ws".into();

        let mut cgnat = node.clone();
        cgnat.id = "n-cgnat".into();
        cgnat.name = "CGNAT Host".into();
        cgnat.server = "100.64.0.1".into();
        cgnat.method = None;

        let mut dns_hosts = BTreeMap::new();
        let settings = AppSettings::default();
        let ob1 = build_xray_node_outbound("t1", &node, &settings, None, &mut dns_hosts).unwrap();
        let ob2 = build_xray_node_outbound("t2", &cgnat, &settings, None, &mut dns_hosts).unwrap();

        assert_eq!(ob1["settings"]["address"], "lumina-vless-n-num");
        assert_eq!(dns_hosts.get("lumina-vless-n-num").map(String::as_str), Some("1"));
        assert_eq!(ob2["settings"]["address"], "lumina-vless-n-cgnat");
        assert_eq!(
            dns_hosts.get("lumina-vless-n-cgnat").map(String::as_str),
            Some("100.64.0.1")
        );
    }

    #[test]
    fn generates_auto_balancer_when_auto_select_enabled_with_multiple_nodes() {
        let mut profile = sample_profile();
        let mut fast = profile.nodes[0].clone();
        fast.id = "n-fast".into();
        fast.name = "Fast DE".into();
        fast.country_code = Some("DE".into());
        fast.latency_ms = Some(35);
        fast.uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        fast.tls.reality_public_key = None;
        fast.tls.reality_short_id = None;
        fast.flow = None;

        profile.nodes[0].latency_ms = Some(220);
        profile.nodes[0].country_code = Some("DE".into());
        profile.nodes[0].uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        profile.nodes[0].tls.reality_public_key = None;
        profile.nodes[0].tls.reality_short_id = None;
        profile.nodes[0].flow = None;

        let mut us = fast.clone();
        us.id = "n-us".into();
        us.name = "US".into();
        us.country_code = Some("US".into());
        us.latency_ms = Some(20);

        profile.nodes.push(fast);
        profile.nodes.push(us);
        profile.active_node_id = Some("n1".into());

        let settings = AppSettings {
            core_type: CoreType::Xray,
            auto_select: true,
            preferred_country: Some("DE".into()),
            max_active_servers: 2,
            ..Default::default()
        };

        let cfg = generate_xray_config(
            &profile,
            std::slice::from_ref(&profile),
            &settings,
            &[],
            None,
            None,
            &[],
            None,
        )
        .expect("should build auto balancer for xray");

        let balancers = cfg["routing"]["balancers"].as_array().unwrap();
        assert_eq!(balancers[0]["tag"], "bal-auto");
        assert_eq!(balancers[0]["strategy"]["type"], "leastPing");
        assert_eq!(balancers[0]["selector"], json!(["g-auto-"]));

        let outbounds = cfg["outbounds"].as_array().unwrap();
        let auto_tags: Vec<&str> = outbounds
            .iter()
            .filter_map(|o| o["tag"].as_str())
            .filter(|t| t.starts_with("g-auto-"))
            .collect();
        // Preferred country DE excludes US (and Hy2 n2 is unsupported by Xray),
        // ordered fastest-first.
        assert_eq!(auto_tags, vec!["g-auto-n-fast", "g-auto-n1"]);
        let default_rule = cfg["routing"]["rules"].as_array().unwrap().last().unwrap();
        assert_eq!(default_rule["balancerTag"], "bal-auto");
    }

    #[test]
    fn latency_probe_config_builds_per_node_inbounds_and_records_unsupported_errors() {
        let mut vless = sample_profile().nodes[0].clone();
        vless.id = "n-vless".into();
        vless.method = Some("mlkem768x25519plus.native.0rtt.abc".into());

        let mut hy2 = sample_profile().nodes[0].clone();
        hy2.id = "n-hy2".into();
        hy2.protocol = ProxyProtocol::Hysteria2;

        let (cfg, errs) =
            build_xray_latency_probe_config(&[vless, hy2], &[30001, 30002], &AppSettings::default());

        assert_eq!(cfg["inbounds"].as_array().unwrap().len(), 1);
        assert_eq!(cfg["outbounds"].as_array().unwrap().len(), 1);
        assert_eq!(cfg["routing"]["rules"].as_array().unwrap().len(), 1);

        let outbound = &cfg["outbounds"][0];
        assert_eq!(
            outbound["settings"]["encryption"],
            "mlkem768x25519plus.native.0rtt.abc"
        );
        assert!(outbound["settings"]["vnext"].is_array());
        assert!(errs.contains_key("n-hy2"));
        assert!(!errs.contains_key("n-vless"));
    }
}
