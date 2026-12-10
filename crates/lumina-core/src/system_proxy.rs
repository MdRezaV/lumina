use std::process::Command;

/// Whether the OS proxy settings already point at the given host and port.
/// Used to decide if the proxy has to be re-applied, so a session that starts
/// after the service does not leave the machine without a proxy.
pub fn system_proxy_matches(host: &str, http_port: u16) -> bool {
    #[cfg(target_os = "linux")]
    {
        let get = |schema: &str, key: &str| {
            Command::new("gsettings")
                .args(["get", schema, key])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
                .unwrap_or_default()
        };

        let mode = get("org.gnome.system.proxy", "mode");
        let current_host = get("org.gnome.system.proxy.http", "host");
        let current_port = get("org.gnome.system.proxy.http", "port");

        let mode_ok = mode == "'manual'" || mode == "manual";
        let host_ok = current_host == format!("'{host}'") || current_host == host;
        let port_ok = current_port == http_port.to_string();
        mode_ok && host_ok && port_ok
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (host, http_port);
        false
    }
}

pub fn apply_system_proxy(host: &str, http_port: u16, socks_port: u16) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let http_port_str = http_port.to_string();
        let socks_port_str = socks_port.to_string();
        let cmds = [
            vec!["set", "org.gnome.system.proxy", "mode", "manual"],
            vec!["set", "org.gnome.system.proxy.http", "host", host],
            vec![
                "set",
                "org.gnome.system.proxy.http",
                "port",
                &http_port_str,
            ],
            vec!["set", "org.gnome.system.proxy.https", "host", host],
            vec![
                "set",
                "org.gnome.system.proxy.https",
                "port",
                &http_port_str,
            ],
            vec!["set", "org.gnome.system.proxy.socks", "host", host],
            vec![
                "set",
                "org.gnome.system.proxy.socks",
                "port",
                &socks_port_str,
            ],
        ];
        for args in cmds {
            let output = Command::new("gsettings").args(&args).output();
            match output {
                Ok(out) if !out.status.success() => {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    return Err(format!("gsettings failed: {}", stderr.trim()));
                }
                Err(e) => return Err(format!("Failed to run gsettings: {e}")),
                _ => {}
            }
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let services_out = Command::new("networksetup")
            .arg("-listallnetworkservices")
            .output()
            .map_err(|e| format!("Failed to run networksetup: {e}"))?;
        let services = String::from_utf8_lossy(&services_out.stdout);
        for line in services.lines().skip(1) {
            let service = line.trim();
            if service.is_empty() || service.starts_with('*') {
                continue;
            }
            let _ = Command::new("networksetup")
                .args(["-setwebproxy", service, host, &http_port.to_string()])
                .output();
            let _ = Command::new("networksetup")
                .args(["-setsecurewebproxy", service, host, &http_port.to_string()])
                .output();
            let _ = Command::new("networksetup")
                .args([
                    "-setsocksfirewallproxy",
                    service,
                    host,
                    &socks_port.to_string(),
                ])
                .output();
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let proxy_server = format!("{host}:{http_port}");
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        let _ = Command::new("reg")
            .args(["add", key, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"])
            .output()
            .map_err(|e| format!("Failed to enable Windows proxy: {e}"))?;
        let _ = Command::new("reg")
            .args([
                "add",
                key,
                "/v",
                "ProxyServer",
                "/t",
                "REG_SZ",
                "/d",
                &proxy_server,
                "/f",
            ])
            .output()
            .map_err(|e| format!("Failed to set Windows proxy server: {e}"))?;
        let _ = socks_port;
        Ok(())
    }
}

/// Clears the OS system proxy only if it currently points at `host:http_port`.
/// Prevents Lumina from wiping another proxy client's system proxy settings.
pub fn clear_system_proxy_if_matches(host: &str, http_port: u16) -> Result<(), String> {
    if system_proxy_matches(host, http_port) {
        clear_system_proxy()
    } else {
        Ok(())
    }
}

pub fn clear_system_proxy() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let output = Command::new("gsettings")
            .args(["set", "org.gnome.system.proxy", "mode", "none"])
            .output();
        match output {
            Ok(out) if !out.status.success() => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                Err(format!("gsettings clear failed: {}", stderr.trim()))
            }
            Err(e) => Err(format!("Failed to run gsettings: {e}")),
            _ => Ok(()),
        }
    }

    #[cfg(target_os = "macos")]
    {
        let services_out = Command::new("networksetup")
            .arg("-listallnetworkservices")
            .output()
            .map_err(|e| format!("Failed to run networksetup: {e}"))?;
        let services = String::from_utf8_lossy(&services_out.stdout);
        for line in services.lines().skip(1) {
            let service = line.trim();
            if service.is_empty() || service.starts_with('*') {
                continue;
            }
            let _ = Command::new("networksetup")
                .args(["-setwebproxystate", service, "off"])
                .output();
            let _ = Command::new("networksetup")
                .args(["-setsecurewebproxystate", service, "off"])
                .output();
            let _ = Command::new("networksetup")
                .args(["-setsocksfirewallproxystate", service, "off"])
                .output();
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        let _ = Command::new("reg")
            .args(["add", key, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "0", "/f"])
            .output()
            .map_err(|e| format!("Failed to disable Windows proxy: {e}"))?;
        Ok(())
    }
}
