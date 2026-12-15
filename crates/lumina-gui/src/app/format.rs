//! The words and numbers the interface shows.

/// A number of bytes, in the units a person reads.
/// A number of bytes, in the units a person reads.
pub fn protocol_label(protocol: &lumina_core::models::ProxyProtocol) -> &'static str {
    use lumina_core::models::ProxyProtocol;
    match protocol {
        ProxyProtocol::Vless => "VLESS",
        ProxyProtocol::Vmess => "VMESS",
        ProxyProtocol::Trojan => "TROJAN",
        ProxyProtocol::Shadowsocks => "SHADOWSOCKS",
        ProxyProtocol::Hysteria2 => "HYSTERIA2",
        ProxyProtocol::Tuic => "TUIC",
        ProxyProtocol::Wireguard => "WIREGUARD",
    }
}

pub fn format_bytes(bytes: f64) -> String {
    if !bytes.is_finite() || bytes <= 0.0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let index = ((bytes.ln() / 1024f64.ln()).floor() as usize).min(units.len() - 1);
    let value = bytes / 1024f64.powi(index as i32);
    let text = if value >= 100.0 {
        format!("{:.0}", value)
    } else if value >= 10.0 {
        format!("{:.1}", value)
    } else {
        format!("{:.2}", value)
    };
    format!("{} {}", text, units[index])
}

/// A rate of bytes, in the units a person reads.
pub fn format_speed(bytes_per_second: f64) -> String {
    format!("{}/s", format_bytes(bytes_per_second))
}

/// A number of seconds, as a clock.
pub fn format_duration(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    format!("{:02}:{:02}:{:02}", hours, minutes, seconds)
}

/// The days a subscription has left.
pub fn format_remaining_days(expire_unix: Option<i64>) -> Option<String> {
    let expire = expire_unix?;
    if expire == 0 {
        return None;
    }
    let now = chrono::Utc::now().timestamp();
    let diff = expire - now;
    if diff <= 0 {
        return Some("Expired".to_string());
    }
    let days = (diff as f64 / 86400.0).ceil() as i64;
    Some(format!("{}d left", days))
}

/// Subscription names arrive decorated: flag emoji, mathematical bold
/// characters, variation selectors and zero-width marks. The visible name
/// drops the decoration so a list of servers reads as text.
pub fn display_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        let code = ch as u32;
        let skip = (0x1F1E6..=0x1F1FF).contains(&code)
            || (0x1D400..=0x1D7FF).contains(&code)
            || code == 0xFE0E
            || code == 0xFE0F
            || (0x200B..=0x200F).contains(&code)
            || (0x202A..=0x202E).contains(&code)
            || (0x2066..=0x2069).contains(&code);
        if !skip {
            out.push(ch);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The tone of a measured latency.
pub fn latency_tone(ms: Option<f64>) -> (&'static str, &'static str) {
    match ms {
        None => ("muted-foreground", "idle"),
        Some(ms) if ms < 180.0 => ("success", "success"),
        Some(ms) if ms < 450.0 => ("warning", "warning"),
        Some(_) => ("danger", "danger"),
    }
}

/// The words of a tunnel state.
pub fn connection_copy(status: &str) -> (&'static str, &'static str) {
    match status {
        "connected" => ("Tunnel open", "Traffic is flowing through the proxy"),
        "connecting" => ("Opening tunnel", "Negotiating with the server"),
        "disconnecting" => ("Closing tunnel", "Shutting the connection down"),
        "error" => ("Connection failed", "Check the logs or the node settings"),
        _ => ("Tunnel closed", "Press the button to connect"),
    }
}

/// The name of a theme, as the service writes it.
pub fn theme_str(theme: &lumina_core::models::ThemeMode) -> &'static str {
    use lumina_core::models::ThemeMode;
    match theme {
        ThemeMode::System => "system",
        ThemeMode::Dark => "dark",
        ThemeMode::Light => "light",
        ThemeMode::Black => "black",
    }
}

/// The name of a tunnel state, as the service writes it.
pub fn status_str(status: &lumina_core::models::ConnectionStatus) -> &'static str {
    use lumina_core::models::ConnectionStatus;
    match status {
        ConnectionStatus::Connected => "connected",
        ConnectionStatus::Connecting => "connecting",
        ConnectionStatus::Disconnecting => "disconnecting",
        ConnectionStatus::Error => "error",
        ConnectionStatus::Disconnected => "disconnected",
    }
}

/// The name of a tunnel state.
pub fn status_label(status: &str) -> &'static str {
    match status {
        "connected" => "Connected",
        "connecting" => "Connecting",
        "disconnecting" => "Disconnecting",
        "error" => "Connection failed",
        _ => "Disconnected",
    }
}
