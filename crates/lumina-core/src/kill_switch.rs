use crate::models::KillSwitchStatus;

pub fn build_nft_ruleset(allowed_ips: &[String]) -> String {
    let mut v4_allowed = vec![
        "10.0.0.0/8".to_string(),
        "172.16.0.0/12".to_string(),
        "192.168.0.0/16".to_string(),
        "127.0.0.0/8".to_string(),
        "169.254.0.0/16".to_string(),
    ];
    let mut v6_allowed = vec![
        "::1/128".to_string(),
        "fc00::/7".to_string(),
        "fe80::/10".to_string(),
    ];

    for raw in allowed_ips {
        let trimmed = raw.trim();
        if let Ok(ip) = trimmed.parse::<std::net::IpAddr>() {
            match ip {
                std::net::IpAddr::V4(v4) => v4_allowed.push(format!("{v4}/32")),
                std::net::IpAddr::V6(v6) => v6_allowed.push(format!("{v6}/128")),
            }
        }
    }

    let v4_set = v4_allowed.join(", ");
    let v6_set = v6_allowed.join(", ");

    format!(
        "table inet lumina_killswitch {{\n\
         \tchain output {{\n\
         \t\ttype filter hook output priority 0; policy drop;\n\
         \t\toifname \"lo\" accept\n\
         \t\toifname \"tun*\" accept\n\
         \t\tct state established,related accept\n\
         \t\tip daddr {{ {v4_set} }} accept\n\
         \t\tip6 daddr {{ {v6_set} }} accept\n\
         \t}}\n\
         }}\n"
    )
}

#[cfg(target_os = "linux")]
fn has_nft_binary() -> bool {
    std::process::Command::new("which")
        .arg("nft")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn is_table_loaded() -> bool {
    std::process::Command::new("nft")
        .args(["list", "table", "inet", "lumina_killswitch"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn kill_switch_status(enabled: bool) -> KillSwitchStatus {
    #[cfg(target_os = "linux")]
    {
        if !has_nft_binary() {
            return KillSwitchStatus {
                enabled,
                active: false,
                supported: false,
                backend: "nftables".to_string(),
                detail: "nftables (nft) is not installed on this system.".to_string(),
            };
        }
        let active = is_table_loaded();
        KillSwitchStatus {
            enabled,
            active,
            supported: true,
            backend: "nftables".to_string(),
            detail: if active {
                "Firewall kill switch table is active (non-tunnel outbound traffic blocked)."
                    .to_string()
            } else {
                "nftables is available; kill switch table is currently inactive.".to_string()
            },
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        KillSwitchStatus {
            enabled,
            active: false,
            supported: false,
            backend: "stub".to_string(),
            detail: "System kill switch is currently implemented for Linux (nftables).".to_string(),
        }
    }
}

#[cfg(target_os = "linux")]
fn run_nft_script(script: &str) -> Result<(), String> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    // A program that waits for a password on the screen would never end, so
    // the wait of the fallback that asks for one has a limit.
    let try_cmd = |prog: &str, args: &[&str], limit: Option<Duration>| -> Result<(), String> {
        let mut child = Command::new(prog)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start {prog}: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(script.as_bytes());
        }
        // The pipe is closed here, so a program that reads the script from
        // stdin is not left waiting for more.
        drop(child.stdin.take());

        let stderr = child.stderr.take();
        let stderr_reader = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = stderr {
                let mut bytes = Vec::new();
                let _ = pipe.read_to_end(&mut bytes);
                text = String::from_utf8_lossy(&bytes).to_string();
            }
            text
        });

        let deadline = limit.map(|limit| Instant::now() + limit);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(e) => return Err(format!("{prog} failed: {e}")),
            }
            if let Some(deadline) = deadline {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("{prog} did not finish in time."));
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let err = stderr_reader.join().unwrap_or_default();
        if status.success() {
            Ok(())
        } else {
            let err = err.trim().to_string();
            Err(if err.is_empty() {
                format!("{prog} exited with {status}")
            } else {
                err
            })
        }
    };

    if try_cmd("nft", &["-f", "-"], None).is_ok() {
        return Ok(());
    }
    try_cmd("pkexec", &["nft", "-f", "-"], Some(Duration::from_secs(30)))
}

pub fn apply_kill_switch(allowed_ips: &[String]) -> Result<KillSwitchStatus, String> {
    #[cfg(target_os = "linux")]
    {
        if !has_nft_binary() {
            return Err("nftables (nft) is not installed.".to_string());
        }
        let mut script = String::new();
        if is_table_loaded() {
            script.push_str("delete table inet lumina_killswitch\n");
        }
        script.push_str(&build_nft_ruleset(allowed_ips));
        run_nft_script(&script)?;
        Ok(kill_switch_status(true))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = allowed_ips;
        Err("Kill switch is only supported on Linux (nftables).".to_string())
    }
}

pub fn clear_kill_switch() -> Result<KillSwitchStatus, String> {
    #[cfg(target_os = "linux")]
    {
        if !has_nft_binary() {
            return Ok(kill_switch_status(false));
        }
        if is_table_loaded() {
            run_nft_script("delete table inet lumina_killswitch\n")?;
        }
        Ok(kill_switch_status(false))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(kill_switch_status(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_nft_ruleset_with_lan_tun_and_allowed_ips() {
        let rules = build_nft_ruleset(&["203.0.113.10".to_string(), "2001:db8::1".to_string()]);
        assert!(rules.contains("table inet lumina_killswitch"));
        assert!(rules.contains("oifname \"lo\" accept"));
        assert!(rules.contains("oifname \"tun*\" accept"));
        assert!(rules.contains("203.0.113.10/32"));
        assert!(rules.contains("2001:db8::1/128"));
    }
}
