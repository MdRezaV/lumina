use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::models::{AppAutostartStatus, ServiceStatus};

pub const DEFAULT_CONTROL_PORT: u16 = 17420;
const UNIT_NAME: &str = "luminad.service";
const AUTOSTART_FILE_NAME: &str = "lumina.desktop";
const AUTOSTART_MARKER: &str = "# lumina autostart entry";

pub fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("app.lumina.client")
}

pub fn unit_file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("systemd/user").join(UNIT_NAME))
}

pub fn autostart_file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart").join(AUTOSTART_FILE_NAME))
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
    let bin_str = bin.display().to_string();
    if bin_str.contains('\n') || bin_str.contains('\r') {
        return Err("Invalid luminad binary path containing newline.".to_string());
    }
    let exec_start = match web_dir {
        Some(dir) => {
            let dir_str = dir.display().to_string();
            if dir_str.contains('\n') || dir_str.contains('\r') {
                return Err("Invalid web directory path containing newline.".to_string());
            }
            format!("\"{bin_str}\" serve --web-dir \"{dir_str}\"")
        }
        None => format!("\"{bin_str}\" serve"),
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
        return Err(format!(
            "systemctl --user {} failed: {}",
            args.join(" "),
            stderr.trim()
        ));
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
    let bin =
        find_luminad_binary().ok_or_else(|| "Could not locate luminad binary.".to_string())?;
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

// The desktop session launches the UI from an XDG autostart entry. This is
// separate from the systemd unit: the unit keeps the daemon (and the tunnel)
// alive without any window, while this entry brings the tray icon back.

fn autostart_exec_path() -> Result<String, String> {
    if let Some(home) = dirs::home_dir() {
        let launcher = home.join(".local/bin/lumina");
        if launcher.is_file() {
            return Ok(launcher.display().to_string());
        }
    }
    let exe = std::env::current_exe()
        .map_err(|e| format!("Could not resolve the Lumina executable: {e}"))?;
    Ok(exe.display().to_string())
}

pub fn app_autostart_status() -> AppAutostartStatus {
    let path = autostart_file_path();
    let installed = path.as_ref().map(|p| p.is_file()).unwrap_or(false);
    let enabled = path
        .as_ref()
        .map(|p| autostart_file_enabled(p))
        .unwrap_or(false);

    AppAutostartStatus {
        installed,
        enabled,
        path: path.map(|p| p.to_string_lossy().into_owned()),
    }
}

pub fn enable_app_autostart() -> Result<(), String> {
    let path =
        autostart_file_path().ok_or_else(|| "Could not resolve ~/.config/autostart".to_string())?;
    write_autostart_file(&path, &autostart_exec_path()?)
}

pub fn disable_app_autostart() -> Result<(), String> {
    let path = match autostart_file_path() {
        Some(p) => p,
        None => return Ok(()),
    };
    remove_autostart_file(&path)
}

fn autostart_file_enabled(path: &std::path::Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let content = fs::read_to_string(path).unwrap_or_default().to_lowercase();
    let switched_off = content.contains("x-gnome-autostart-enabled=false")
        || content.contains("x-mate-autostart-enabled=false")
        || content.contains("hidden=true");
    !switched_off
}

fn quote_desktop_exec(raw: &str) -> String {
    if raw.chars().any(char::is_whitespace) {
        format!("\"{raw}\"")
    } else {
        raw.to_string()
    }
}

fn write_autostart_file(path: &std::path::Path, exec: &str) -> Result<(), String> {
    if exec.contains('\n') || exec.contains('\r') {
        return Err("Invalid executable path containing newline.".to_string());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create autostart dir: {e}"))?;
    }

    let quoted = quote_desktop_exec(exec);
    let content = format!(
        "{AUTOSTART_MARKER}\n\
         [Desktop Entry]\n\
         Type=Application\n\
         Name=Lumina\n\
         Comment=Proxy client\n\
         Exec={quoted} --minimized\n\
         Icon=lumina\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    );

    fs::write(path, content).map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(())
}

fn remove_autostart_file(path: &std::path::Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }

    let content = fs::read_to_string(path).unwrap_or_default();
    if !content.contains(AUTOSTART_MARKER) && !content.to_lowercase().contains("lumina") {
        return Err(format!(
            "{} was not created by Lumina; remove it manually.",
            path.display()
        ));
    }

    fs::remove_file(path).map_err(|e| format!("Failed to remove {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumina-autostart-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_an_autostart_entry_that_points_at_the_launcher() {
        let dir = temp_dir("write");
        let path = dir.join("lumina.desktop");

        write_autostart_file(&path, "/home/user/.local/bin/lumina").unwrap();

        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("[Desktop Entry]"));
        assert!(content.contains("Exec=/home/user/.local/bin/lumina --minimized"));
        assert!(content.contains("X-GNOME-Autostart-enabled=true"));
        assert!(autostart_file_enabled(&path));
    }

    #[test]
    fn a_disabled_entry_counts_as_not_enabled() {
        let dir = temp_dir("disabled");
        let path = dir.join("lumina.desktop");

        write_autostart_file(&path, "/home/user/.local/bin/lumina").unwrap();
        let content = fs::read_to_string(&path).unwrap().replace("true", "false");
        fs::write(&path, content).unwrap();

        assert!(!autostart_file_enabled(&path));
    }

    #[test]
    fn a_missing_entry_counts_as_not_enabled() {
        let dir = temp_dir("missing");
        assert!(!autostart_file_enabled(&dir.join("lumina.desktop")));
    }

    #[test]
    fn removes_an_entry_it_created() {
        let dir = temp_dir("remove");
        let path = dir.join("lumina.desktop");

        write_autostart_file(&path, "/home/user/.local/bin/lumina").unwrap();
        remove_autostart_file(&path).unwrap();

        assert!(!path.exists());
    }

    #[test]
    fn keeps_an_entry_it_did_not_create() {
        let dir = temp_dir("foreign");
        let path = dir.join("other.desktop");
        fs::write(&path, "[Desktop Entry]\nName=Something Else\n").unwrap();

        assert!(remove_autostart_file(&path).is_err());
        assert!(path.exists());
    }
}
