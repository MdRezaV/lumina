use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use crate::graph::RoutingGraph;
use crate::models::{
    AppSettings, ChainMode, ChainStatus, CoreLogLevel, GroupKind, GroupPlan, Ipv6Mode, Profile,
    ProxyGroup, ProxyMode, ProxyNode, ProxyProtocol, RegionPreset, RouteRule, RuleAction,
    RuleMatchType, Setup, TunStack, WarpConfig, XrayGroupPlan,
};

fn mihomo_log_level(level: &CoreLogLevel) -> &'static str {
    match level {
        CoreLogLevel::Trace | CoreLogLevel::Debug => "debug",
        CoreLogLevel::Info => "info",
        CoreLogLevel::Warn => "warning",
        CoreLogLevel::Error => "error",
    }
}

fn mihomo_tun_stack(stack: &TunStack) -> &'static str {
    match stack {
        TunStack::System => "system",
        TunStack::Gvisor => "gvisor",
        TunStack::Mixed => "mixed",
    }
}

fn sanitize_fingerprint(fp: Option<&str>) -> Option<&str> {
    let trimmed = fp?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn apply_transport(obj: &mut Map<String, Value>, node: &ProxyNode) {
    let net = node.transport.network.trim().to_ascii_lowercase();
    match net.as_str() {
        "ws" | "websocket" => {
            obj.insert("network".into(), json!("ws"));
            let mut ws_opts = Map::new();
            if let Some(path) = node
                .transport
                .path
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                ws_opts.insert("path".into(), json!(path));
            }
            if let Some(host) = node
                .transport
                .host
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty())
            {
                ws_opts.insert("headers".into(), json!({ "Host": host }));
            }
            if !ws_opts.is_empty() {
                obj.insert("ws-opts".into(), Value::Object(ws_opts));
            }
        }
        "grpc" => {
            obj.insert("network".into(), json!("grpc"));
            if let Some(svc) = node
                .transport
                .service_name
                .as_deref()
                .or(node.transport.path.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                obj.insert("grpc-opts".into(), json!({ "grpc-service-name": svc }));
            }
        }
        "h2" | "http" => {
            obj.insert("network".into(), json!("h2"));
            let mut h2_opts = Map::new();
            if let Some(path) = node
                .transport
                .path
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                h2_opts.insert("path".into(), json!(path));
            }
            if let Some(host) = node
                .transport
                .host
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty())
            {
                let hosts: Vec<&str> = host
                    .split(',')
                    .map(str::trim)
                    .filter(|h| !h.is_empty())
                    .collect();
                if !hosts.is_empty() {
                    h2_opts.insert("host".into(), json!(hosts));
                }
            }
            if !h2_opts.is_empty() {
                obj.insert("h2-opts".into(), Value::Object(h2_opts));
            }
        }
        "httpupgrade" => {
            obj.insert("network".into(), json!("ws"));
            let mut ws_opts = Map::new();
            ws_opts.insert("v2ray-http-upgrade".into(), json!(true));
            if let Some(path) = node
                .transport
                .path
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                ws_opts.insert("path".into(), json!(path));
            }
            if let Some(host) = node
                .transport
                .host
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty())
            {
                ws_opts.insert("headers".into(), json!({ "Host": host }));
            }
            obj.insert("ws-opts".into(), Value::Object(ws_opts));
        }
        _ => {}
    }
}

fn apply_tls(
    obj: &mut Map<String, Value>,
    node: &ProxyNode,
    allow_insecure: bool,
    use_sni_key: bool,
) {
    let insecure = allow_insecure || node.tls.insecure;
    if insecure {
        obj.insert("skip-cert-verify".into(), json!(true));
    }
    if let Some(sni) = node
        .tls
        .server_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let key = if use_sni_key { "sni" } else { "servername" };
        obj.insert(key.into(), json!(sni));
    }
    if !node.tls.alpn.is_empty() {
        obj.insert("alpn".into(), json!(node.tls.alpn));
    }
    let has_reality = node
        .tls
        .reality_public_key
        .as_deref()
        .is_some_and(|k| !k.trim().is_empty());
    if let Some(fp) = sanitize_fingerprint(node.tls.fingerprint.as_deref()) {
        obj.insert("client-fingerprint".into(), json!(fp));
    } else if has_reality {
        obj.insert("client-fingerprint".into(), json!("chrome"));
    }
    if let Some(pbk) = node
        .tls
        .reality_public_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        let mut reality = Map::new();
        reality.insert("public-key".into(), json!(pbk));
        if let Some(sid) = node
            .tls
            .reality_short_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            reality.insert("short-id".into(), json!(sid));
        }
        obj.insert("reality-opts".into(), Value::Object(reality));
    }
}

/// Converts a Lumina `ProxyNode` into a Mihomo proxy object.
pub fn build_mihomo_proxy(
    name: &str,
    node: &ProxyNode,
    allow_insecure: bool,
    dialer_proxy: Option<&str>,
) -> Value {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("server".into(), json!(node.server));
    obj.insert("port".into(), json!(node.port));
    obj.insert("udp".into(), json!(true));

    if let Some(dialer) = dialer_proxy.filter(|d| !d.trim().is_empty()) {
        obj.insert("dialer-proxy".into(), json!(dialer));
    }

    match node.protocol {
        ProxyProtocol::Vless => {
            obj.insert("type".into(), json!("vless"));
            obj.insert("uuid".into(), json!(node.uuid_or_password));
            if let Some(flow) = node
                .flow
                .as_deref()
                .map(str::trim)
                .filter(|f| !f.is_empty())
            {
                obj.insert("flow".into(), json!(flow));
            }
            if node.tls.enabled {
                obj.insert("tls".into(), json!(true));
                apply_tls(&mut obj, node, allow_insecure, false);
            }
            apply_transport(&mut obj, node);
        }
        ProxyProtocol::Vmess => {
            obj.insert("type".into(), json!("vmess"));
            obj.insert("uuid".into(), json!(node.uuid_or_password));
            obj.insert("alterId".into(), json!(0));
            let cipher = node
                .method
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or("auto");
            obj.insert("cipher".into(), json!(cipher));
            if node.tls.enabled {
                obj.insert("tls".into(), json!(true));
                apply_tls(&mut obj, node, allow_insecure, false);
            }
            apply_transport(&mut obj, node);
        }
        ProxyProtocol::Trojan => {
            obj.insert("type".into(), json!("trojan"));
            obj.insert("password".into(), json!(node.uuid_or_password));
            apply_tls(&mut obj, node, allow_insecure, true);
            apply_transport(&mut obj, node);
        }
        ProxyProtocol::Shadowsocks => {
            obj.insert("type".into(), json!("ss"));
            let cipher = node
                .method
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or("aes-256-gcm");
            obj.insert("cipher".into(), json!(cipher));
            obj.insert("password".into(), json!(node.uuid_or_password));
        }
        ProxyProtocol::Hysteria2 => {
            obj.insert("type".into(), json!("hysteria2"));
            obj.insert("password".into(), json!(node.uuid_or_password));
            if let Some(obfs) = node
                .obfs
                .as_deref()
                .map(str::trim)
                .filter(|o| !o.is_empty())
            {
                obj.insert("obfs".into(), json!(obfs));
                if let Some(obfs_pw) = node
                    .obfs_password
                    .as_deref()
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                {
                    obj.insert("obfs-password".into(), json!(obfs_pw));
                }
            }
            apply_tls(&mut obj, node, allow_insecure, true);
        }
        ProxyProtocol::Tuic => {
            obj.insert("type".into(), json!("tuic"));
            let (uuid, password) = node
                .uuid_or_password
                .split_once(':')
                .map(|(u, p)| (u.trim(), p.trim()))
                .unwrap_or((node.uuid_or_password.trim(), ""));
            obj.insert("uuid".into(), json!(uuid));
            if !password.is_empty() {
                obj.insert("password".into(), json!(password));
            }
            let cc = node
                .congestion_control
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .unwrap_or("bbr");
            obj.insert("congestion-controller".into(), json!(cc));
            obj.insert("udp-relay-mode".into(), json!("native"));
            apply_tls(&mut obj, node, allow_insecure, true);
        }
        ProxyProtocol::Wireguard => {
            obj.insert("type".into(), json!("wireguard"));
            let ip = node
                .transport
                .path
                .as_deref()
                .and_then(|s| s.split(',').next())
                .map(|s| s.trim().split('/').next().unwrap_or(s.trim()))
                .filter(|s| !s.is_empty())
                .unwrap_or("172.16.0.2");
            obj.insert("ip".into(), json!(ip));
            obj.insert("private-key".into(), json!(node.uuid_or_password));
            if let Some(peer_pk) = node
                .tls
                .reality_public_key
                .as_deref()
                .or(node.method.as_deref())
                .map(str::trim)
                .filter(|k| !k.is_empty())
            {
                obj.insert("public-key".into(), json!(peer_pk));
            }
            obj.insert("remote-dns-resolve".into(), json!(true));
        }
    }

    Value::Object(obj)
}

fn build_warp_proxy(name: &str, warp: &WarpConfig, dialer_proxy: Option<&str>) -> Value {
    let ip_v4 = warp
        .address_v4
        .trim()
        .split('/')
        .next()
        .unwrap_or("172.16.0.2");
    let ip_v6 = warp
        .address_v6
        .trim()
        .split('/')
        .next()
        .filter(|s| !s.is_empty());
    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("wireguard"));
    obj.insert("server".into(), json!(warp.endpoint_host));
    obj.insert("port".into(), json!(warp.endpoint_port));
    obj.insert("ip".into(), json!(ip_v4));
    if let Some(v6) = ip_v6 {
        obj.insert("ipv6".into(), json!(v6));
    }
    obj.insert("private-key".into(), json!(warp.private_key));
    obj.insert("public-key".into(), json!(warp.peer_public_key));
    if !warp.reserved.is_empty() {
        obj.insert("reserved".into(), json!(warp.reserved));
    }
    obj.insert("mtu".into(), json!(warp.mtu.clamp(1280, 1420)));
    obj.insert("udp".into(), json!(true));
    obj.insert("remote-dns-resolve".into(), json!(true));
    if let Some(dialer) = dialer_proxy.filter(|d| !d.trim().is_empty()) {
        obj.insert("dialer-proxy".into(), json!(dialer));
    }
    Value::Object(obj)
}

fn action_to_mihomo_target(action: &RuleAction) -> &'static str {
    match action {
        RuleAction::Proxy => "proxy",
        RuleAction::Direct => "DIRECT",
        RuleAction::Block => "REJECT",
    }
}

fn build_mihomo_rules(rules: &[RouteRule], settings: &AppSettings) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    if settings.bypass_lan || settings.region_preset != RegionPreset::Global {
        for cidr in [
            "10.0.0.0/8",
            "127.0.0.0/8",
            "172.16.0.0/12",
            "192.168.0.0/16",
            "169.254.0.0/16",
            "::1/128",
            "fc00::/7",
            "fe80::/10",
        ] {
            out.push(format!("IP-CIDR,{cidr},DIRECT,no-resolve"));
        }
    }

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let value = rule.value.trim();
        if value.is_empty() {
            continue;
        }
        let target = action_to_mihomo_target(&rule.action);
        let formatted = match rule.match_type {
            RuleMatchType::Domain => format!("DOMAIN,{value},{target}"),
            RuleMatchType::DomainSuffix => format!("DOMAIN-SUFFIX,{value},{target}"),
            RuleMatchType::DomainKeyword => format!("DOMAIN-KEYWORD,{value},{target}"),
            RuleMatchType::IpCidr => format!("IP-CIDR,{value},{target},no-resolve"),
            RuleMatchType::Port => format!("DST-PORT,{value},{target}"),
            RuleMatchType::ProcessName => format!("PROCESS-NAME,{value},{target}"),
            RuleMatchType::ProcessPath => format!("PROCESS-PATH,{value},{target}"),
        };
        out.push(formatted);
    }

    match settings.region_preset {
        RegionPreset::Iran => {
            out.push("DOMAIN-SUFFIX,ir,DIRECT".to_string());
            out.push("DOMAIN-SUFFIX,xn--mgba3a4f16a,DIRECT".to_string());
        }
        RegionPreset::China => {
            out.push("DOMAIN-SUFFIX,cn,DIRECT".to_string());
        }
        RegionPreset::Russia => {
            out.push("DOMAIN-SUFFIX,ru,DIRECT".to_string());
            out.push("DOMAIN-SUFFIX,su,DIRECT".to_string());
        }
        RegionPreset::Global | RegionPreset::BypassLan => {}
    }

    out.push("MATCH,proxy".to_string());
    out
}

fn build_dns_config(settings: &AppSettings) -> Value {
    let remote = settings.remote_dns.trim();
    let direct = settings.direct_dns.trim();
    let nameserver = if remote.is_empty() {
        vec!["https://1.1.1.1/dns-query".to_string()]
    } else {
        vec![remote.to_string()]
    };
    let direct_ns = if direct.is_empty() {
        vec!["1.1.1.1".to_string(), "8.8.8.8".to_string()]
    } else {
        vec![direct.to_string()]
    };
    let mut dns = Map::new();
    dns.insert("enable".into(), json!(true));
    dns.insert("ipv6".into(), json!(settings.ipv6_mode != Ipv6Mode::Disable));
    dns.insert(
        "enhanced-mode".into(),
        json!(if settings.fake_ip {
            "fake-ip"
        } else {
            "redir-host"
        }),
    );
    if settings.fake_ip {
        dns.insert("fake-ip-range".into(), json!("198.18.0.1/16"));
    }
    dns.insert("default-nameserver".into(), json!(["1.1.1.1", "8.8.8.8"]));
    dns.insert("nameserver".into(), json!(nameserver));
    dns.insert("proxy-server-nameserver".into(), json!(direct_ns));

    if settings.enable_dns_routing && !settings.dns_rules.is_empty() {
        let mut policy = Map::new();
        for rule in &settings.dns_rules {
            if !rule.enabled {
                continue;
            }
            let suffix = rule.domain_suffix.trim().trim_start_matches('.');
            let server = rule.server.trim();
            if !suffix.is_empty() && !server.is_empty() {
                policy.insert(format!("+.{suffix}"), json!([server]));
            }
        }
        if !policy.is_empty() {
            dns.insert("nameserver-policy".into(), Value::Object(policy));
        }
    }

    Value::Object(dns)
}

fn node_tag(prefix: &str, node_id: &str, used: &mut HashSet<String>) -> String {
    let base = format!("{prefix}-{node_id}");
    if used.insert(base.clone()) {
        return base;
    }
    let mut idx = 2usize;
    loop {
        let candidate = format!("{base}-{idx}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        idx += 1;
    }
}

/// Generates a Mihomo (Clash Meta) JSON configuration compatible with `-f`.
pub fn generate_mihomo_config(
    profile: &Profile,
    all_profiles: &[Profile],
    settings: &AppSettings,
    rules: &[RouteRule],
    _xray_group: Option<&XrayGroupPlan>,
    plans: &[GroupPlan],
    active_group_id: Option<&str>,
) -> Value {
    let mut used_tags: HashSet<String> = HashSet::new();
    let mut proxies: Vec<Value> = Vec::new();
    let mut proxy_groups: Vec<Value> = Vec::new();

    // Reserve built-in and top-level group names.
    used_tags.insert("proxy".into());
    used_tags.insert("auto".into());
    used_tags.insert("DIRECT".into());
    used_tags.insert("REJECT".into());

    let mut profile_tags: Vec<String> = Vec::new();
    let mut node_id_to_tag: HashMap<String, String> = HashMap::new();

    for node in &profile.nodes {
        let tag = node_tag("node", &node.id, &mut used_tags);
        proxies.push(build_mihomo_proxy(&tag, node, settings.allow_insecure, None));
        node_id_to_tag.insert(node.id.clone(), tag.clone());
        profile_tags.push(tag);
    }

    let test_url = if settings.connection_test_url.trim().is_empty() {
        "http://www.gstatic.com/generate_204"
    } else {
        settings.connection_test_url.trim()
    };
    let interval = settings.url_test_interval_secs.clamp(30, 86400);
    let tolerance = settings.url_test_tolerance_ms.clamp(0, 5000);

    // Optional chain hop (Unblocker / ExtraSecurity).
    let chain_tag: Option<String> = match settings.chain_status {
        ChainStatus::None => None,
        ChainStatus::ExtraSecurity => {
            let tag = "extra-security-out".to_string();
            match settings.extra_security_mode {
                ChainMode::Warp => settings.warp_config.as_ref().map(|warp| {
                    used_tags.insert(tag.clone());
                    proxies.push(build_warp_proxy(&tag, warp, None));
                    tag
                }),
                ChainMode::Profile => settings
                    .extra_security_profile_id
                    .as_deref()
                    .and_then(|pid| all_profiles.iter().find(|p| p.id == pid))
                    .and_then(|p| {
                        p.active_node_id
                            .as_deref()
                            .and_then(|nid| p.nodes.iter().find(|n| n.id == nid))
                            .or_else(|| p.nodes.first())
                    })
                    .map(|node| {
                        used_tags.insert(tag.clone());
                        proxies.push(build_mihomo_proxy(
                            &tag,
                            node,
                            settings.allow_insecure,
                            None,
                        ));
                        tag
                    }),
            }
        }
        ChainStatus::Unblocker => {
            let tag = "unblocker-out".to_string();
            match settings.unblocker_mode {
                ChainMode::Warp => settings.warp_config.as_ref().map(|warp| {
                    used_tags.insert(tag.clone());
                    proxies.push(build_warp_proxy(&tag, warp, None));
                    tag
                }),
                ChainMode::Profile => settings
                    .unblocker_profile_id
                    .as_deref()
                    .and_then(|pid| all_profiles.iter().find(|p| p.id == pid))
                    .and_then(|p| {
                        p.active_node_id
                            .as_deref()
                            .and_then(|nid| p.nodes.iter().find(|n| n.id == nid))
                            .or_else(|| p.nodes.first())
                    })
                    .map(|node| {
                        used_tags.insert(tag.clone());
                        proxies.push(build_mihomo_proxy(
                            &tag,
                            node,
                            settings.allow_insecure,
                            None,
                        ));
                        tag
                    }),
            }
        }
    };

    // Build proxy groups for configured GroupPlans.
    let mut active_group_tag: Option<String> = None;
    for plan in plans {
        if plan.members.is_empty() {
            continue;
        }
        let g_tag = format!("group-{}", plan.id);
        let mut member_tags: Vec<String> = Vec::new();
        for member in &plan.members {
            let m_tag = node_tag(&format!("g-{}", plan.id), &member.id, &mut used_tags);
            proxies.push(build_mihomo_proxy(
                &m_tag,
                member,
                settings.allow_insecure,
                None,
            ));
            member_tags.push(m_tag);
        }
        if active_group_id == Some(plan.id.as_str()) {
            active_group_tag = Some(g_tag.clone());
        }
        let group_obj = match plan.kind {
            GroupKind::Select => json!({
                "name": g_tag,
                "type": "select",
                "proxies": member_tags,
            }),
            GroupKind::UrlTest => json!({
                "name": g_tag,
                "type": "url-test",
                "url": test_url,
                "interval": interval,
                "tolerance": tolerance,
                "proxies": member_tags,
            }),
            GroupKind::Fallback => json!({
                "name": g_tag,
                "type": "fallback",
                "url": test_url,
                "interval": interval,
                "proxies": member_tags,
            }),
        };
        proxy_groups.push(group_obj);
    }

    // Build top-level `proxy` selector and optional `auto` url-test group.
    let mut selector_members: Vec<String> = Vec::new();
    if let Some(chain) = &chain_tag {
        selector_members.push(chain.clone());
    }
    if let Some(gtag) = &active_group_tag {
        selector_members.push(gtag.clone());
    }
    let has_auto = profile_tags.len() > 1;
    if has_auto && settings.auto_select {
        selector_members.push("auto".into());
    }
    if let Some(active_id) = profile.active_node_id.as_deref() {
        if let Some(tag) = node_id_to_tag.get(active_id) {
            if !selector_members.contains(tag) {
                selector_members.push(tag.clone());
            }
        }
    }
    if has_auto && !settings.auto_select {
        selector_members.push("auto".into());
    }
    for tag in &profile_tags {
        if !selector_members.contains(tag) {
            selector_members.push(tag.clone());
        }
    }
    if selector_members.is_empty() {
        selector_members.push("DIRECT".into());
    }

    let mut top_groups: Vec<Value> = vec![json!({
        "name": "proxy",
        "type": "select",
        "proxies": selector_members,
    })];
    if has_auto {
        top_groups.push(json!({
            "name": "auto",
            "type": "url-test",
            "url": test_url,
            "interval": interval,
            "tolerance": tolerance,
            "proxies": profile_tags,
        }));
    }
    top_groups.extend(proxy_groups);

    // Build base config object.
    let mut cfg = Map::new();
    let bind_addr = if settings.allow_lan {
        let host = settings.proxy_listen_host.trim();
        if host.is_empty() {
            "0.0.0.0"
        } else {
            host
        }
    } else {
        "127.0.0.1"
    };
    cfg.insert("allow-lan".into(), json!(settings.allow_lan));
    cfg.insert("bind-address".into(), json!(bind_addr));
    cfg.insert("mode".into(), json!("rule"));
    cfg.insert(
        "log-level".into(),
        json!(mihomo_log_level(&settings.core_log_level)),
    );
    cfg.insert("ipv6".into(), json!(settings.ipv6_mode != Ipv6Mode::Disable));
    cfg.insert("unified-delay".into(), json!(true));
    cfg.insert("tcp-concurrent".into(), json!(true));

    if settings.http_port == 0 || settings.http_port == settings.mixed_port {
        cfg.insert("mixed-port".into(), json!(settings.mixed_port));
    } else {
        cfg.insert("socks-port".into(), json!(settings.mixed_port));
        cfg.insert("port".into(), json!(settings.http_port));
    }

    cfg.insert(
        "external-controller".into(),
        json!(format!("127.0.0.1:{}", settings.clash_api_port)),
    );
    cfg.insert("dns".into(), build_dns_config(settings));

    if settings.proxy_mode == ProxyMode::Tun {
        cfg.insert(
            "tun".into(),
            json!({
                "enable": true,
                "stack": mihomo_tun_stack(&settings.tun_stack),
                "auto-route": true,
                "auto-detect-interface": true,
                "strict-route": settings.strict_route,
                "mtu": settings.tun_mtu.clamp(1280, 65535),
                "dns-hijack": ["any:53", "tcp://any:53"],
            }),
        );
    }

    cfg.insert("proxies".into(), Value::Array(proxies));
    cfg.insert("proxy-groups".into(), Value::Array(top_groups));
    cfg.insert("rules".into(), json!(build_mihomo_rules(rules, settings)));

    Value::Object(cfg)
}

/// Compiles a routing graph setup to a Mihomo config when applicable.
pub fn compile_graph_to_mihomo(
    _graph: &RoutingGraph,
    setup: &Setup,
    profiles: &[Profile],
    groups: &[ProxyGroup],
    settings: &AppSettings,
) -> Result<Option<(Value, HashSet<String>)>, String> {
    let profile = setup
        .profile_id
        .as_deref()
        .and_then(|pid| profiles.iter().find(|p| p.id == pid))
        .or_else(|| profiles.first());
    let Some(profile) = profile else {
        return Ok(None);
    };

    let plans = crate::groups::build_group_plans(groups, profiles);
    let cfg = generate_mihomo_config(
        profile,
        profiles,
        settings,
        &setup.rules,
        None,
        &plans,
        setup.group_id.as_deref(),
    );

    let mut configured: HashSet<String> =
        profile.nodes.iter().map(|n| n.id.clone()).collect();
    for plan in &plans {
        configured.extend(plan.members.iter().map(|n| n.id.clone()));
    }
    Ok(Some((cfg, configured)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{TlsSettings, TransportSettings};

    fn sample_node(id: &str, proto: ProxyProtocol, net: &str, tls: bool) -> ProxyNode {
        ProxyNode {
            id: id.into(),
            name: format!("Node {id}"),
            protocol: proto,
            server: "example.com".into(),
            port: 443,
            uuid_or_password: "secret".into(),
            method: Some("aes-256-gcm".into()),
            flow: None,
            obfs: None,
            obfs_password: None,
            congestion_control: None,
            transport: TransportSettings {
                network: net.into(),
                path: Some("/ws".into()),
                host: Some("cdn.example.com".into()),
                service_name: Some("grpc-svc".into()),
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
    fn generates_mihomo_config_with_all_protocols_and_clash_api() {
        let profile = Profile {
            id: "p1".into(),
            name: "Test".into(),
            url: None,
            nodes: vec![
                sample_node("n1", ProxyProtocol::Vless, "ws", true),
                sample_node("n2", ProxyProtocol::Hysteria2, "udp", true),
                sample_node("n3", ProxyProtocol::Shadowsocks, "tcp", false),
            ],
            active_node_id: Some("n1".into()),
            subscription_info: None,
            last_updated: String::new(),
            auto_update_hours: 0,
        };
        let mut settings = AppSettings::default();
        settings.clash_api_port = 16756;
        settings.mixed_port = 12334;
        settings.http_port = 12334;

        let cfg = generate_mihomo_config(&profile, &[], &settings, &[], None, &[], None);
        assert_eq!(cfg["mixed-port"], 12334);
        assert_eq!(cfg["external-controller"], "127.0.0.1:16756");
        assert_eq!(cfg["proxies"].as_array().unwrap().len(), 3);
        assert_eq!(cfg["proxy-groups"][0]["name"], "proxy");
        assert_eq!(cfg["proxy-groups"][0]["type"], "select");
        assert_eq!(cfg["proxy-groups"][1]["name"], "auto");
        assert_eq!(cfg["proxy-groups"][1]["type"], "url-test");
        assert_eq!(cfg["rules"].as_array().unwrap().last().unwrap(), "MATCH,proxy");
    }

    #[test]
    fn reality_node_defaults_client_fingerprint_to_chrome() {
        let mut node = sample_node("r1", ProxyProtocol::Vless, "tcp", true);
        node.tls.reality_public_key = Some("pubkey123".into());
        node.tls.reality_short_id = Some("abcd".into());
        let proxy = build_mihomo_proxy("node-r1", &node, false, None);
        assert_eq!(proxy["client-fingerprint"], "chrome");
        assert_eq!(proxy["reality-opts"]["public-key"], "pubkey123");
        assert_eq!(proxy["reality-opts"]["short-id"], "abcd");
    }
}
