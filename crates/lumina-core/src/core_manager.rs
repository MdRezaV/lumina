use std::collections::VecDeque;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use flate2::read::GzDecoder;
use serde::Deserialize;
use tar::Archive;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, Mutex};

use crate::models::{
    AppSettings, ConnectionSnapshot, ConnectionStatus, CoreInfo, LogEntry, LogLevel, LuminaEvent,
    TrafficStats,
};
use crate::system_proxy::clear_system_proxy;

const MAX_LOGS: usize = 600;

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct ClashTraffic {
    up: u64,
    down: u64,
}

pub struct CoreState {
    pub child: Option<Child>,
    pub connection: ConnectionSnapshot,
    pub logs: VecDeque<LogEntry>,
    pub stats_task: Option<tokio::task::JoinHandle<()>>,
    pub clash_api_port: u16,
}

impl Default for CoreState {
    fn default() -> Self {
        Self {
            child: None,
            connection: ConnectionSnapshot::default(),
            logs: VecDeque::with_capacity(MAX_LOGS),
            stats_task: None,
            clash_api_port: 16756,
        }
    }
}

pub type SharedCore = Arc<Mutex<CoreState>>;

pub type EventSender = broadcast::Sender<LuminaEvent>;

pub fn push_log(
    state: &mut CoreState,
    events: Option<&EventSender>,
    level: LogLevel,
    source: &str,
    message: impl Into<String>,
) {
    let entry = LogEntry {
        timestamp: Utc::now().format("%H:%M:%S").to_string(),
        level,
        source: source.to_string(),
        message: message.into(),
    };
    if state.logs.len() >= MAX_LOGS {
        state.logs.pop_front();
    }
    state.logs.push_back(entry.clone());
    if let Some(tx) = events {
        let _ = tx.send(LuminaEvent::Log(entry));
    }
}

pub fn emit_status(state: &CoreState, events: &EventSender) {
    let _ = events.send(LuminaEvent::Status(state.connection.clone()));
}

fn bin_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "sing-box.exe"
    } else {
        "sing-box"
    }
}

pub fn find_core_binary(app_data_dir: &Path, settings: &AppSettings) -> Option<PathBuf> {
    if let Some(custom) = &settings.custom_core_path {
        let p = PathBuf::from(custom.trim());
        if p.is_file() {
            return Some(p);
        }
    }

    let local_bin = app_data_dir.join("bin").join(bin_name());
    if local_bin.is_file() {
        return Some(local_bin);
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin_name());
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn get_core_info(app_data_dir: &Path, settings: &AppSettings) -> CoreInfo {
    let Some(path) = find_core_binary(app_data_dir, settings) else {
        return CoreInfo {
            installed: false,
            path: None,
            version: None,
        };
    };

    let version = std::process::Command::new(&path)
        .arg("version")
        .output()
        .ok()
        .and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines()
                .next()
                .map(|l| l.trim().replace("sing-box version ", ""))
        });

    CoreInfo {
        installed: true,
        path: Some(path.to_string_lossy().into_owned()),
        version,
    }
}

fn target_asset_suffix() -> Result<&'static str, String> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Ok("linux-amd64.tar.gz");
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Ok("linux-arm64.tar.gz");
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Ok("darwin-amd64.tar.gz");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Ok("darwin-arm64.tar.gz");
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Ok("windows-amd64.zip");
    #[allow(unreachable_code)]
    Err("Unsupported OS/architecture for automatic sing-box download".to_string())
}

pub async fn download_singbox_core(
    app_data_dir: &Path,
    core: &SharedCore,
    events: &EventSender,
) -> Result<CoreInfo, String> {
    let suffix = target_asset_suffix()?;
    {
        let mut guard = core.lock().await;
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            "Fetching latest sing-box release metadata from GitHub...",
        );
    }

    let client = reqwest::Client::builder()
        .user_agent("Lumina/0.1.0")
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let release: GitHubRelease = client
        .get("https://api.github.com/repos/SagerNet/sing-box/releases/latest")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch sing-box releases: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub API error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub release JSON: {e}"))?;

    let asset = release
        .assets
        .iter()
        .find(|a| a.name.ends_with(suffix))
        .ok_or_else(|| format!("No sing-box asset found ending with {suffix}"))?;

    {
        let mut guard = core.lock().await;
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            format!("Downloading {} ({})...", asset.name, release.tag_name),
        );
    }

    let bytes = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Download HTTP error: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Failed to read archive bytes: {e}"))?;

    let bin_dir = app_data_dir.join("bin");
    fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("Failed to create bin directory: {e}"))?;
    let target_bin = bin_dir.join(bin_name());

    if suffix.ends_with(".tar.gz") {
        let decoder = GzDecoder::new(bytes.as_ref());
        let mut archive = Archive::new(decoder);
        let mut extracted = false;
        for entry_res in archive
            .entries()
            .map_err(|e| format!("Failed to read tar archive: {e}"))?
        {
            let mut entry = entry_res.map_err(|e| format!("Archive entry error: {e}"))?;
            let path = entry
                .path()
                .map_err(|e| format!("Invalid archive path: {e}"))?
                .to_path_buf();
            if path.file_name().and_then(|n| n.to_str()) == Some("sing-box") {
                let mut buf = Vec::new();
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("Failed to extract sing-box: {e}"))?;
                fs::write(&target_bin, &buf)
                    .map_err(|e| format!("Failed to write sing-box binary: {e}"))?;
                extracted = true;
                break;
            }
        }
        if !extracted {
            return Err("Could not find sing-box binary inside downloaded archive".to_string());
        }
    } else {
        return Err("Automatic ZIP extraction is not supported; please place sing-box.exe in bin/".to_string());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&target_bin, perms)
            .map_err(|e| format!("Failed to chmod sing-box: {e}"))?;
    }

    {
        let mut guard = core.lock().await;
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            format!("Installed sing-box {} to {}", release.tag_name, target_bin.display()),
        );
    }

    Ok(get_core_info(app_data_dir, &AppSettings::default()))
}

pub async fn start_core(
    core: &SharedCore,
    events: &EventSender,
    app_data_dir: &Path,
    settings: &AppSettings,
    config_json: serde_json::Value,
    profile_id: String,
    node_id: Option<String>,
    node_name: Option<String>,
) -> Result<(), String> {
    stop_core(core, events, false).await?;

    let bin = find_core_binary(app_data_dir, settings).ok_or_else(|| {
        "sing-box core is not installed. Download it from Home or Settings.".to_string()
    })?;

    let config_path = app_data_dir.join("runtime-config.json");
    let config_str = serde_json::to_string_pretty(&config_json)
        .map_err(|e| format!("Failed to serialize sing-box config: {e}"))?;
    fs::write(&config_path, config_str)
        .map_err(|e| format!("Failed to write runtime-config.json: {e}"))?;

    {
        let mut guard = core.lock().await;
        guard.connection = ConnectionSnapshot {
            status: ConnectionStatus::Connecting,
            error: None,
            active_profile_id: Some(profile_id.clone()),
            active_node_id: node_id.clone(),
            active_node_name: node_name.clone(),
            connected_since: None,
        };
        guard.clash_api_port = settings.clash_api_port;
        emit_status(&guard, events);
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            format!("Starting sing-box using {}", bin.display()),
        );
    }

    let mut child = Command::new(&bin)
        .arg("run")
        .arg("-c")
        .arg(&config_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Failed to spawn sing-box: {e}"))?;

    if let Some(stdout) = child.stdout.take() {
        let core_clone = Arc::clone(core);
        let events_clone = events.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut guard = core_clone.lock().await;
                push_log(&mut guard, Some(&events_clone), LogLevel::Info, "sing-box", line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let core_clone = Arc::clone(core);
        let events_clone = events.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let level = if line.contains("ERROR") || line.contains("FATAL") {
                    LogLevel::Error
                } else if line.contains("WARN") {
                    LogLevel::Warn
                } else {
                    LogLevel::Info
                };
                let mut guard = core_clone.lock().await;
                push_log(&mut guard, Some(&events_clone), level, "sing-box", line);
            }
        });
    }

    // Brief wait to verify the process did not immediately exit on bad config / port conflict
    tokio::time::sleep(Duration::from_millis(350)).await;
    if let Ok(Some(status)) = child.try_wait() {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let mut guard = core.lock().await;
        let last_err = guard
            .logs
            .iter()
            .rev()
            .find(|l| l.source == "sing-box" && l.level == LogLevel::Error)
            .or_else(|| guard.logs.back().filter(|l| l.source == "sing-box"))
            .map(|l| l.message.clone());
        let msg = match last_err {
            Some(detail) => format!("sing-box exited ({status}): {detail}"),
            None => format!("sing-box exited immediately with status {status}"),
        };
        guard.connection = ConnectionSnapshot {
            status: ConnectionStatus::Error,
            error: Some(msg.clone()),
            active_profile_id: Some(profile_id),
            active_node_id: node_id,
            active_node_name: node_name,
            connected_since: None,
        };
        emit_status(&guard, events);
        push_log(&mut guard, Some(events), LogLevel::Error, "core", msg.clone());
        return Err(msg);
    }

    let now_ts = Utc::now().timestamp();
    let clash_port = settings.clash_api_port;
    let core_for_stats = Arc::clone(core);
    let events_for_stats = events.clone();

    let stats_task = tokio::spawn(async move {
        let client = reqwest::Client::new();
        let mut total_up: u64 = 0;
        let mut total_down: u64 = 0;
        let url = format!("http://127.0.0.1:{clash_port}/traffic");

        loop {
            match client.get(&url).send().await {
                Ok(mut resp) if resp.status().is_success() => {
                    let mut buf = String::new();
                    while let Ok(Some(chunk)) = resp.chunk().await {
                        buf.push_str(&String::from_utf8_lossy(&chunk));
                        while let Some(pos) = buf.find('\n') {
                            let line = buf[..pos].trim().to_string();
                            buf.drain(..=pos);
                            if line.is_empty() {
                                continue;
                            }
                            if let Ok(t) = serde_json::from_str::<ClashTraffic>(&line) {
                                total_up += t.up;
                                total_down += t.down;
                                let uptime = (Utc::now().timestamp() - now_ts).max(0) as u64;
                                let stats = TrafficStats {
                                    up_speed: t.up,
                                    down_speed: t.down,
                                    total_up,
                                    total_down,
                                    uptime_secs: uptime,
                                };
                                let _ = events_for_stats.send(LuminaEvent::Stats(stats));
                            }
                        }
                    }
                }
                _ => {
                    tokio::time::sleep(Duration::from_millis(800)).await;
                }
            }

            let still_running = {
                let guard = core_for_stats.lock().await;
                guard.connection.status == ConnectionStatus::Connected
            };
            if !still_running {
                break;
            }
        }
    });

    {
        let mut guard = core.lock().await;
        guard.child = Some(child);
        guard.stats_task = Some(stats_task);
        guard.connection = ConnectionSnapshot {
            status: ConnectionStatus::Connected,
            error: None,
            active_profile_id: Some(profile_id),
            active_node_id: node_id,
            active_node_name: node_name,
            connected_since: Some(now_ts),
        };
        emit_status(&guard, events);
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            "Connected successfully",
        );
    }

    Ok(())
}

pub async fn stop_core(
    core: &SharedCore,
    events: &EventSender,
    clear_proxy: bool,
) -> Result<(), String> {
    let (mut child_opt, stats_opt) = {
        let mut guard = core.lock().await;
        if guard.child.is_some() {
            guard.connection.status = ConnectionStatus::Disconnecting;
            emit_status(&guard, events);
        }
        (guard.child.take(), guard.stats_task.take())
    };

    if let Some(handle) = stats_opt {
        handle.abort();
    }

    if let Some(ref mut child) = child_opt {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }

    if clear_proxy {
        let _ = clear_system_proxy();
    }

    {
        let mut guard = core.lock().await;
        guard.connection = ConnectionSnapshot {
            status: ConnectionStatus::Disconnected,
            error: None,
            active_profile_id: guard.connection.active_profile_id.clone(),
            active_node_id: guard.connection.active_node_id.clone(),
            active_node_name: guard.connection.active_node_name.clone(),
            connected_since: None,
        };
        emit_status(&guard, events);
        let _ = events.send(LuminaEvent::Stats(TrafficStats::default()));
        if child_opt.is_some() {
            push_log(&mut guard, Some(events), LogLevel::Info, "core", "Disconnected");
        }
    }

    Ok(())
}

pub async fn switch_active_proxy(clash_port: u16, tag: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let url = format!("http://127.0.0.1:{clash_port}/proxies/proxy");
    client
        .put(url)
        .json(&serde_json::json!({ "name": tag }))
        .send()
        .await
        .map_err(|e| format!("Failed to switch proxy via Clash API: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Clash API rejected proxy switch: {e}"))?;
    Ok(())
}
