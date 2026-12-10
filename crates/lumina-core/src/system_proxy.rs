use std::process::Command;

/// Runs a command and returns its standard output. A command that fails is an
/// error, so a broken proxy tool is never mistaken for a working one.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("Failed to run {program}: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = stderr.trim();
        if detail.is_empty() {
            return Err(format!("{program} failed"));
        }
        return Err(format!("{program} failed: {detail}"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Runs every command and keeps going, so one broken network service does
/// not stop the others from being set. The failures are reported together.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn run_all(program: &str, commands: &[Vec<&str>]) -> Result<(), String> {
    let mut failures = Vec::new();
    for args in commands {
        if let Err(e) = run(program, args) {
            failures.push(e);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

/// The services macOS knows, without the ones that are switched off.
#[cfg(target_os = "macos")]
fn macos_services() -> Result<Vec<String>, String> {
    let out = run("networksetup", &["-listallnetworkservices"])?;
    Ok(out
        .lines()
        .skip(1)
        .map(|line| line.trim())
        .filter(|service| !service.is_empty() && !service.starts_with('*'))
        .map(|service| service.to_string())
        .collect())
}

/// Reads a value out of the output of `reg query`.
#[cfg(target_os = "windows")]
fn reg_value(out: &str, name: &str) -> Option<String> {
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() != Some(name) {
            continue;
        }
        // The kind of the value comes between the name and the value.
        let _kind = parts.next();
        return parts.next().map(|value| value.to_string());
    }
    None
}

/// Whether the OS proxy settings already point at the given host and port.
/// Used to decide if the proxy has to be re-applied, so a session that starts
/// after the service does not leave the machine without a proxy, and so the
/// settings of another proxy client are never wiped.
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

    #[cfg(target_os = "macos")]
    {
        let Ok(services) = macos_services() else {
            return false;
        };
        let want_port = http_port.to_string();
        services.iter().any(|service| {
            let Ok(out) = run("networksetup", &["-getwebproxy", service]) else {
                return false;
            };
            let mut enabled = false;
            let mut server = String::new();
            let mut port = String::new();
            for line in out.lines() {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                match key.trim() {
                    "Enabled" => enabled = value.trim().eq_ignore_ascii_case("yes"),
                    "Server" => server = value.trim().to_string(),
                    "Port" => port = value.trim().to_string(),
                    _ => {}
                }
            }
            enabled && server == host && port == want_port
        })
    }

    #[cfg(target_os = "windows")]
    {
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        let Ok(enable_out) = run("reg", &["query", KEY, "/v", "ProxyEnable"]) else {
            return false;
        };
        if reg_value(&enable_out, "ProxyEnable").as_deref() != Some("0x1") {
            return false;
        }
        let Ok(server_out) = run("reg", &["query", KEY, "/v", "ProxyServer"]) else {
            return false;
        };
        let Some(server) = reg_value(&server_out, "ProxyServer") else {
            return false;
        };
        let want = format!("{host}:{http_port}");
        server.split(';').any(|entry| {
            entry
                .rsplit_once('=')
                .map(|(_, value)| value.trim() == want)
                .unwrap_or_else(|| entry.trim() == want)
        })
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
            vec!["set", "org.gnome.system.proxy.http", "port", &http_port_str],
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
        let services = macos_services()?;
        let http_port_str = http_port.to_string();
        let socks_port_str = socks_port.to_string();
        let mut commands = Vec::new();
        for service in &services {
            commands.push(vec![
                "-setwebproxy",
                service.as_str(),
                host,
                http_port_str.as_str(),
            ]);
            commands.push(vec![
                "-setsecurewebproxy",
                service.as_str(),
                host,
                http_port_str.as_str(),
            ]);
            commands.push(vec![
                "-setsocksfirewallproxy",
                service.as_str(),
                host,
                socks_port_str.as_str(),
            ]);
        }
        run_all("networksetup", &commands)
    }

    #[cfg(target_os = "windows")]
    {
        let proxy_server = format!("{host}:{http_port}");
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        run(
            "reg",
            &[
                "add",
                key,
                "/v",
                "ProxyEnable",
                "/t",
                "REG_DWORD",
                "/d",
                "1",
                "/f",
            ],
        )?;
        run(
            "reg",
            &[
                "add",
                key,
                "/v",
                "ProxyServer",
                "/t",
                "REG_SZ",
                "/d",
                &proxy_server,
                "/f",
            ],
        )?;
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
        let services = macos_services()?;
        let mut commands = Vec::new();
        for service in &services {
            commands.push(vec!["-setwebproxystate", service.as_str(), "off"]);
            commands.push(vec!["-setsecurewebproxystate", service.as_str(), "off"]);
            commands.push(vec!["-setsocksfirewallproxystate", service.as_str(), "off"]);
        }
        run_all("networksetup", &commands)
    }

    #[cfg(target_os = "windows")]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        run(
            "reg",
            &[
                "add",
                key,
                "/v",
                "ProxyEnable",
                "/t",
                "REG_DWORD",
                "/d",
                "0",
                "/f",
            ],
        )?;
        Ok(())
    }
}
