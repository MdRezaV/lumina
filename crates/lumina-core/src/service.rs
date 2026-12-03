use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::models::ServiceStatus;

pub const DEFAULT_CONTROL_PORT: u16 = 17420;
const UNIT_NAME: &str = "luminad.service";

pub fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("app.lumina.client")
}

pub fn unit_file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("systemd/user").join(UNIT_NAME))
}

pub fn find_luminad_binary() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("luminad");
            if sibling.is_file() {
                return Some(sibling);
            }
            if exe.file_name().and_then(|n| n.to_str()) == Some("luminad") {
                return Some(exe);
            }
        }
    }

    if let Some(home) = dirs::home_dir() {
        let local_bin = home.join(".local/bin/luminad");
        if local_bin.is_file() {
            return Some(local_bin);
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("luminad");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn install_unit() -> Result<PathBuf, String> {
    let bin = find_luminad_binary().ok_or_else(|| {
        "Could not locate luminad binary. Build or install luminad first.".to_string()
    })?;
    let unit_path =
        unit_file_path().ok_or_else(|| "Could not resolve ~/.config/systemd/user".to_string())?;
    if let Some(parent) = unit_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create systemd user dir: {e}"))?;
    }

    // An installed build keeps the dashboard next to the binary; point the
    // service at it so the UI is reachable from a browser as well.
    let web_dir = bin
        .parent()
        .map(|dir| dir.join("..").join("web"))
        .filter(|dir| dir.is_dir());
    let exec_start = match web_dir {
        Some(dir) => format!("{} serve --web-dir {}", bin.display(), dir.display()),
        None => format!("{} serve", bin.display()),
    };

    let content = format!(
        "[Unit]\n\
         Description=Lumina Background Proxy Service\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={exec_start}\n\
         Restart=on-failure\n\
         RestartSec=3\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    );

    fs::write(&unit_path, content)
        .map_err(|e| format!("Failed to write {}: {e}", unit_path.display()))?;

    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();

    Ok(unit_path)
}

fn run_systemctl(args: &[&str]) -> Result<(), String> {
    let out = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .map_err(|e| format!("Failed to run systemctl --user: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("systemctl --user {} failed: {}", args.join(" "), stderr.trim()));
    }
    Ok(())
}

pub fn start_service() -> Result<(), String> {
    if unit_file_path().map(|p| !p.exists()).unwrap_or(true) {
        let _ = install_unit();
    }
    if run_systemctl(&["start", UNIT_NAME]).is_ok() {
        return Ok(());
    }
    // Fallback: spawn luminad detached if systemd user manager is unavailable
    let bin = find_luminad_binary()
        .ok_or_else(|| "Could not locate luminad binary.".to_string())?;
    Command::new(bin)
        .arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to spawn luminad: {e}"))?;
    Ok(())
}

pub fn stop_service() -> Result<(), String> {
    run_systemctl(&["stop", UNIT_NAME])
}

pub fn restart_service() -> Result<(), String> {
    if unit_file_path().map(|p| !p.exists()).unwrap_or(true) {
        let _ = install_unit();
    }
    run_systemctl(&["restart", UNIT_NAME])
}

pub fn enable_on_boot() -> Result<(), String> {
    install_unit()?;
    run_systemctl(&["enable", UNIT_NAME])
}

pub fn disable_on_boot() -> Result<(), String> {
    if unit_file_path().map(|p| !p.exists()).unwrap_or(true) {
        return Ok(());
    }
    run_systemctl(&["disable", UNIT_NAME])
}

pub fn service_status() -> ServiceStatus {
    let unit_path = unit_file_path();
    let installed = unit_path.as_ref().map(|p| p.is_file()).unwrap_or(false);
    let binary_path = find_luminad_binary().map(|p| p.to_string_lossy().into_owned());

    let active = Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", UNIT_NAME])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let enabled = Command::new("systemctl")
        .args(["--user", "is-enabled", "--quiet", UNIT_NAME])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    ServiceStatus {
        installed,
        active,
        enabled,
        unit_path: unit_path.map(|p| p.to_string_lossy().into_owned()),
        binary_path,
        control_url: format!("http://127.0.0.1:{DEFAULT_CONTROL_PORT}"),
    }
}
