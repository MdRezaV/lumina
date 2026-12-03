use std::collections::HashMap;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use crate::models::{ProxyNode, ProxyProtocol, SubscriptionInfo, TlsSettings, TransportSettings};

fn decode_base64_flexible(raw: &str) -> Option<Vec<u8>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    STANDARD
        .decode(trimmed)
        .or_else(|_| STANDARD_NO_PAD.decode(trimmed))
        .or_else(|_| URL_SAFE.decode(trimmed))
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed))
        .ok()
}

fn decode_url_component(input: &str) -> String {
    url::form_urlencoded::parse(input.as_bytes())
        .map(|(k, v)| {
            if v.is_empty() {
                k.into_owned()
            } else {
                format!("{k}={v}")
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_decode(input: &str) -> String {
    let mut out = Vec::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_map(url: &Url) -> HashMap<String, String> {
    url.query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn is_truthy(val: Option<&String>) -> bool {
    matches!(
        val.map(|s| s.to_lowercase()).as_deref(),
        Some("1") | Some("true") | Some("yes")
    )
}

fn parse_alpn(val: Option<&String>) -> Vec<String> {
    val.map(|s| {
        s.split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

fn parse_vless(line: &str) -> Option<ProxyNode> {
    let url = Url::parse(line).ok()?;
    let server = url.host_str()?.to_string();
    let port = url.port()?;
    let uuid = percent_decode(url.username());
    if uuid.is_empty() {
        return None;
    }
    let params = query_map(&url);
    let fragment = url
        .fragment()
        .map(percent_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));

    let security = params
        .get("security")
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "none".to_string());
    let tls_enabled = matches!(security.as_str(), "tls" | "reality" | "xtls");

    let network = params
        .get("type")
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "tcp".to_string());

    let transport = TransportSettings {
        network,
        path: params.get("path").cloned(),
        host: params.get("host").cloned(),
        service_name: params.get("serviceName").cloned(),
    };

    let tls = TlsSettings {
        enabled: tls_enabled,
        server_name: params
            .get("sni")
            .cloned()
            .or_else(|| params.get("peer").cloned()),
        insecure: is_truthy(params.get("allowInsecure")) || is_truthy(params.get("insecure")),
        alpn: parse_alpn(params.get("alpn")),
        fingerprint: params.get("fp").cloned(),
        reality_public_key: params.get("pbk").cloned(),
        reality_short_id: params.get("sid").cloned(),
    };

    Some(ProxyNode {
        id: Uuid::new_v4().to_string(),
        name: fragment,
        protocol: ProxyProtocol::Vless,
        server,
        port,
        uuid_or_password: uuid,
        method: None,
        flow: params.get("flow").filter(|s| !s.is_empty()).cloned(),
        obfs: None,
        obfs_password: None,
        congestion_control: None,
        transport,
        tls,
        raw_uri: line.to_string(),
        latency_ms: None,
    })
}

fn parse_vmess(line: &str) -> Option<ProxyNode> {
    let encoded = line.strip_prefix("vmess://")?.trim();
    let decoded_bytes = decode_base64_flexible(encoded)?;
    let v: Value = serde_json::from_slice(&decoded_bytes).ok()?;

    let server = v.get("add")?.as_str()?.trim().to_string();
    let port = match v.get("port")? {
        Value::Number(n) => n.as_u64()? as u16,
        Value::String(s) => s.trim().parse::<u16>().ok()?,
        _ => return None,
    };
    let uuid = v.get("id")?.as_str()?.trim().to_string();
    if server.is_empty() || uuid.is_empty() {
        return None;
    }

    let name = v
        .get("ps")
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));

    let network = v
        .get("net")
        .and_then(|x| x.as_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "tcp".to_string());

    let path = v
        .get("path")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    let host = v
        .get("host")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    let tls_str = v
        .get("tls")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_lowercase();
    let tls_enabled = tls_str == "tls";

    let sni = v
        .get("sni")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| host.clone());

    let alpn = v
        .get("alpn")
        .and_then(|x| x.as_str())
        .map(|s| {
            s.split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let method = v
        .get("scy")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    Some(ProxyNode {
        id: Uuid::new_v4().to_string(),
        name,
        protocol: ProxyProtocol::Vmess,
        server,
        port,
        uuid_or_password: uuid,
        method,
        flow: None,
        obfs: None,
        obfs_password: None,
        congestion_control: None,
        transport: TransportSettings {
            network: network.clone(),
            path: if network == "grpc" { None } else { path.clone() },
            host,
            service_name: if network == "grpc" { path } else { None },
        },
        tls: TlsSettings {
            enabled: tls_enabled,
            server_name: sni,
            insecure: v
                .get("allowInsecure")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            alpn,
            fingerprint: v
                .get("fp")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty()),
            reality_public_key: None,
            reality_short_id: None,
        },
        raw_uri: line.to_string(),
        latency_ms: None,
    })
}

fn parse_trojan(line: &str) -> Option<ProxyNode> {
    let url = Url::parse(line).ok()?;
    let server = url.host_str()?.to_string();
    let port = url.port().unwrap_or(443);
    let password = percent_decode(url.username());
    if password.is_empty() {
        return None;
    }
    let params = query_map(&url);
    let name = url
        .fragment()
        .map(percent_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));

    let security = params
        .get("security")
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "tls".to_string());

    let network = params
        .get("type")
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "tcp".to_string());

    Some(ProxyNode {
        id: Uuid::new_v4().to_string(),
        name,
        protocol: ProxyProtocol::Trojan,
        server: server.clone(),
        port,
        uuid_or_password: password,
        method: None,
        flow: None,
        obfs: None,
        obfs_password: None,
        congestion_control: None,
        transport: TransportSettings {
            network,
            path: params.get("path").cloned(),
            host: params.get("host").cloned(),
            service_name: params.get("serviceName").cloned(),
        },
        tls: TlsSettings {
            enabled: security != "none",
            server_name: params
                .get("sni")
                .cloned()
                .or_else(|| params.get("peer").cloned())
                .or(Some(server)),
            insecure: is_truthy(params.get("allowInsecure")) || is_truthy(params.get("insecure")),
            alpn: parse_alpn(params.get("alpn")),
            fingerprint: params.get("fp").cloned(),
            reality_public_key: params.get("pbk").cloned(),
            reality_short_id: params.get("sid").cloned(),
        },
        raw_uri: line.to_string(),
        latency_ms: None,
    })
}

fn parse_shadowsocks(line: &str) -> Option<ProxyNode> {
    let rest = line.strip_prefix("ss://")?.trim();
    let (main_part, name_part) = match rest.split_once('#') {
        Some((m, f)) => (m, Some(percent_decode(f))),
        None => (rest, None),
    };
    let (addr_part, _query_part) = main_part.split_once('?').unwrap_or((main_part, ""));

    let (method, password, server, port) = if let Some((userinfo, hostport)) = addr_part.split_once('@')
    {
        let decoded_userinfo = if userinfo.contains(':') {
            userinfo.to_string()
        } else {
            let bytes = decode_base64_flexible(userinfo)?;
            String::from_utf8(bytes).ok()?
        };
        let (method, password) = decoded_userinfo.split_once(':')?;
        let (server, port_str) = hostport.rsplit_once(':')?;
        let server_clean = server.trim_start_matches('[').trim_end_matches(']');
        let port = port_str.parse::<u16>().ok()?;
        (
            method.to_string(),
            password.to_string(),
            server_clean.to_string(),
            port,
        )
    } else {
        // Legacy full-base64 ss://base64(method:password@host:port)
        let bytes = decode_base64_flexible(addr_part)?;
        let decoded = String::from_utf8(bytes).ok()?;
        let (userinfo, hostport) = decoded.split_once('@')?;
        let (method, password) = userinfo.split_once(':')?;
        let (server, port_str) = hostport.rsplit_once(':')?;
        let server_clean = server.trim_start_matches('[').trim_end_matches(']');
        let port = port_str.parse::<u16>().ok()?;
        (
            method.to_string(),
            password.to_string(),
            server_clean.to_string(),
            port,
        )
    };

    let name = name_part
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));

    Some(ProxyNode {
        id: Uuid::new_v4().to_string(),
        name,
        protocol: ProxyProtocol::Shadowsocks,
        server,
        port,
        uuid_or_password: password,
        method: Some(method),
        flow: None,
        obfs: None,
        obfs_password: None,
        congestion_control: None,
        transport: TransportSettings {
            network: "tcp".to_string(),
            ..Default::default()
        },
        tls: TlsSettings::default(),
        raw_uri: line.to_string(),
        latency_ms: None,
    })
}

fn parse_hysteria2(line: &str) -> Option<ProxyNode> {
    let normalized = if line.starts_with("hy2://") {
        line.replacen("hy2://", "hysteria2://", 1)
    } else {
        line.to_string()
    };
    let url = Url::parse(&normalized).ok()?;
    let server = url.host_str()?.to_string();
    let port = url.port().unwrap_or(443);
    let password = percent_decode(url.username());
    let params = query_map(&url);
    let name = url
        .fragment()
        .map(percent_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));

    Some(ProxyNode {
        id: Uuid::new_v4().to_string(),
        name,
        protocol: ProxyProtocol::Hysteria2,
        server: server.clone(),
        port,
        uuid_or_password: password,
        method: None,
        flow: None,
        obfs: params.get("obfs").cloned(),
        obfs_password: params.get("obfs-password").cloned(),
        congestion_control: None,
        transport: TransportSettings {
            network: "udp".to_string(),
            ..Default::default()
        },
        tls: TlsSettings {
            enabled: true,
            server_name: params.get("sni").cloned().or(Some(server)),
            insecure: is_truthy(params.get("insecure")) || is_truthy(params.get("allowInsecure")),
            alpn: parse_alpn(params.get("alpn")),
            fingerprint: params.get("fp").cloned(),
            reality_public_key: None,
            reality_short_id: None,
        },
        raw_uri: line.to_string(),
        latency_ms: None,
    })
}

fn parse_tuic(line: &str) -> Option<ProxyNode> {
    let url = Url::parse(line).ok()?;
    let server = url.host_str()?.to_string();
    let port = url.port().unwrap_or(443);
    let uuid = percent_decode(url.username());
    let password = url.password().map(percent_decode).unwrap_or_default();
    let params = query_map(&url);
    let name = url
        .fragment()
        .map(percent_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));

    Some(ProxyNode {
        id: Uuid::new_v4().to_string(),
        name,
        protocol: ProxyProtocol::Tuic,
        server: server.clone(),
        port,
        uuid_or_password: if password.is_empty() {
            uuid
        } else {
            format!("{uuid}:{password}")
        },
        method: None,
        flow: None,
        obfs: None,
        obfs_password: None,
        congestion_control: params
            .get("congestion_control")
            .cloned()
            .or_else(|| Some("bbr".to_string())),
        transport: TransportSettings {
            network: "udp".to_string(),
            ..Default::default()
        },
        tls: TlsSettings {
            enabled: true,
            server_name: params.get("sni").cloned().or(Some(server)),
            insecure: is_truthy(params.get("allow_insecure"))
                || is_truthy(params.get("allowInsecure"))
                || is_truthy(params.get("insecure")),
            alpn: parse_alpn(params.get("alpn")),
            fingerprint: None,
            reality_public_key: None,
            reality_short_id: None,
        },
        raw_uri: line.to_string(),
        latency_ms: None,
    })
}

pub fn parse_single_uri(line: &str) -> Option<ProxyNode> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    if trimmed.starts_with("vless://") {
        parse_vless(trimmed)
    } else if trimmed.starts_with("vmess://") {
        parse_vmess(trimmed)
    } else if trimmed.starts_with("trojan://") {
        parse_trojan(trimmed)
    } else if trimmed.starts_with("ss://") {
        parse_shadowsocks(trimmed)
    } else if trimmed.starts_with("hysteria2://") || trimmed.starts_with("hy2://") {
        parse_hysteria2(trimmed)
    } else if trimmed.starts_with("tuic://") {
        parse_tuic(trimmed)
    } else {
        None
    }
}

pub fn parse_content(input: &str) -> Vec<ProxyNode> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    // Try plain-text lines first if any known scheme is present
    let has_scheme = [
        "vless://",
        "vmess://",
        "trojan://",
        "ss://",
        "hysteria2://",
        "hy2://",
        "tuic://",
    ]
    .iter()
    .any(|s| trimmed.contains(s));

    let text = if has_scheme {
        trimmed.to_string()
    } else if let Some(decoded) = decode_base64_flexible(trimmed) {
        String::from_utf8_lossy(&decoded).into_owned()
    } else {
        trimmed.to_string()
    };

    let _ = decode_url_component;
    text.lines().filter_map(parse_single_uri).collect()
}

pub fn parse_subscription_userinfo(header: &str) -> SubscriptionInfo {
    let mut info = SubscriptionInfo::default();
    for part in header.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let key = k.trim().to_lowercase();
            let val = v.trim();
            match key.as_str() {
                "upload" => info.upload = val.parse::<u64>().ok(),
                "download" => info.download = val.parse::<u64>().ok(),
                "total" => info.total = val.parse::<u64>().ok(),
                "expire" => info.expire = val.parse::<i64>().ok(),
                _ => {}
            }
        }
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vless_reality() {
        let uri = "vless://11111111-2222-3333-4444-555555555555@example.com:443?security=reality&encryption=none&pbk=publicKey123&headerType=none&fp=chrome&type=tcp&flow=xtls-rprx-vision&sni=www.google.com&sid=abcd#Germany%20Node";
        let nodes = parse_content(uri);
        assert_eq!(nodes.len(), 1);
        let n = &nodes[0];
        assert_eq!(n.protocol, ProxyProtocol::Vless);
        assert_eq!(n.name, "Germany Node");
        assert_eq!(n.server, "example.com");
        assert_eq!(n.port, 443);
        assert_eq!(n.flow.as_deref(), Some("xtls-rprx-vision"));
        assert!(n.tls.enabled);
        assert_eq!(n.tls.reality_public_key.as_deref(), Some("publicKey123"));
        assert_eq!(n.tls.reality_short_id.as_deref(), Some("abcd"));
        assert_eq!(n.tls.server_name.as_deref(), Some("www.google.com"));
    }

    #[test]
    fn parses_vmess_ws() {
        let json = r#"{"v":"2","ps":"US WS","add":"us.example.com","port":"443","id":"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee","aid":"0","scy":"auto","net":"ws","type":"none","host":"cdn.example.com","path":"/ws","tls":"tls","sni":"cdn.example.com"}"#;
        let uri = format!("vmess://{}", STANDARD.encode(json));
        let nodes = parse_content(&uri);
        assert_eq!(nodes.len(), 1);
        let n = &nodes[0];
        assert_eq!(n.protocol, ProxyProtocol::Vmess);
        assert_eq!(n.name, "US WS");
        assert_eq!(n.transport.network, "ws");
        assert_eq!(n.transport.path.as_deref(), Some("/ws"));
        assert!(n.tls.enabled);
    }

    #[test]
    fn parses_trojan_and_ss_and_hy2() {
        let content = [
            "trojan://secret@tr.example.com:443?sni=tr.example.com&type=grpc&serviceName=grpc#TrojanNode",
            "ss://YWVzLTI1Ni1nY206cGFzc3dvcmQ=@ss.example.com:8388#SSNode",
            "hy2://mypwd@hy.example.com:8443?sni=hy.example.com&insecure=1&obfs=salamander&obfs-password=obfspwd#Hy2Node",
        ]
        .join("\n");
        let encoded = STANDARD.encode(content);
        let nodes = parse_content(&encoded);
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0].protocol, ProxyProtocol::Trojan);
        assert_eq!(nodes[0].transport.service_name.as_deref(), Some("grpc"));
        assert_eq!(nodes[1].protocol, ProxyProtocol::Shadowsocks);
        assert_eq!(nodes[1].method.as_deref(), Some("aes-256-gcm"));
        assert_eq!(nodes[2].protocol, ProxyProtocol::Hysteria2);
        assert!(nodes[2].tls.insecure);
        assert_eq!(nodes[2].obfs.as_deref(), Some("salamander"));
    }

    #[test]
    fn parses_subscription_userinfo_header() {
        let info = parse_subscription_userinfo(
            "upload=1048576; download=2097152; total=10737418240; expire=1800000000",
        );
        assert_eq!(info.upload, Some(1048576));
        assert_eq!(info.download, Some(2097152));
        assert_eq!(info.total, Some(10737418240));
        assert_eq!(info.expire, Some(1800000000));
    }
}
