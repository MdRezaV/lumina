use serde_json::{json, Value};

use crate::models::{
    AppSettings, Profile, ProxyMode, ProxyNode, ProxyProtocol, RegionPreset, RouteRule, RuleAction,
    RuleMatchType,
};

pub fn node_tag(node: &ProxyNode) -> String {
    format!("node-{}", node.id)
}

fn build_transport(node: &ProxyNode) -> Option<Value> {
    match node.transport.network.as_str() {
        "ws" => {
            let mut ws = json!({ "type": "ws" });
            if let Some(path) = &node.transport.path {
                ws["path"] = json!(path);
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
                http["path"] = json!(path);
            }
            if let Some(host) = &node.transport.host {
                http["host"] = json!([host]);
            }
            Some(http)
        }
        "httpupgrade" => {
            let mut hu = json!({ "type": "httpupgrade" });
            if let Some(path) = &node.transport.path {
                hu["path"] = json!(path);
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
        "insecure": node.tls.insecure,
    });
    if let Some(sni) = &node.tls.server_name {
        if !sni.is_empty() {
            tls["server_name"] = json!(sni);
        }
    }
    if !node.tls.alpn.is_empty() {
        tls["alpn"] = json!(node.tls.alpn);
    }
    if let Some(fp) = &node.tls.fingerprint {
        if !fp.is_empty() {
            tls["utls"] = json!({
                "enabled": true,
                "fingerprint": fp
            });
        }
    }
    if let Some(pbk) = &node.tls.reality_public_key {
        if !pbk.is_empty() {
            tls["reality"] = json!({
                "enabled": true,
                "public_key": pbk,
                "short_id": node.tls.reality_short_id.clone().unwrap_or_default()
            });
        }
    }
    if settings.tls_fragment {
        tls["fragment"] = json!(true);
        tls["fragment_fallback_delay"] = json!("500ms");
    }
    Some(tls)
}

fn build_node_outbound(node: &ProxyNode, settings: &AppSettings) -> Value {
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
            json!({
                "type": "wireguard",
                "tag": tag,
                "server": node.server,
                "server_port": node.port,
                "private_key": node.uuid_or_password,
            })
        }
    };

    if settings.enable_mux
        && matches!(
            node.protocol,
            ProxyProtocol::Vless | ProxyProtocol::Vmess | ProxyProtocol::Trojan | ProxyProtocol::Shadowsocks
        )
        && node.flow.as_deref().unwrap_or("").is_empty()
    {
        out["multiplex"] = json!({
            "enabled": true,
            "protocol": "h2mux",
            "max_connections": 4
        });
    }

    out
}

fn build_dns_server(tag: &str, raw: &str, detour: Option<&str>) -> Value {
    let trimmed = raw.trim();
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
                if host.parse::<std::net::IpAddr>().is_err() && tag != "direct-dns" {
                    o["domain_resolver"] = json!("direct-dns");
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
                if host.parse::<std::net::IpAddr>().is_err() && tag != "direct-dns" {
                    o["domain_resolver"] = json!("direct-dns");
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

pub fn generate_singbox_config(
    profile: &Profile,
    settings: &AppSettings,
    rules: &[RouteRule],
) -> Value {
    let listen_addr = if settings.allow_lan {
        "0.0.0.0"
    } else {
        "127.0.0.1"
    };

    let mut inbounds = vec![
        json!({
            "type": "mixed",
            "tag": "mixed-in",
            "listen": listen_addr,
            "listen_port": settings.mixed_port
        }),
        json!({
            "type": "http",
            "tag": "http-in",
            "listen": listen_addr,
            "listen_port": settings.http_port
        }),
    ];

    if settings.proxy_mode == ProxyMode::Tun {
        inbounds.push(json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": "lumina0",
            "address": ["172.19.0.1/30"],
            "mtu": 9000,
            "auto_route": true,
            "strict_route": true,
            "stack": "system"
        }));
    }

    let node_tags: Vec<String> = profile.nodes.iter().map(node_tag).collect();
    let mut selector_outbounds = vec!["auto".to_string()];
    selector_outbounds.extend(node_tags.clone());

    let default_tag = profile
        .active_node_id
        .as_ref()
        .and_then(|id| profile.nodes.iter().find(|n| &n.id == id))
        .map(node_tag)
        .or_else(|| node_tags.first().cloned())
        .unwrap_or_else(|| "direct".to_string());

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
            "outbounds": if node_tags.is_empty() { vec!["direct".to_string()] } else { node_tags },
            "url": "http://www.gstatic.com/generate_204",
            "interval": "5m",
            "tolerance": 50
        }),
    ];

    for node in &profile.nodes {
        outbounds.push(build_node_outbound(node, settings));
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

    if settings.region_preset != RegionPreset::Global {
        route_rules.push(json!({
            "ip_is_private": true,
            "outbound": "direct"
        }));
    }

    match settings.region_preset {
        RegionPreset::Iran => {
            route_rules.push(json!({
                "domain_suffix": [".ir"],
                "outbound": "direct"
            }));
        }
        RegionPreset::China => {
            route_rules.push(json!({
                "domain_suffix": [".cn"],
                "outbound": "direct"
            }));
        }
        RegionPreset::Russia => {
            route_rules.push(json!({
                "domain_suffix": [".ru", ".su", ".xn--p1ai"],
                "outbound": "direct"
            }));
        }
        RegionPreset::Global | RegionPreset::BypassLan => {}
    }

    for rule in rules.iter().filter(|r| r.enabled && !r.value.trim().is_empty()) {
        let val = rule.value.trim();
        let mut obj = match rule.match_type {
            RuleMatchType::Domain => json!({ "domain": [val] }),
            RuleMatchType::DomainSuffix => json!({ "domain_suffix": [val] }),
            RuleMatchType::DomainKeyword => json!({ "domain_keyword": [val] }),
            RuleMatchType::IpCidr => json!({ "ip_cidr": [val] }),
            RuleMatchType::Port => {
                if let Ok(port) = val.parse::<u16>() {
                    json!({ "port": [port] })
                } else {
                    continue;
                }
            }
        };
        match rule.action {
            RuleAction::Proxy => obj["outbound"] = json!("proxy"),
            RuleAction::Direct => obj["outbound"] = json!("direct"),
            RuleAction::Block => obj["action"] = json!("reject"),
        }
        route_rules.push(obj);
    }

    let dns_config = json!({
        "servers": [
            build_dns_server("remote-dns", &settings.remote_dns, Some("proxy")),
            build_dns_server("direct-dns", &settings.direct_dns, None)
        ],
        "final": "remote-dns"
    });

    json!({
        "log": {
            "level": "info",
            "timestamp": true
        },
        "dns": dns_config,
        "inbounds": inbounds,
        "outbounds": outbounds,
        "route": {
            "rules": route_rules,
            "auto_detect_interface": true,
            "default_domain_resolver": "direct-dns",
            "final": "proxy"
        },
        "experimental": {
            "clash_api": {
                "external_controller": format!("127.0.0.1:{}", settings.clash_api_port)
            }
        }
    })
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

        let cfg = generate_singbox_config(&profile, &settings, &rules);
        assert_eq!(cfg["inbounds"].as_array().unwrap().len(), 2);
        assert_eq!(cfg["dns"]["servers"][0]["type"], "https");
        assert_eq!(cfg["dns"]["servers"][1]["type"], "udp");
        assert_eq!(cfg["route"]["default_domain_resolver"], "direct-dns");
        assert_eq!(cfg["route"]["rules"][0]["action"], "sniff");
        assert_eq!(cfg["route"]["rules"][1]["action"], "hijack-dns");
        let outbounds = cfg["outbounds"].as_array().unwrap();
        assert_eq!(outbounds[0]["tag"], "proxy");
        assert_eq!(outbounds[0]["default"], "node-n1");
        assert_eq!(outbounds[2]["type"], "vless");
        assert_eq!(outbounds[2]["tls"]["reality"]["public_key"], "pbk123");
        assert_eq!(outbounds[3]["type"], "hysteria2");
        assert_eq!(outbounds[3]["obfs"]["type"], "salamander");
        assert_eq!(
            cfg["experimental"]["clash_api"]["external_controller"],
            "127.0.0.1:16756"
        );
    }
}
