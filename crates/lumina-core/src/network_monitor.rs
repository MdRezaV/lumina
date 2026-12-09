use crate::models::{NetworkInfo, NetworkRule};

pub fn current_network_info() -> NetworkInfo {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("nmcli")
            .args(["-t", "-f", "ACTIVE,SSID", "dev", "wifi"])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let ssid = text.lines().find_map(|line| {
                    let rest = line.strip_prefix("yes:")?;
                    let trimmed = rest.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                });
                return NetworkInfo {
                    ssid,
                    supported: true,
                    backend: "nmcli".to_string(),
                };
            }
        }

        if let Ok(out) = std::process::Command::new("iwgetid").arg("-r").output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return NetworkInfo {
                    ssid: if s.is_empty() { None } else { Some(s) },
                    supported: true,
                    backend: "iwgetid".to_string(),
                };
            }
        }

        NetworkInfo {
            ssid: None,
            supported: false,
            backend: "none".to_string(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        NetworkInfo {
            ssid: None,
            supported: false,
            backend: "stub".to_string(),
        }
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.trim().to_lowercase();
    let t = text.trim().to_lowercase();
    if p.is_empty() {
        return false;
    }
    if p == "*" {
        return true;
    }
    if let Some(prefix) = p.strip_suffix('*') {
        if let Some(inner) = prefix.strip_prefix('*') {
            return t.contains(inner);
        }
        return t.starts_with(prefix);
    }
    if let Some(suffix) = p.strip_prefix('*') {
        return t.ends_with(suffix);
    }
    t == p
}

pub fn match_network_rule<'a>(ssid: &str, rules: &'a [NetworkRule]) -> Option<&'a NetworkRule> {
    rules
        .iter()
        .filter(|r| r.enabled)
        .find(|r| wildcard_match(&r.ssid_pattern, ssid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_wildcard_and_skips_disabled_rules() {
        let rules = vec![
            NetworkRule {
                id: "1".into(),
                enabled: false,
                ssid_pattern: "HomeWiFi".into(),
                action: "disconnect".into(),
                setup_id: None,
            },
            NetworkRule {
                id: "2".into(),
                enabled: true,
                ssid_pattern: "Cafe-*".into(),
                action: "connect".into(),
                setup_id: None,
            },
            NetworkRule {
                id: "3".into(),
                enabled: true,
                ssid_pattern: "Office".into(),
                action: "switchSetup".into(),
                setup_id: Some("s2".into()),
            },
        ];

        assert!(match_network_rule("HomeWiFi", &rules).is_none());
        assert_eq!(
            match_network_rule("cafe-guest", &rules).map(|r| r.id.as_str()),
            Some("2")
        );
        assert_eq!(
            match_network_rule("OFFICE", &rules).map(|r| r.id.as_str()),
            Some("3")
        );
    }
}
