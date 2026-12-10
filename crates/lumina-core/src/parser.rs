use std::collections::HashMap;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use crate::models::{ProxyNode, ProxyProtocol, SubscriptionInfo, TlsSettings, TransportSettings};

pub(crate) const MAX_SUBSCRIPTION_BYTES: usize = 10 * 1024 * 1024;
const MAX_PARSED_NODES: usize = 5000;

fn decode_base64_flexible(raw: &str) -> Option<Vec<u8>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_SUBSCRIPTION_BYTES {
        return None;
    }
    let compact: std::borrow::Cow<str> = if trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
        std::borrow::Cow::Owned(
            trimmed
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect(),
        )
    } else {
        std::borrow::Cow::Borrowed(trimmed)
    };
    let bytes = STANDARD
        .decode(compact.as_ref())
        .or_else(|_| STANDARD_NO_PAD.decode(compact.as_ref()))
        .or_else(|_| URL_SAFE.decode(compact.as_ref()))
        .or_else(|_| URL_SAFE_NO_PAD.decode(compact.as_ref()))
        .ok()?;
    if bytes.len() > MAX_SUBSCRIPTION_BYTES {
        return None;
    }
    Some(bytes)
}

fn clean_host(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string()
}

fn checked_port(val: u64) -> Option<u16> {
    if (1..=65535).contains(&val) {
        Some(val as u16)
    } else {
        None
    }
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
    let server = clean_host(url.host_str()?);
    if server.is_empty() {
        return None;
    }
    let port = url.port().filter(|&p| p > 0)?;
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
        method: params
            .get("encryption")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none")),
        flow: params.get("flow").filter(|s| !s.is_empty()).cloned(),
        obfs: None,
        obfs_password: None,
        congestion_control: None,
        transport,
        tls,
        raw_uri: line.to_string(),
        latency_ms: None,
        speed_mbps: None,
        upload_mbps: None,
        last_error: None,
        country_code: None,
    })
}

fn parse_vmess(line: &str) -> Option<ProxyNode> {
    let encoded = line.strip_prefix("vmess://")?.trim();
    let decoded_bytes = decode_base64_flexible(encoded)?;
    let v: Value = serde_json::from_slice(&decoded_bytes).ok()?;

    let server = clean_host(v.get("add")?.as_str()?);
    let port = match v.get("port")? {
        Value::Number(n) => checked_port(n.as_u64()?)?,
        Value::String(s) => s.trim().parse::<u16>().ok().filter(|&p| p > 0)?,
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
            path: if network == "grpc" {
                None
            } else {
                path.clone()
            },
            host,
            service_name: if network == "grpc" { path } else { None },
        },
        tls: TlsSettings {
            enabled: tls_enabled,
            server_name: sni,
            insecure: match v.get("allowInsecure") {
                Some(Value::Bool(b)) => *b,
                Some(Value::Number(n)) => n.as_u64() == Some(1),
                Some(Value::String(s)) => {
                    matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
                }
                _ => false,
            },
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
        speed_mbps: None,
        upload_mbps: None,
        last_error: None,
        country_code: None,
    })
}

fn parse_trojan(line: &str) -> Option<ProxyNode> {
    let url = Url::parse(line).ok()?;
    let server = clean_host(url.host_str()?);
    if server.is_empty() {
        return None;
    }
    let port = url.port().unwrap_or(443);
    if port == 0 {
        return None;
    }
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
        speed_mbps: None,
        upload_mbps: None,
        last_error: None,
        country_code: None,
    })
}

fn parse_shadowsocks(line: &str) -> Option<ProxyNode> {
    let rest = line.strip_prefix("ss://")?.trim();
    let (main_part, name_part) = match rest.split_once('#') {
        Some((m, f)) => (m, Some(percent_decode(f))),
        None => (rest, None),
    };
    let (addr_part, _query_part) = main_part.split_once('?').unwrap_or((main_part, ""));

    let (method, password, server, port) =
        if let Some((userinfo, hostport)) = addr_part.split_once('@') {
            let userinfo_decoded = percent_decode(userinfo);
            let decoded_userinfo = if userinfo_decoded.contains(':') {
                userinfo_decoded
            } else {
                let bytes = decode_base64_flexible(&userinfo_decoded)?;
                String::from_utf8(bytes).ok()?
            };
            let (method, password) = decoded_userinfo.split_once(':')?;
            let (server, port_str) = hostport.rsplit_once(':')?;
            let server_clean = clean_host(server);
            let port = port_str.parse::<u16>().ok().filter(|&p| p > 0)?;
            if method.trim().is_empty() || server_clean.is_empty() {
                return None;
            }
            (
                method.trim().to_string(),
                password.to_string(),
                server_clean,
                port,
            )
        } else {
            // Legacy full-base64 ss://base64(method:password@host:port)
            let bytes = decode_base64_flexible(addr_part)?;
            let decoded = String::from_utf8(bytes).ok()?;
            let (userinfo, hostport) = decoded.split_once('@')?;
            let (method, password) = userinfo.split_once(':')?;
            let (server, port_str) = hostport.rsplit_once(':')?;
            let server_clean = clean_host(server);
            let port = port_str.parse::<u16>().ok().filter(|&p| p > 0)?;
            if method.trim().is_empty() || server_clean.is_empty() {
                return None;
            }
            (
                method.trim().to_string(),
                password.to_string(),
                server_clean,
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
        speed_mbps: None,
        upload_mbps: None,
        last_error: None,
        country_code: None,
    })
}

fn parse_hysteria2(line: &str) -> Option<ProxyNode> {
    let normalized = if line.starts_with("hy2://") {
        line.replacen("hy2://", "hysteria2://", 1)
    } else {
        line.to_string()
    };
    let url = Url::parse(&normalized).ok()?;
    let server = clean_host(url.host_str()?);
    if server.is_empty() {
        return None;
    }
    let port = url.port().unwrap_or(443);
    if port == 0 {
        return None;
    }
    let user = percent_decode(url.username());
    let password = match url.password() {
        Some(pwd) => format!("{user}:{}", percent_decode(pwd)),
        None => user,
    };
    if password.is_empty() {
        return None;
    }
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
        speed_mbps: None,
        upload_mbps: None,
        last_error: None,
        country_code: None,
    })
}

fn parse_tuic(line: &str) -> Option<ProxyNode> {
    let url = Url::parse(line).ok()?;
    let server = clean_host(url.host_str()?);
    if server.is_empty() {
        return None;
    }
    let port = url.port().unwrap_or(443);
    if port == 0 {
        return None;
    }
    let uuid = percent_decode(url.username());
    if uuid.is_empty() {
        return None;
    }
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
        speed_mbps: None,
        upload_mbps: None,
        last_error: None,
        country_code: None,
    })
}

pub fn detect_country_code(name: &str) -> Option<String> {
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if ('\u{1F1E6}'..='\u{1F1FF}').contains(&c) {
            if let Some(&next) = chars.peek() {
                if ('\u{1F1E6}'..='\u{1F1FF}').contains(&next) {
                    let a = ((c as u32) - 0x1F1E6 + b'A' as u32) as u8 as char;
                    let b = ((next as u32) - 0x1F1E6 + b'A' as u32) as u8 as char;
                    return Some(format!("{a}{b}"));
                }
            }
        }
    }

    let lower = name.to_lowercase();
    const NAME_MAP: &[(&str, &str)] = &[
        ("germany", "DE"),
        ("deutschland", "DE"),
        ("netherlands", "NL"),
        ("holland", "NL"),
        ("united states", "US"),
        ("america", "US"),
        ("united kingdom", "GB"),
        ("england", "GB"),
        ("london", "GB"),
        ("france", "FR"),
        ("paris", "FR"),
        ("finland", "FI"),
        ("helsinki", "FI"),
        ("turkey", "TR"),
        ("turkiye", "TR"),
        ("istanbul", "TR"),
        ("singapore", "SG"),
        ("japan", "JP"),
        ("tokyo", "JP"),
        ("canada", "CA"),
        ("toronto", "CA"),
        ("sweden", "SE"),
        ("stockholm", "SE"),
        ("switzerland", "CH"),
        ("zurich", "CH"),
        ("poland", "PL"),
        ("warsaw", "PL"),
        ("hong kong", "HK"),
        ("korea", "KR"),
        ("seoul", "KR"),
        ("australia", "AU"),
        ("sydney", "AU"),
        ("india", "IN"),
        ("mumbai", "IN"),
        ("dubai", "AE"),
        ("emirates", "AE"),
        ("austria", "AT"),
        ("vienna", "AT"),
        ("italy", "IT"),
        ("milan", "IT"),
        ("spain", "ES"),
        ("madrid", "ES"),
        ("norway", "NO"),
        ("ireland", "IE"),
        ("romania", "RO"),
        ("russia", "RU"),
        ("moscow", "RU"),
        ("iran", "IR"),
        ("tehran", "IR"),
    ];
    for (kw, code) in NAME_MAP {
        if lower.contains(kw) {
            return Some((*code).to_string());
        }
    }

    const ISO_TOKENS: &[(&str, &str)] = &[
        ("usa", "US"),
        ("us", "US"),
        ("uk", "GB"),
        ("gb", "GB"),
        ("de", "DE"),
        ("nl", "NL"),
        ("fr", "FR"),
        ("fi", "FI"),
        ("tr", "TR"),
        ("sg", "SG"),
        ("jp", "JP"),
        ("ca", "CA"),
        ("se", "SE"),
        ("ch", "CH"),
        ("pl", "PL"),
        ("hk", "HK"),
        ("kr", "KR"),
        ("au", "AU"),
        ("in", "IN"),
        ("ae", "AE"),
        ("uae", "AE"),
        ("at", "AT"),
        ("it", "IT"),
        ("es", "ES"),
        ("no", "NO"),
        ("ie", "IE"),
        ("ro", "RO"),
        ("ru", "RU"),
        ("ir", "IR"),
    ];
    for token in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        for (iso, code) in ISO_TOKENS {
            if token == *iso {
                return Some((*code).to_string());
            }
        }
    }

    None
}

pub fn parse_single_uri(line: &str) -> Option<ProxyNode> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let mut node = if trimmed.starts_with("vless://") {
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
    }?;
    if node.country_code.is_none() {
        node.country_code = detect_country_code(&node.name);
    }
    Some(node)
}

pub fn decode_profile_title(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("base64:")
        .or_else(|| trimmed.strip_prefix("BASE64:"))
    {
        if let Some(bytes) = decode_base64_flexible(rest) {
            let decoded = String::from_utf8_lossy(&bytes).trim().to_string();
            if !decoded.is_empty() {
                return decoded;
            }
        }
    }
    trimmed.to_string()
}

fn json_str(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn parse_singbox_outbound(obj: &Value) -> Option<ProxyNode> {
    let kind = obj.get("type")?.as_str()?.trim().to_lowercase();
    let protocol = match kind.as_str() {
        "vless" => ProxyProtocol::Vless,
        "vmess" => ProxyProtocol::Vmess,
        "trojan" => ProxyProtocol::Trojan,
        "shadowsocks" => ProxyProtocol::Shadowsocks,
        "hysteria2" => ProxyProtocol::Hysteria2,
        "tuic" => ProxyProtocol::Tuic,
        "wireguard" => ProxyProtocol::Wireguard,
        _ => return None,
    };

    let server = clean_host(&json_str(obj, "server")?);
    if server.is_empty() {
        return None;
    }
    let port = checked_port(obj.get("server_port").and_then(|p| p.as_u64())?)?;
    let name = json_str(obj, "tag").unwrap_or_else(|| format!("{server}:{port}"));

    let uuid_or_password = match protocol {
        ProxyProtocol::Vless | ProxyProtocol::Vmess => json_str(obj, "uuid")?,
        ProxyProtocol::Trojan | ProxyProtocol::Shadowsocks | ProxyProtocol::Hysteria2 => {
            json_str(obj, "password").unwrap_or_default()
        }
        ProxyProtocol::Tuic => {
            let uuid = json_str(obj, "uuid").unwrap_or_default();
            let pwd = json_str(obj, "password").unwrap_or_default();
            if pwd.is_empty() {
                uuid
            } else {
                format!("{uuid}:{pwd}")
            }
        }
        ProxyProtocol::Wireguard => json_str(obj, "private_key").unwrap_or_default(),
    };

    let method = match protocol {
        ProxyProtocol::Vmess => json_str(obj, "security"),
        ProxyProtocol::Shadowsocks => json_str(obj, "method"),
        _ => None,
    };

    let flow = json_str(obj, "flow");
    let congestion_control = json_str(obj, "congestion_control");

    let (obfs, obfs_password) = match obj.get("obfs") {
        Some(obfs_obj) if obfs_obj.is_object() => {
            (json_str(obfs_obj, "type"), json_str(obfs_obj, "password"))
        }
        _ => (None, None),
    };

    let transport = match obj.get("transport") {
        Some(tr) if tr.is_object() => {
            let network = json_str(tr, "type")
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| "tcp".to_string());
            let path = json_str(tr, "path");
            let service_name = json_str(tr, "service_name");
            let host = json_str(tr, "host")
                .or_else(|| {
                    tr.get("host")
                        .and_then(|h| h.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| {
                    tr.get("headers")
                        .and_then(|h| h.get("Host").or_else(|| h.get("host")))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                });
            TransportSettings {
                network,
                path,
                host,
                service_name,
            }
        }
        _ => TransportSettings {
            network: if matches!(protocol, ProxyProtocol::Hysteria2 | ProxyProtocol::Tuic) {
                "udp".to_string()
            } else {
                "tcp".to_string()
            },
            ..Default::default()
        },
    };

    let tls = match obj.get("tls") {
        Some(t) if t.is_object() => {
            let enabled = t.get("enabled").and_then(|b| b.as_bool()).unwrap_or(false);
            let server_name = json_str(t, "server_name");
            let insecure = t.get("insecure").and_then(|b| b.as_bool()).unwrap_or(false);
            let alpn = t
                .get("alpn")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let fingerprint = t.get("utls").and_then(|u| json_str(u, "fingerprint"));
            let reality_public_key = t.get("reality").and_then(|r| json_str(r, "public_key"));
            let reality_short_id = t.get("reality").and_then(|r| json_str(r, "short_id"));
            TlsSettings {
                enabled,
                server_name,
                insecure,
                alpn,
                fingerprint,
                reality_public_key,
                reality_short_id,
            }
        }
        _ => TlsSettings::default(),
    };

    let country_code = detect_country_code(&name);
    Some(ProxyNode {
        id: Uuid::new_v4().to_string(),
        name,
        protocol,
        server,
        port,
        uuid_or_password,
        method,
        flow,
        obfs,
        obfs_password,
        congestion_control,
        transport,
        tls,
        raw_uri: obj.to_string(),
        latency_ms: None,
        speed_mbps: None,
        upload_mbps: None,
        last_error: None,
        country_code,
    })
}

fn parse_singbox_json(input: &str) -> Option<Vec<ProxyNode>> {
    let val: Value = serde_json::from_str(input).ok()?;
    let outbounds = if let Some(arr) = val.get("outbounds").and_then(|o| o.as_array()) {
        arr
    } else {
        val.as_array()?
    };
    let mut nodes: Vec<ProxyNode> = outbounds
        .iter()
        .filter_map(parse_singbox_outbound)
        .take(MAX_PARSED_NODES)
        .collect();
    nodes.truncate(MAX_PARSED_NODES);
    if nodes.is_empty() {
        None
    } else {
        Some(nodes)
    }
}

pub fn parse_content(input: &str) -> Vec<ProxyNode> {
    if input.len() > MAX_SUBSCRIPTION_BYTES {
        return Vec::new();
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Some(nodes) = parse_singbox_json(trimmed) {
            return nodes;
        }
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
        let decoded_str = String::from_utf8_lossy(&decoded).into_owned();
        let decoded_trimmed = decoded_str.trim();
        if decoded_trimmed.starts_with('{') || decoded_trimmed.starts_with('[') {
            if let Some(nodes) = parse_singbox_json(decoded_trimmed) {
                return nodes;
            }
        }
        decoded_str
    } else {
        trimmed.to_string()
    };

    text.lines()
        .filter_map(parse_single_uri)
        .take(MAX_PARSED_NODES)
        .collect()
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

    #[test]
    fn decodes_base64_profile_title() {
        assert_eq!(
            decode_profile_title("base64:U3Vic2NyaXB0aW9u"),
            "Subscription"
        );
        assert_eq!(decode_profile_title("My Server"), "My Server");
    }

    #[test]
    fn parses_singbox_json_subscription() {
        let json = r#"{
            "outbounds": [
                {"type": "selector", "tag": "proxy", "outbounds": ["Best Latency", "DE-1"]},
                {"type": "urltest", "tag": "Best Latency", "outbounds": ["DE-1"]},
                {"type": "direct", "tag": "direct"},
                {
                    "type": "vless",
                    "tag": "DE-1",
                    "server": "de.example.com",
                    "server_port": 443,
                    "uuid": "11111111-2222-3333-4444-555555555555",
                    "flow": "xtls-rprx-vision",
                    "tls": {
                        "enabled": true,
                        "server_name": "cdn.example.com",
                        "alpn": ["h2", "http/1.1"],
                        "utls": {"enabled": true, "fingerprint": "chrome"}
                    }
                },
                {
                    "type": "vless",
                    "tag": "HTTP-Node",
                    "server": "1.2.3.4",
                    "server_port": 80,
                    "uuid": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
                    "transport": {"type": "http", "host": ["speed.example.com"], "path": "/v"}
                },
                {
                    "type": "vmess",
                    "tag": "WS-Node",
                    "server": "5.6.7.8",
                    "server_port": 8080,
                    "uuid": "bbbbbbbb-cccc-dddd-eeee-ffffffffffff",
                    "security": "auto",
                    "transport": {"type": "ws", "path": "/ws", "headers": {"Host": "ws.example.com"}}
                },
                {
                    "type": "hysteria2",
                    "tag": "HY2-Node",
                    "server": "hy.example.com",
                    "server_port": 8443,
                    "password": "secret",
                    "obfs": {"type": "salamander", "password": "opwd"},
                    "tls": {"enabled": true, "server_name": "hy.example.com"}
                }
            ]
        }"#;
        let nodes = parse_content(json);
        assert_eq!(nodes.len(), 4);
        assert_eq!(nodes[0].name, "DE-1");
        assert_eq!(nodes[0].protocol, ProxyProtocol::Vless);
        assert_eq!(nodes[0].flow.as_deref(), Some("xtls-rprx-vision"));
        assert_eq!(nodes[0].tls.fingerprint.as_deref(), Some("chrome"));
        assert_eq!(nodes[1].transport.network, "http");
        assert_eq!(
            nodes[1].transport.host.as_deref(),
            Some("speed.example.com")
        );
        assert_eq!(nodes[2].protocol, ProxyProtocol::Vmess);
        assert_eq!(nodes[2].transport.host.as_deref(), Some("ws.example.com"));
        assert_eq!(nodes[3].protocol, ProxyProtocol::Hysteria2);
        assert_eq!(nodes[3].obfs.as_deref(), Some("salamander"));
    }

    #[test]
    fn detects_country_codes_from_flags_and_names() {
        assert_eq!(
            detect_country_code("🇩🇪 Frankfurt 01"),
            Some("DE".to_string())
        );
        assert_eq!(detect_country_code("Germany VIP"), Some("DE".to_string()));
        assert_eq!(
            detect_country_code("NL-Amsterdam-2"),
            Some("NL".to_string())
        );
        assert_eq!(detect_country_code("Random Server"), None);
    }

    #[test]
    fn parses_ipv6_wrapped_base64_and_rejects_port_zero() {
        let vless_ipv6 = "vless://11111111-2222-3333-4444-555555555555@[2001:db8::1]:443?security=tls&encryption=mlkem768#IPv6";
        let nodes = parse_content(vless_ipv6);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].server, "2001:db8::1");
        assert_eq!(nodes[0].method.as_deref(), Some("mlkem768"));

        // Wrapped multiline base64 subscription
        let b64 = STANDARD.encode(vless_ipv6);
        let wrapped = format!("{}\n{}", &b64[..b64.len() / 2], &b64[b64.len() / 2..]);
        let wrapped_nodes = parse_content(&wrapped);
        assert_eq!(wrapped_nodes.len(), 1);
        assert_eq!(wrapped_nodes[0].server, "2001:db8::1");

        // Port 0 must be rejected
        assert!(
            parse_content("vless://11111111-2222-3333-4444-555555555555@1.2.3.4:0#Zero").is_empty()
        );
    }
}
