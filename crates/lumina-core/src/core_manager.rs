use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use flate2::read::GzDecoder;
use serde::Deserialize;
use tar::Archive;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, Mutex};
use zip::ZipArchive;

use crate::health::{self, Control, HealthPlan};
use crate::models::{
    AppSettings, ConnectionSnapshot, ConnectionStatus, CoreBinaryInfo, CoreInfo, CoreType,
    LogEntry, LogLevel, LuminaEvent, ProxyMode, TrafficStats,
};
use crate::system_proxy::clear_system_proxy_if_matches;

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

#[derive(Deserialize)]
struct XrayStatsResponse {
    #[serde(default)]
    stat: Vec<XrayStatItem>,
}

#[derive(Deserialize)]
struct XrayStatItem {
    name: String,
    #[serde(default)]
    value: Option<serde_json::Value>,
}

// Xray reports cumulative bytes. A new dashboard subscriber must not see
// the whole session as one burst, and the poll interval is configurable.
#[derive(Default)]
struct TrafficCounter {
    last: Option<(Instant, u64, u64)>,
}

impl TrafficCounter {
    fn sample(&mut self, now: Instant, up: u64, down: u64) -> (u64, u64) {
        let Some((then, prev_up, prev_down)) = self.last.replace((now, up, down)) else {
            return (0, 0);
        };
        let elapsed = now.duration_since(then).as_secs_f64();
        if elapsed == 0.0 {
            return (0, 0);
        }
        let rate = |bytes: u64| (bytes as f64 / elapsed).round() as u64;
        (
            rate(up.saturating_sub(prev_up)),
            rate(down.saturating_sub(prev_down)),
        )
    }
}

pub struct CoreState {
    pub child: Option<Child>,
    pub active_core: CoreType,
    pub connection: ConnectionSnapshot,
    pub logs: VecDeque<LogEntry>,
    pub stats_task: Option<tokio::task::JoinHandle<()>>,
    health_task: Option<tokio::task::JoinHandle<()>>,
    pub(crate) live_choices: HashMap<String, String>,
    pub(crate) health_context: Option<crate::health::HealthContext>,
    applied: Option<AppliedCore>,
    pub clash_api_port: u16,
    pub clash_secret: Option<String>,
    pub lifecycle_lock: Arc<Mutex<()>>,
    /// The servers the running configuration knows, by node id.
    pub configured_nodes: HashSet<String>,
    /// The setup this core belongs to.
    pub setup_id: Option<String>,
}

impl CoreState {
    pub(crate) fn applied_config(&self) -> Option<&serde_json::Value> {
        self.applied.as_ref().map(|applied| &applied.config)
    }

    // A live sing-box switch overrides the selector without rewriting its
    // config. Keep the comparison and rollback snapshot in sync so selecting
    // Auto again cannot be mistaken for a no-op.
    pub(crate) fn record_manual_proxy(&mut self, tag: String, id: &str, name: String) {
        self.connection.active_node_id = Some(id.to_owned());
        self.connection.active_node_name = Some(name);
        if let Some(applied) = &mut self.applied {
            applied.settings.auto_select = false;
            applied.node_id.clone_from(&self.connection.active_node_id);
            applied
                .node_name
                .clone_from(&self.connection.active_node_name);
            if let Some(proxy) = applied.config["outbounds"]
                .as_array_mut()
                .and_then(|outbounds| outbounds.iter_mut().find(|out| out["tag"] == "proxy"))
            {
                proxy["default"] = serde_json::json!(tag);
            }
        }
        self.live_choices.insert("proxy".into(), tag);
    }

    #[cfg(test)]
    pub(crate) fn set_applied_config_for_test(&mut self, config: serde_json::Value) {
        self.applied = Some(AppliedCore {
            config,
            settings: AppSettings::default(),
            profile_id: String::new(),
            node_id: None,
            node_name: None,
            setup_id: self.setup_id.clone(),
        });
    }

    pub(crate) fn active_http_listener(&self) -> Option<std::net::SocketAddr> {
        if self.connection.status != ConnectionStatus::Connected {
            return None;
        }
        let config = &self.applied.as_ref()?.config;
        if let Some(inbounds) = config["inbounds"].as_array() {
            // A shared port uses the single mixed inbound, which also speaks HTTP.
            let inbound = inbounds
                .iter()
                .find(|inbound| inbound["tag"] == "http-in")
                .or_else(|| inbounds.iter().find(|inbound| inbound["tag"] == "mixed-in"))?;
            let port = inbound["listen_port"]
                .as_u64()
                .or_else(|| inbound["port"].as_u64())
                .and_then(|port| u16::try_from(port).ok())
                .filter(|port| *port > 0)?;
            let host: std::net::IpAddr = match inbound["listen"].as_str().unwrap_or_default() {
                "" | "0.0.0.0" => std::net::Ipv4Addr::LOCALHOST.into(),
                "::" => std::net::Ipv6Addr::LOCALHOST.into(),
                host => host.parse().ok()?,
            };
            return Some(std::net::SocketAddr::new(host, port));
        }
        // Mihomo defines top-level `port` / `mixed-port` + `bind-address`.
        let port = config["port"]
            .as_u64()
            .or_else(|| config["mixed-port"].as_u64())
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port > 0)?;
        let host: std::net::IpAddr = match config["bind-address"].as_str().unwrap_or_default() {
            "" | "*" | "0.0.0.0" => std::net::Ipv4Addr::LOCALHOST.into(),
            "::" => std::net::Ipv6Addr::LOCALHOST.into(),
            host => host.parse().ok()?,
        };
        Some(std::net::SocketAddr::new(host, port))
    }
}

impl Default for CoreState {
    fn default() -> Self {
        Self {
            child: None,
            active_core: CoreType::SingBox,
            connection: ConnectionSnapshot::default(),
            logs: VecDeque::with_capacity(MAX_LOGS),
            stats_task: None,
            health_task: None,
            live_choices: HashMap::new(),
            health_context: None,
            applied: None,
            clash_api_port: 16756,
            clash_secret: None,
            lifecycle_lock: Arc::new(Mutex::new(())),
            configured_nodes: HashSet::new(),
            setup_id: None,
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
        setup_id: state.setup_id.clone(),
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

pub fn core_label(core_type: &CoreType) -> &'static str {
    match core_type {
        CoreType::SingBox => "sing-box",
        CoreType::Xray => "xray",
        CoreType::PattCore => "pattcore",
        CoreType::Leaf => "leaf",
        CoreType::Mihomo => "mihomo",
        CoreType::Concord => "concord",
    }
}

fn bin_name(core_type: &CoreType) -> &'static str {
    match (core_type, cfg!(target_os = "windows")) {
        (CoreType::SingBox, true) => "sing-box.exe",
        (CoreType::SingBox, false) => "sing-box",
        (CoreType::Xray, true) => "xray.exe",
        (CoreType::Xray, false) => "xray",
        (CoreType::PattCore, true) => "pattcore.exe",
        (CoreType::PattCore, false) => "pattcore",
        (CoreType::Leaf, true) => "leaf.exe",
        (CoreType::Leaf, false) => "leaf",
        (CoreType::Mihomo, true) => "mihomo.exe",
        (CoreType::Mihomo, false) => "mihomo",
        (CoreType::Concord, true) => "concord.exe",
        (CoreType::Concord, false) => "concord",
    }
}

/// Validates a user-configured custom core binary path to prevent executing
/// arbitrary unrelated binaries.
pub fn validate_custom_core_path(core_type: &CoreType, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Custom core path cannot be empty.".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        return Err(format!(
            "Custom core binary does not exist: {}",
            path.display()
        ));
    }
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let valid_name = match core_type {
        CoreType::SingBox => fname.starts_with("sing-box"),
        CoreType::Xray => fname.starts_with("xray"),
        CoreType::PattCore => fname.starts_with("xray") || fname.starts_with("pattcore"),
        CoreType::Leaf => fname.starts_with("leaf"),
        CoreType::Mihomo => fname.starts_with("mihomo") || fname.starts_with("clash"),
        CoreType::Concord => fname.starts_with("concord"),
    };
    if !valid_name {
        return Err(format!(
            "Custom core binary name '{}' does not match {:?}",
            fname, core_type
        ));
    }
    Ok(path)
}

pub fn find_core_binary(
    app_data_dir: &Path,
    settings: &AppSettings,
    core_type: &CoreType,
) -> Option<PathBuf> {
    let custom = match core_type {
        CoreType::SingBox => settings.custom_core_path.as_deref(),
        CoreType::Xray => settings.custom_xray_path.as_deref(),
        CoreType::PattCore => settings.custom_pattcore_path.as_deref(),
        CoreType::Leaf => settings.custom_leaf_path.as_deref(),
        CoreType::Mihomo => settings.custom_mihomo_path.as_deref(),
        CoreType::Concord => settings.custom_concord_path.as_deref(),
    };
    if let Some(custom_path) = custom {
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() {
            if let Ok(valid) = validate_custom_core_path(core_type, trimmed) {
                return Some(valid);
            }
            return None;
        }
    }

    let name = bin_name(core_type);
    let local_bin = app_data_dir.join("bin").join(name);
    if local_bin.is_file() {
        return Some(local_bin);
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn query_binary_info(
    app_data_dir: &Path,
    settings: &AppSettings,
    core_type: &CoreType,
) -> CoreBinaryInfo {
    let Some(path) = find_core_binary(app_data_dir, settings, core_type) else {
        return CoreBinaryInfo::default();
    };

    let version_arg = match core_type {
        CoreType::Leaf => "-V",
        CoreType::Mihomo => "-v",
        CoreType::Concord => "--version",
        _ => "version",
    };
    let version = std::process::Command::new(&path)
        .arg(version_arg)
        .output()
        .ok()
        .and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines().next().map(|l| match core_type {
                CoreType::SingBox => l.trim().replace("sing-box version ", ""),
                CoreType::Xray | CoreType::PattCore => l
                    .trim()
                    .strip_prefix("Xray ")
                    .and_then(|rest| rest.split_whitespace().next())
                    .unwrap_or(l.trim())
                    .to_string(),
                CoreType::Leaf => l
                    .trim()
                    .split_whitespace()
                    .next()
                    .unwrap_or(l.trim())
                    .to_string(),
                CoreType::Mihomo => l
                    .trim()
                    .strip_prefix("Mihomo Meta ")
                    .or_else(|| l.trim().strip_prefix("Mihomo "))
                    .and_then(|rest| rest.split_whitespace().next())
                    .unwrap_or(l.trim())
                    .to_string(),
                CoreType::Concord => l
                    .trim()
                    .strip_prefix("concord ")
                    .or_else(|| l.trim().strip_prefix("Concord "))
                    .and_then(|rest| rest.split_whitespace().next())
                    .unwrap_or(l.trim())
                    .to_string(),
            })
        });

    CoreBinaryInfo {
        installed: true,
        path: Some(path.to_string_lossy().into_owned()),
        version,
    }
}

pub fn get_core_info(app_data_dir: &Path, settings: &AppSettings) -> CoreInfo {
    let singbox = query_binary_info(app_data_dir, settings, &CoreType::SingBox);
    let xray = query_binary_info(app_data_dir, settings, &CoreType::Xray);
    let pattcore = query_binary_info(app_data_dir, settings, &CoreType::PattCore);
    let leaf = query_binary_info(app_data_dir, settings, &CoreType::Leaf);
    let mihomo = query_binary_info(app_data_dir, settings, &CoreType::Mihomo);
    let concord = query_binary_info(app_data_dir, settings, &CoreType::Concord);
    let active = match settings.core_type {
        CoreType::SingBox => &singbox,
        CoreType::Xray => &xray,
        CoreType::PattCore => &pattcore,
        CoreType::Leaf => &leaf,
        CoreType::Mihomo => &mihomo,
        CoreType::Concord => &concord,
    };

    CoreInfo {
        active_core: settings.core_type.clone(),
        installed: active.installed,
        path: active.path.clone(),
        version: active.version.clone(),
        singbox,
        xray,
        pattcore,
        leaf,
        mihomo,
        concord,
    }
}

pub async fn get_core_info_async(app_data_dir: &Path, settings: &AppSettings) -> CoreInfo {
    let dir = app_data_dir.to_path_buf();
    let cfg = settings.clone();
    tokio::task::spawn_blocking(move || get_core_info(&dir, &cfg))
        .await
        .unwrap_or_else(|_| get_core_info(app_data_dir, settings))
}

fn singbox_asset_suffix() -> Result<&'static str, String> {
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

fn xray_asset_name() -> Result<&'static str, String> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Ok("Xray-linux-64.zip");
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Ok("Xray-linux-arm64-v8a.zip");
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Ok("Xray-macos-64.zip");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Ok("Xray-macos-arm64-v8a.zip");
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Ok("Xray-windows-64.zip");
    #[allow(unreachable_code)]
    Err("Unsupported OS/architecture for automatic Xray download".to_string())
}

fn leaf_asset_name() -> Result<&'static str, String> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Ok("leaf-x86_64-unknown-linux-musl.gz");
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Ok("leaf-aarch64-unknown-linux-musl.gz");
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Ok("leaf-x86_64-apple-darwin.gz");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Ok("leaf-aarch64-apple-darwin.gz");
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Ok("leaf-x86_64-pc-windows-gnu.zip");
    #[allow(unreachable_code)]
    Err("Unsupported OS/architecture for automatic Leaf download".to_string())
}

fn mihomo_asset_prefixes() -> Result<(&'static [&'static str], &'static str), String> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Ok((
        &["mihomo-linux-amd64-compatible-", "mihomo-linux-amd64-"],
        ".gz",
    ));
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Ok((&["mihomo-linux-arm64-"], ".gz"));
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Ok((
        &["mihomo-darwin-amd64-compatible-", "mihomo-darwin-amd64-"],
        ".gz",
    ));
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Ok((&["mihomo-darwin-arm64-"], ".gz"));
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Ok((
        &["mihomo-windows-amd64-compatible-", "mihomo-windows-amd64-"],
        ".zip",
    ));
    #[allow(unreachable_code)]
    Err("Unsupported OS/architecture for automatic Mihomo download".to_string())
}

fn concord_asset_suffixes() -> Result<&'static [&'static str], String> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Ok(&[
        "-x86_64-unknown-linux-musl.tar.gz",
        "-x86_64-unknown-linux-gnu.tar.gz",
    ]);
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    return Ok(&[
        "-aarch64-unknown-linux-musl.tar.gz",
        "-aarch64-unknown-linux-gnu.tar.gz",
    ]);
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Ok(&["-x86_64-apple-darwin.tar.gz"]);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Ok(&["-aarch64-apple-darwin.tar.gz"]);
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Ok(&["-x86_64-pc-windows-msvc.zip"]);
    #[allow(unreachable_code)]
    Err("Unsupported OS/architecture for automatic Concord download".to_string())
}

fn extract_from_zip(
    bytes: &[u8],
    bin_dir: &Path,
    expected_bin: &str,
    target_bin: &Path,
    extra_files: &[&str],
) -> Result<(), String> {
    let reader = Cursor::new(bytes);
    let mut archive =
        ZipArchive::new(reader).map_err(|e| format!("Failed to read zip archive: {e}"))?;
    let mut extracted = false;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("Zip entry error: {e}"))?;
        let Some(name) = file
            .enclosed_name()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        else {
            continue;
        };

        if name == expected_bin
            || (expected_bin == "mihomo.exe"
                && name.starts_with("mihomo")
                && name.ends_with(".exe"))
        {
            let mut buf = Vec::new();
            file.read_to_end(&mut buf)
                .map_err(|e| format!("Failed to extract {expected_bin}: {e}"))?;
            fs::write(target_bin, &buf)
                .map_err(|e| format!("Failed to write {expected_bin}: {e}"))?;
            extracted = true;
        } else if extra_files.contains(&name.as_str()) {
            let mut buf = Vec::new();
            if file.read_to_end(&mut buf).is_ok() {
                let _ = fs::write(bin_dir.join(&name), &buf);
            }
        }
    }

    if !extracted {
        return Err(format!(
            "Could not find {expected_bin} inside downloaded archive"
        ));
    }
    Ok(())
}

pub async fn download_core_binary(
    app_data_dir: &Path,
    settings: &AppSettings,
    core_type: CoreType,
    tag: Option<String>,
    core: &SharedCore,
    events: &EventSender,
) -> Result<CoreInfo, String> {
    let label = core_label(&core_type);
    let repo = match core_type {
        CoreType::SingBox => "SagerNet/sing-box",
        CoreType::Xray => "XTLS/Xray-core",
        CoreType::PattCore => "patterniha/Xray-core",
        CoreType::Leaf => "eycorsican/leaf",
        CoreType::Mihomo => "MetaCubeX/mihomo",
        CoreType::Concord => "concord-net/concord",
    };
    let repo_url = match tag.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => {
            if t.len() > 128
                || t.contains("..")
                || !t
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                return Err(format!("Invalid release tag: {t}"));
            }
            format!("https://api.github.com/repos/{repo}/releases/tags/{t}")
        }
        None => format!("https://api.github.com/repos/{repo}/releases/latest"),
    };

    {
        let mut guard = core.lock().await;
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            format!(
                "Fetching {label} release metadata ({}) from GitHub...",
                tag.as_deref().unwrap_or("latest")
            ),
        );
    }

    let client = reqwest::Client::builder()
        .user_agent("Lumina/0.1.0")
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let release: GitHubRelease = client
        .get(&repo_url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch {label} releases: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub API error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub release JSON: {e}"))?;

    let asset = match core_type {
        CoreType::SingBox => {
            let suffix = singbox_asset_suffix()?;
            release
                .assets
                .iter()
                .find(|a| a.name.ends_with(suffix))
                .ok_or_else(|| format!("No sing-box asset found ending with {suffix}"))?
        }
        CoreType::Xray | CoreType::PattCore => {
            let exact = xray_asset_name()?;
            release
                .assets
                .iter()
                .find(|a| a.name == exact)
                .ok_or_else(|| format!("No {label} asset found named {exact}"))?
        }
        CoreType::Leaf => {
            let exact = leaf_asset_name()?;
            release
                .assets
                .iter()
                .find(|a| a.name == exact)
                .ok_or_else(|| format!("No {label} asset found named {exact}"))?
        }
        CoreType::Mihomo => {
            let (prefixes, suffix) = mihomo_asset_prefixes()?;
            prefixes
                .iter()
                .find_map(|prefix| {
                    release.assets.iter().find(|a| {
                        a.name.starts_with(prefix)
                            && a.name.ends_with(suffix)
                            && !a.name.contains("go120")
                            && !a.name.contains("go122")
                            && !a.name.contains("go124")
                    })
                })
                .ok_or_else(|| {
                    format!("No {label} asset found matching {:?}*{suffix}", prefixes)
                })?
        }
        CoreType::Concord => {
            let suffixes = concord_asset_suffixes()?;
            suffixes
                .iter()
                .find_map(|suffix| {
                    release
                        .assets
                        .iter()
                        .find(|a| a.name.starts_with("concord-") && a.name.ends_with(suffix))
                })
                .ok_or_else(|| format!("No {label} asset found matching concord-*{:?}", suffixes))?
        }
    };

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

    let expected_url_prefix = format!("https://github.com/{repo}/releases/download/");
    if !asset.browser_download_url.starts_with(&expected_url_prefix) {
        return Err(format!(
            "Refusing to download release asset from unexpected URL: {}",
            asset.browser_download_url
        ));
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
    let expected_bin = match (&core_type, cfg!(target_os = "windows")) {
        (CoreType::SingBox, true) => "sing-box.exe",
        (CoreType::SingBox, false) => "sing-box",
        (CoreType::Xray | CoreType::PattCore, true) => "xray.exe",
        (CoreType::Xray | CoreType::PattCore, false) => "xray",
        (CoreType::Leaf, true) => "leaf.exe",
        (CoreType::Leaf, false) => "leaf",
        (CoreType::Mihomo, true) => "mihomo.exe",
        (CoreType::Mihomo, false) => "mihomo",
        (CoreType::Concord, true) => "concord.exe",
        (CoreType::Concord, false) => "concord",
    };
    let target_bin = bin_dir.join(bin_name(&core_type));

    let asset_name = asset.name.clone();
    let core_type_for_extract = core_type.clone();
    let bin_dir_for_extract = bin_dir.clone();
    let target_bin_for_extract = target_bin.clone();
    let bytes_for_extract = bytes.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        fs::create_dir_all(&bin_dir_for_extract)
            .map_err(|e| format!("Failed to create bin directory: {e}"))?;
        if asset_name.ends_with(".tar.gz") {
            let decoder = GzDecoder::new(bytes_for_extract.as_ref());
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
                if path.file_name().and_then(|n| n.to_str()) == Some(expected_bin) {
                    let mut buf = Vec::new();
                    entry
                        .read_to_end(&mut buf)
                        .map_err(|e| format!("Failed to extract {label}: {e}"))?;
                    fs::write(&target_bin_for_extract, &buf)
                        .map_err(|e| format!("Failed to write {label} binary: {e}"))?;
                    extracted = true;
                    break;
                }
            }
            if !extracted {
                return Err(format!(
                    "Could not find {expected_bin} binary inside downloaded archive"
                ));
            }
        } else if asset_name.ends_with(".zip") {
            let extra = match core_type_for_extract {
                CoreType::Xray | CoreType::PattCore => &["geoip.dat", "geosite.dat"][..],
                CoreType::SingBox | CoreType::Leaf | CoreType::Mihomo | CoreType::Concord => &[][..],
            };
            extract_from_zip(
                bytes_for_extract.as_ref(),
                &bin_dir_for_extract,
                expected_bin,
                &target_bin_for_extract,
                extra,
            )?;
        } else if asset_name.ends_with(".gz") {
            let mut decoder = GzDecoder::new(bytes_for_extract.as_ref());
            let mut buf = Vec::new();
            decoder
                .read_to_end(&mut buf)
                .map_err(|e| format!("Failed to decompress {label}: {e}"))?;
            fs::write(&target_bin_for_extract, &buf)
                .map_err(|e| format!("Failed to write {label} binary: {e}"))?;
        } else {
            return Err(format!("Unsupported archive format: {asset_name}"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o755);
            fs::set_permissions(&target_bin_for_extract, perms)
                .map_err(|e| format!("Failed to chmod {label}: {e}"))?;
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Extraction task failed: {e}"))??;

    {
        let mut guard = core.lock().await;
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            format!(
                "Installed {label} {} to {}",
                release.tag_name,
                target_bin.display()
            ),
        );
    }

    Ok(get_core_info_async(app_data_dir, settings).await)
}

fn parse_xray_stat_value(val: &Option<serde_json::Value>) -> u64 {
    match val {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

#[derive(Clone)]
struct AppliedCore {
    config: serde_json::Value,
    settings: AppSettings,
    profile_id: String,
    node_id: Option<String>,
    node_name: Option<String>,
    setup_id: Option<String>,
}

impl AppliedCore {
    fn matches(&self, other: &Self) -> bool {
        let a = &self.settings;
        let b = &other.settings;
        self.config == other.config
            && a.core_type == b.core_type
            && a.custom_core_path == b.custom_core_path
            && a.custom_xray_path == b.custom_xray_path
            && a.custom_pattcore_path == b.custom_pattcore_path
            && a.custom_leaf_path == b.custom_leaf_path
            && a.custom_mihomo_path == b.custom_mihomo_path
            && a.custom_concord_path == b.custom_concord_path
            && a.core_memory_limit_mb == b.core_memory_limit_mb
            && a.core_max_threads == b.core_max_threads
            && a.core_gc_percent == b.core_gc_percent
            && a.stats_poll_interval_ms == b.stats_poll_interval_ms
    }
}

struct PreparedCore {
    bin: PathBuf,
    path: PathBuf,
    health: Option<HealthPlan>,
    clash_secret: Option<String>,
    listeners: Vec<(String, u16)>,
    live_choices: HashMap<String, String>,
}

impl Drop for PreparedCore {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for seq in chars.by_ref() {
                if ('@'..='~').contains(&seq) {
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn format_startup_error(base: &str, lines: &[String], tun_mode: bool, bin: &Path) -> String {
    let clean: Vec<String> = lines
        .iter()
        .map(|l| strip_ansi(l).trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let best = clean
        .iter()
        .rev()
        .find(|l| {
            let lower = l.to_ascii_lowercase();
            lower.contains("failed to start")
                || lower.contains("fatal")
                || lower.contains("error")
                || lower.contains("operation not permitted")
                || lower.contains("permission denied")
        })
        .or_else(|| clean.last());
    let detail = match best {
        Some(line) => format!("{base}: {line}"),
        None => base.to_string(),
    };
    let perm_denied = clean.iter().any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.contains("operation not permitted") || lower.contains("permission denied")
    });
    if tun_mode && perm_denied {
        format!(
            "{detail}. TUN mode requires CAP_NET_ADMIN on {} (run: sudo setcap cap_net_admin+ep {})",
            bin.display(),
            bin.display()
        )
    } else {
        detail
    }
}

#[cfg(target_os = "linux")]
fn is_effective_root() -> bool {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return false;
    };
    status.lines().find_map(|line| {
        line.strip_prefix("Uid:")?
            .split_whitespace()
            .nth(1)
            .map(|euid| euid == "0")
    }) == Some(true)
}

#[cfg(target_os = "linux")]
fn find_system_tool(candidates: &[&str]) -> Option<PathBuf> {
    candidates.iter().map(PathBuf::from).find(|p| p.is_file())
}

#[cfg(any(target_os = "linux", test))]
fn getcap_has_net_admin(output: &str, bin: &Path) -> bool {
    let bin_prefix = bin.to_string_lossy();
    output.lines().any(|line| {
        let rest = line
            .strip_prefix(bin_prefix.as_ref())
            .map(str::trim)
            .unwrap_or_else(|| line.trim());
        let rest = rest.strip_prefix('=').map(str::trim).unwrap_or(rest);
        rest.split_whitespace().any(|clause| {
            let (names, flags) = if let Some(pair) = clause.split_once('=') {
                pair
            } else if let Some(pair) = clause.split_once('+') {
                pair
            } else {
                return false;
            };
            let has_name = names.split(',').any(|name| name.trim() == "cap_net_admin");
            has_name && flags.contains('e') && flags.contains('p')
        })
    })
}

async fn ensure_tun_capabilities(bin: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if is_effective_root() {
            return Ok(());
        }
        let target = fs::canonicalize(bin).unwrap_or_else(|_| bin.to_path_buf());
        let Some(getcap) = find_system_tool(&["/usr/bin/getcap", "/sbin/getcap", "/usr/sbin/getcap"])
        else {
            return Ok(());
        };
        let Ok(check) = Command::new(&getcap)
            .arg(&target)
            .stdin(Stdio::null())
            .output()
            .await
        else {
            return Ok(());
        };
        if check.status.success()
            && getcap_has_net_admin(&String::from_utf8_lossy(&check.stdout), &target)
        {
            return Ok(());
        }
        let setcap = find_system_tool(&["/usr/bin/setcap", "/sbin/setcap", "/usr/sbin/setcap"])
            .ok_or_else(|| {
                format!(
                    "TUN mode requires CAP_NET_ADMIN on {}, but setcap is not installed.",
                    target.display()
                )
            })?;
        let pkexec = find_system_tool(&["/usr/bin/pkexec"]).ok_or_else(|| {
            format!(
                "TUN mode requires CAP_NET_ADMIN on {}. Run: sudo setcap cap_net_admin+ep {}",
                target.display(),
                target.display()
            )
        })?;
        let output = tokio::time::timeout(
            Duration::from_secs(60),
            Command::new(&pkexec)
                .arg(&setcap)
                .arg("cap_net_admin+ep")
                .arg(&target)
                .stdin(Stdio::null())
                .output(),
        )
        .await
        .map_err(|_| "Timed out waiting for administrator authorization for TUN mode.".to_string())?
        .map_err(|err| format!("Failed to request administrator authorization for TUN mode: {err}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            let err = err.trim();
            let reason = if err.is_empty() {
                "authorization was cancelled or failed"
            } else {
                err
            };
            return Err(format!(
                "TUN mode requires CAP_NET_ADMIN on {} ({reason}). You can also run: sudo setcap cap_net_admin+ep {}",
                target.display(),
                target.display()
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = bin;
        Ok(())
    }
}

fn core_command(bin: &Path, core_type: &CoreType) -> Command {
    let mut cmd = Command::new(bin);
    cmd.kill_on_drop(true);
    if matches!(core_type, CoreType::Xray | CoreType::PattCore) {
        if let Some(parent) = bin.parent() {
            cmd.env("XRAY_LOCATION_ASSET", parent);
        }
    }
    cmd
}

impl PreparedCore {
    async fn new(
        app_data_dir: &Path,
        apply: &AppliedCore,
        live_choices: HashMap<String, String>,
    ) -> Result<Self, String> {
        let settings = &apply.settings;
        let core_type = &settings.core_type;
        let label = core_label(core_type);
        let bin = find_core_binary(app_data_dir, settings, core_type).ok_or_else(|| {
            format!("{label} core is not installed. Download it from Home or Settings.")
        })?;
        let mut config = apply.config.clone();
        let health = match core_type {
            CoreType::SingBox => HealthPlan::attach(&mut config)?,
            CoreType::Xray | CoreType::PattCore => HealthPlan::attach_xray(&mut config)?,
            CoreType::Leaf | CoreType::Mihomo | CoreType::Concord => None,
        };
        for outbound in config["outbounds"].as_array_mut().into_iter().flatten() {
            if outbound["type"] == "selector" {
                if let Some(selected) = outbound["tag"]
                    .as_str()
                    .and_then(|tag| live_choices.get(tag))
                {
                    if outbound["outbounds"]
                        .as_array()
                        .is_some_and(|members| members.iter().any(|member| member == selected))
                    {
                        outbound["default"] = serde_json::json!(selected);
                    }
                }
            }
        }
        let clash_secret = if matches!(*core_type, CoreType::Mihomo | CoreType::Concord) {
            let secret = uuid::Uuid::new_v4().to_string();
            config["secret"] = serde_json::json!(secret);
            Some(secret)
        } else {
            config
                .get_mut("experimental")
                .and_then(|value| value.get_mut("clash_api"))
                .and_then(serde_json::Value::as_object_mut)
                .map(|api| {
                    let secret = uuid::Uuid::new_v4().to_string();
                    api.insert("secret".into(), serde_json::json!(secret));
                    secret
                })
        };
        let mut listeners = if *core_type == CoreType::Leaf {
            Vec::new()
        } else {
            vec![("127.0.0.1".into(), settings.clash_api_port)]
        };
        for inbound in config["inbounds"].as_array().into_iter().flatten() {
            let Some(port) = inbound["listen_port"]
                .as_u64()
                .or_else(|| inbound["port"].as_u64())
                .and_then(|port| u16::try_from(port).ok())
            else {
                continue;
            };
            let address = match inbound["listen"]
                .as_str()
                .or_else(|| inbound["address"].as_str())
                .unwrap_or_default()
            {
                "" | "0.0.0.0" => "127.0.0.1",
                "::" => "::1",
                address => address,
            };
            if port != 0
                && !listeners
                    .iter()
                    .any(|(host, p)| host == address && *p == port)
            {
                listeners.push((address.to_string(), port));
            }
        }
        if matches!(*core_type, CoreType::Mihomo | CoreType::Concord) {
            let bind_host = match config["bind-address"].as_str().unwrap_or_default() {
                "" | "*" | "0.0.0.0" => "127.0.0.1",
                "::" => "::1",
                addr => addr,
            };
            for key in ["mixed-port", "socks-port", "port"] {
                if let Some(port) = config[key]
                    .as_u64()
                    .and_then(|p| u16::try_from(p).ok())
                    .filter(|p| *p != 0)
                {
                    if !listeners
                        .iter()
                        .any(|(host, p)| host == bind_host && *p == port)
                    {
                        listeners.push((bind_host.to_string(), port));
                    }
                }
            }
        }
        let prepared = Self {
            bin,
            path: app_data_dir.join(format!("runtime-config-{}.json", uuid::Uuid::new_v4())),
            health,
            clash_secret,
            listeners,
            live_choices,
        };
        let bytes = serde_json::to_vec(&config).map_err(|err| err.to_string())?;
        crate::storage::write_atomic_bytes(&prepared.path, &bytes)?;
        let mut check = core_command(&prepared.bin, core_type);
        let check_future = match core_type {
            CoreType::SingBox => {
                check.arg("check").arg("-c").arg(&prepared.path);
                check.output()
            }
            CoreType::Xray | CoreType::PattCore => {
                check.args(["run", "-test"]).arg("-c").arg(&prepared.path);
                check.output()
            }
            CoreType::Leaf => {
                check.arg("-T").arg("-c").arg(&prepared.path);
                check.output()
            }
            CoreType::Mihomo => {
                let mihomo_dir = app_data_dir.join("mihomo");
                let _ = fs::create_dir_all(&mihomo_dir);
                check
                    .arg("-t")
                    .arg("-d")
                    .arg(&mihomo_dir)
                    .arg("-f")
                    .arg(&prepared.path);
                check.output()
            }
            CoreType::Concord => {
                let concord_dir = app_data_dir.join("concord");
                let _ = fs::create_dir_all(&concord_dir);
                check
                    .arg("-t")
                    .arg("-d")
                    .arg(&concord_dir)
                    .arg("-c")
                    .arg(&prepared.path);
                check.output()
            }
        };
        let output = tokio::time::timeout(Duration::from_secs(8), check_future)
            .await
            .map_err(|_| format!("{label} configuration validation timed out."))?
            .map_err(|err| format!("{label} configuration check failed: {err}"))?;
        if !output.status.success() {
            let details = if output.stderr.is_empty() {
                &output.stdout
            } else {
                &output.stderr
            };
            let details = String::from_utf8_lossy(details);
            let details = strip_ansi(&details);
            let details: String = details.trim().chars().take(1800).collect();
            return Err(format!("{label} rejected the configuration: {details}"));
        }
        Ok(prepared)
    }

    async fn ready(&self, child: &mut Child) -> Result<(), String> {
        let expires = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(status) = child.try_wait().map_err(|err| err.to_string())? {
                return Err(format!("core exited during startup ({status})"));
            }
            let ready = futures::future::join_all(self.listeners.iter().map(|(host, port)| {
                tokio::time::timeout(
                    Duration::from_millis(100),
                    tokio::net::TcpStream::connect((host.as_str(), *port)),
                )
            }))
            .await;
            if ready.iter().all(|result| matches!(result, Ok(Ok(_)))) {
                // A core can bind some listeners before another bind fails.
                tokio::time::sleep(Duration::from_millis(50)).await;
                if child.try_wait().map_err(|err| err.to_string())?.is_none() {
                    return Ok(());
                }
            }
            if tokio::time::Instant::now() >= expires {
                return Err("core listeners did not become ready".to_string());
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn start_core(
    core: &SharedCore,
    events: &EventSender,
    app_data_dir: &Path,
    settings: &AppSettings,
    config: serde_json::Value,
    profile_id: String,
    node_id: Option<String>,
    node_name: Option<String>,
    setup_id: Option<String>,
) -> Result<(), String> {
    let lifecycle = { core.lock().await.lifecycle_lock.clone() };
    let _operation = lifecycle.lock().await;
    let proposed = AppliedCore {
        config,
        settings: settings.clone(),
        profile_id,
        node_id,
        node_name,
        setup_id,
    };
    let (previous, previous_status, live_choices) = {
        let mut state = core.lock().await;
        if state.connection.status == ConnectionStatus::Connected
            && state
                .child
                .as_mut()
                .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
            && state
                .applied
                .as_ref()
                .is_some_and(|previous| previous.matches(&proposed))
        {
            if state.connection.active_profile_id.as_deref() != Some(proposed.profile_id.as_str())
                || state.connection.active_node_id != proposed.node_id
                || state.connection.active_node_name != proposed.node_name
            {
                state.connection.active_profile_id = Some(proposed.profile_id);
                state.connection.active_node_id = proposed.node_id;
                state.connection.active_node_name = proposed.node_name;
                emit_status(&state, events);
            }
            return Ok(());
        }
        (
            state.applied.clone(),
            state.connection.clone(),
            state.live_choices.clone(),
        )
    };

    // Retain recovered paths only if the choice still exists and the edit
    // did not change the Group's intended policy or preferred member.
    let mut retained = live_choices.clone();
    if let Some(previous) = &previous {
        let describe = |config: &serde_json::Value| {
            config["outbounds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|outbound| {
                    let tag = outbound["tag"].as_str()?.to_string();
                    let kind = outbound["type"].as_str()?.to_string();
                    let members = outbound["outbounds"].as_array()?;
                    let requested = outbound["default"]
                        .as_str()
                        .or_else(|| members.first()?.as_str())?
                        .to_string();
                    Some((tag, (kind, requested, members.clone())))
                })
                .collect::<HashMap<_, _>>()
        };
        let old = describe(&previous.config);
        let next = describe(&proposed.config);
        retained.retain(|group, member| {
            if group == "auto" || group == "bal-auto" {
                return false;
            }
            let (Some((old_kind, old_default, _)), Some((kind, default, members))) =
                (old.get(group), next.get(group))
            else {
                return false;
            };
            old_kind == kind
                && old_default == default
                && members.iter().any(|value| value == member)
        });
    }
    // Validation, binary resolution and configuration I/O all happen before
    // touching the live listeners. Prepare rollback before committing too.
    let prepared = PreparedCore::new(app_data_dir, &proposed, retained).await?;
    if proposed.settings.proxy_mode == ProxyMode::Tun {
        ensure_tun_capabilities(&prepared.bin).await?;
    }
    let rollback = match previous.as_ref() {
        Some(previous) => Some(PreparedCore::new(app_data_dir, previous, live_choices).await?),
        None => None,
    };
    stop_core_inner(core, events, None).await?;
    match launch_core(core, events, proposed, prepared).await {
        Ok(()) => Ok(()),
        Err(error) => {
            let error = if let (Some(previous), Some(rollback)) = (previous, rollback) {
                match launch_core(core, events, previous, rollback).await {
                    Ok(()) => {
                        let mut state = core.lock().await;
                        state.connection.active_group_id = previous_status.active_group_id;
                        state.connection.active_group_name = previous_status.active_group_name;
                        emit_status(&state, events);
                        return Err(format!("{error}. The previous configuration was restored."));
                    }
                    Err(rollback_error) => format!(
                        "{error}. Restoring the previous configuration failed: {rollback_error}"
                    ),
                }
            } else {
                error
            };
            let mut state = core.lock().await;
            state.connection = ConnectionSnapshot {
                status: ConnectionStatus::Error,
                error: Some(error.clone()),
                connected_since: None,
                ..previous_status
            };
            emit_status(&state, events);
            Err(error)
        }
    }
}

/// Restart an exited process with the last configuration that was serving
/// traffic. User disconnect clears that configuration under the same lock.
pub(crate) async fn recover_exited_core(
    core: &SharedCore,
    events: &EventSender,
    app_data_dir: &Path,
) -> Result<(), String> {
    let lifecycle = core.lock().await.lifecycle_lock.clone();
    let _operation = lifecycle.lock().await;
    let (previous, status, live_choices) = {
        let mut state = core.lock().await;
        if state
            .child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
        {
            return Ok(());
        }
        let Some(previous) = state.applied.clone() else {
            return Ok(());
        };
        (
            previous,
            state.connection.clone(),
            state.live_choices.clone(),
        )
    };
    let prepared = PreparedCore::new(app_data_dir, &previous, live_choices).await?;
    stop_core_inner(core, events, None).await?;
    if let Err(error) = launch_core(core, events, previous.clone(), prepared).await {
        let mut state = core.lock().await;
        state.applied = Some(previous);
        state.connection = ConnectionSnapshot {
            status: ConnectionStatus::Error,
            error: Some(error.clone()),
            connected_since: None,
            ..status
        };
        emit_status(&state, events);
        return Err(error);
    }
    let mut state = core.lock().await;
    state.connection.active_group_id = status.active_group_id;
    state.connection.active_group_name = status.active_group_name;
    emit_status(&state, events);
    Ok(())
}

/// A live change that can be undone if another Setup rejects the same selection.
pub(crate) struct GroupSwitchReceipt {
    core: SharedCore,
    control: Control,
    process_id: Option<u32>,
    changes: Vec<(String, String, String)>,
}

impl GroupSwitchReceipt {
    pub(crate) async fn rollback(self) -> Result<(), String> {
        let lifecycle = self.core.lock().await.lifecycle_lock.clone();
        let _operation = lifecycle.lock().await;
        restore_group_changes(&self.core, &self.control, self.process_id, &self.changes).await
    }
}

fn fixed_group_member_prefix(balancer: &serde_json::Value, group: &str) -> Option<String> {
    if balancer["strategy"]["type"] != "random" {
        return None;
    }
    if group.starts_with("xgroup-") {
        return Some(format!("{group}-member-"));
    }
    let id = group.strip_prefix("bal-")?;
    let selector = balancer["selector"].as_array()?.first()?.as_str()?;
    [format!("g-{id}-"), format!("chain-{id}-")]
        .into_iter()
        .find(|prefix| selector.starts_with(prefix))
}

fn record_group_choice(state: &mut CoreState, group: &str, member: &str) {
    state
        .live_choices
        .insert(group.to_string(), member.to_string());
    // The running core has an API override; record the equivalent default so
    // recompiling the saved graph does not restart it solely for this choice.
    if let Some(applied) = &mut state.applied {
        for balancer in applied.config["routing"]["balancers"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            if balancer["tag"] == group
                && fixed_group_member_prefix(balancer, group)
                    .is_some_and(|prefix| member.starts_with(&prefix))
            {
                balancer["selector"] = serde_json::json!([member]);
            }
        }
    }
}

async fn restore_group_changes(
    core: &SharedCore,
    control: &Control,
    process_id: Option<u32>,
    changes: &[(String, String, String)],
) -> Result<(), String> {
    let mut failures = Vec::new();
    for (group, previous, selected) in changes.iter().rev() {
        let state = core.lock().await;
        if state.connection.status != ConnectionStatus::Connected
            || state.child.as_ref().and_then(Child::id) != process_id
        {
            failures.push(format!("'{group}' is running in a different core"));
            break;
        }
        drop(state);
        match control.current(group).await {
            Some(current) if current == *previous => {
                record_group_choice(&mut *core.lock().await, group, previous);
                continue;
            }
            Some(current) if current == *selected => {}
            Some(_) => {
                // A health decision or another operation superseded this change.
                failures.push(format!("'{group}' changed again before rollback"));
                continue;
            }
            None => {
                failures.push(format!("could not read '{group}' for rollback"));
                continue;
            }
        }
        if control.change(group, previous).await {
            record_group_choice(&mut *core.lock().await, group, previous);
        } else {
            failures.push(format!("could not restore '{group}'"));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join(", "))
    }
}

// Caller holds the lifecycle lock for the duration of preflight and switching.
async fn apply_group_targets(
    core: &SharedCore,
    control: Control,
    targets: Vec<(String, String)>,
) -> Result<Option<GroupSwitchReceipt>, String> {
    let process_id = core.lock().await.child.as_ref().and_then(Child::id);
    let mut planned = Vec::with_capacity(targets.len());
    for (group, selected) in targets {
        let previous = control.current(&group).await.ok_or_else(|| {
            format!("Could not read the current selection for '{group}'; no switch was made.")
        })?;
        planned.push((group, previous, selected));
    }
    let mut changes = Vec::new();
    for (group, previous, selected) in planned {
        if previous == selected {
            record_group_choice(&mut *core.lock().await, &group, &selected);
            continue;
        }
        let current = control.current(&group).await;
        if current.as_deref() != Some(previous.as_str()) {
            let error = format!("The selection for '{group}' changed before it could be switched.");
            return match restore_group_changes(core, &control, process_id, &changes).await {
                Ok(()) => Err(error),
                Err(rollback) => Err(format!("{error} Rollback was incomplete: {rollback}")),
            };
        }
        if !control.change(&group, &selected).await {
            // The request may have succeeded even if its response was lost.
            let observed = control.current(&group).await;
            let uncertain = observed.is_none();
            if observed.as_deref() == Some(selected.as_str()) {
                changes.push((group.clone(), previous, selected));
            }
            let error = if uncertain {
                format!("The switch for '{group}' failed and its resulting selection could not be verified.")
            } else {
                format!("The controller rejected the member switch for '{group}'.")
            };
            return match restore_group_changes(core, &control, process_id, &changes).await {
                Ok(()) => Err(error),
                Err(rollback) => Err(format!("{error} Rollback was incomplete: {rollback}")),
            };
        }
        record_group_choice(&mut *core.lock().await, &group, &selected);
        changes.push((group, previous, selected));
    }
    Ok(Some(GroupSwitchReceipt {
        core: core.clone(),
        control,
        process_id,
        changes,
    }))
}

pub(crate) async fn switch_configured_group(
    core: &SharedCore,
    aliases: &[String],
    node_id: &str,
) -> Result<Option<GroupSwitchReceipt>, String> {
    let lifecycle = core.lock().await.lifecycle_lock.clone();
    let _operation = lifecycle.lock().await;
    let (control, targets) = {
        let state = core.lock().await;
        if state.connection.status != ConnectionStatus::Connected {
            return Ok(None);
        }
        let applied = state
            .applied
            .as_ref()
            .ok_or("There is no running configuration.")?;
        let secret = state
            .clash_secret
            .as_ref()
            .ok_or("The controller is unavailable.")?;
        let mut targets = Vec::new();
        for outbound in applied.config["outbounds"].as_array().into_iter().flatten() {
            let Some(group) = outbound["tag"].as_str() else {
                continue;
            };
            if !aliases.iter().any(|alias| {
                group == alias
                    || group
                        .strip_prefix(alias)
                        .and_then(|suffix| suffix.strip_prefix('-'))
                        .is_some_and(|suffix| suffix.parse::<usize>().is_ok())
            }) {
                continue;
            }
            if let Some(member) = outbound["outbounds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .find(|tag| {
                    tag.ends_with(&format!("-{node_id}"))
                        || tag.rsplit_once('-').is_some_and(|(tag, suffix)| {
                            suffix.parse::<usize>().is_ok() && tag.ends_with(&format!("-{node_id}"))
                        })
                })
            {
                targets.push((group.to_string(), member.to_string()));
            }
        }
        for pg in applied.config["proxy-groups"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(group) = pg["name"].as_str() else {
                continue;
            };
            if !aliases.iter().any(|alias| {
                group == alias
                    || group
                        .strip_prefix(alias)
                        .and_then(|suffix| suffix.strip_prefix('-'))
                        .is_some_and(|suffix| suffix.parse::<usize>().is_ok())
            }) {
                continue;
            }
            if let Some(member) = pg["proxies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .find(|tag| {
                    tag.ends_with(&format!("-{node_id}"))
                        || tag.rsplit_once('-').is_some_and(|(tag, suffix)| {
                            suffix.parse::<usize>().is_ok() && tag.ends_with(&format!("-{node_id}"))
                        })
                })
            {
                targets.push((group.to_string(), member.to_string()));
            }
        }
        (Control::new(state.clash_api_port, secret.clone()), targets)
    };
    if targets.is_empty() {
        return Err("This member is absent from the running Setup.".into());
    }
    apply_group_targets(core, control, targets).await
}

/// Whether the running configuration exposes this Group as a live balancer.
pub(crate) async fn has_xray_group_balancer(core: &SharedCore, aliases: &[String]) -> bool {
    let state = core.lock().await;
    state.applied.as_ref().is_some_and(|applied| {
        applied.config["routing"]["balancers"]
            .as_array()
            .is_some_and(|balancers| {
                balancers
                    .iter()
                    .filter_map(|balancer| balancer["tag"].as_str())
                    .any(|tag| {
                        aliases.iter().any(|alias| {
                            tag == alias
                                || tag
                                    .strip_prefix(alias)
                                    .and_then(|s| s.strip_prefix('-'))
                                    .is_some_and(|s| s.parse::<usize>().is_ok())
                        })
                    })
            })
    })
}

/// Changes an Xray Group through its local routing service.
pub(crate) async fn switch_xray_configured_group(
    core: &SharedCore,
    aliases: &[String],
    node_id: &str,
) -> Result<Option<GroupSwitchReceipt>, String> {
    let lifecycle = core.lock().await.lifecycle_lock.clone();
    let _operation = lifecycle.lock().await;
    let (port, targets) = {
        let state = core.lock().await;
        if state.connection.status != ConnectionStatus::Connected {
            return Ok(None);
        }
        let applied = state
            .applied
            .as_ref()
            .ok_or("There is no running configuration.")?;
        let outbounds = applied.config["outbounds"]
            .as_array()
            .ok_or("Missing Xray outbounds.")?;
        let mut targets = Vec::new();
        for balancer in applied.config["routing"]["balancers"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(group) = balancer["tag"].as_str() else {
                continue;
            };
            if !aliases.iter().any(|alias| {
                group == alias
                    || group
                        .strip_prefix(alias)
                        .and_then(|suffix| suffix.strip_prefix('-'))
                        .is_some_and(|suffix| suffix.parse::<usize>().is_ok())
            }) {
                continue;
            }
            let selectors: Vec<_> = balancer["selector"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .filter(|prefix| !prefix.is_empty())
                .collect();
            if let Some(member) = outbounds
                .iter()
                .filter_map(|outbound| outbound["tag"].as_str())
                .find(|tag| {
                    (selectors.iter().any(|prefix| tag.starts_with(prefix))
                        || fixed_group_member_prefix(balancer, group)
                            .is_some_and(|prefix| tag.starts_with(&prefix)))
                        && (tag.ends_with(&format!("-{node_id}"))
                            || tag.rsplit_once('-').is_some_and(|(prefix, suffix)| {
                                suffix.parse::<usize>().is_ok()
                                    && prefix.ends_with(&format!("-{node_id}"))
                            }))
                })
            {
                targets.push((group.to_string(), member.to_string()));
            }
        }
        (state.clash_api_port, targets)
    };
    if targets.is_empty() {
        return Err("This member is absent from the running Xray Group.".into());
    }
    let control = Control::new_xray(port);
    apply_group_targets(core, control, targets).await
}

async fn launch_core(
    core: &SharedCore,
    events: &EventSender,
    apply: AppliedCore,
    mut prepared: PreparedCore,
) -> Result<(), String> {
    let AppliedCore {
        settings,
        profile_id,
        node_id,
        node_name,
        setup_id,
        ..
    } = &apply;
    let (profile_id, node_id, node_name, setup_id) = (
        profile_id.clone(),
        node_id.clone(),
        node_name.clone(),
        setup_id.clone(),
    );
    let core_type = settings.core_type.clone();
    let label = core_label(&core_type);
    let bin = &prepared.bin;
    let clash_secret = prepared.clash_secret.clone();
    let activity = Arc::new(tokio::sync::Notify::new());

    {
        let mut guard = core.lock().await;
        guard.setup_id = setup_id.clone();
        guard.active_core = core_type.clone();
        guard.clash_secret = clash_secret.clone();
        guard.connection = ConnectionSnapshot {
            status: ConnectionStatus::Connecting,
            error: None,
            active_profile_id: Some(profile_id.clone()),
            active_node_id: node_id.clone(),
            active_node_name: node_name.clone(),
            connected_since: None,
            active_group_id: None,
            active_group_name: None,
            setup_id: setup_id.clone(),
        };
        guard.clash_api_port = settings.clash_api_port;
        emit_status(&guard, events);
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            format!("Starting {label} using {}", bin.display()),
        );
    }

    let mut cmd = core_command(bin, &core_type);
    match core_type {
        CoreType::Leaf => {
            cmd.arg("-c").arg(&prepared.path);
        }
        CoreType::Mihomo => {
            if let Some(parent) = prepared.path.parent() {
                let mihomo_dir = parent.join("mihomo");
                let _ = fs::create_dir_all(&mihomo_dir);
                cmd.arg("-d").arg(mihomo_dir);
            }
            cmd.arg("-f").arg(&prepared.path);
        }
        CoreType::Concord => {
            cmd.arg("run");
            if let Some(parent) = prepared.path.parent() {
                let concord_dir = parent.join("concord");
                let _ = fs::create_dir_all(&concord_dir);
                cmd.arg("-d").arg(concord_dir);
            }
            cmd.arg("-c").arg(&prepared.path);
        }
        _ => {
            cmd.arg("run").arg("-c").arg(&prepared.path);
        }
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    if !matches!(core_type, CoreType::Leaf | CoreType::Concord) {
        if settings.core_memory_limit_mb > 0 {
            let limit_mb = settings.core_memory_limit_mb.clamp(16, 16384);
            cmd.env("GOMEMLIMIT", format!("{limit_mb}MiB"));
        }
        if settings.core_max_threads > 0 {
            let threads = settings.core_max_threads.clamp(1, 64);
            cmd.env("GOMAXPROCS", threads.to_string());
        }
        if settings.core_gc_percent > 0 && settings.core_gc_percent != 100 {
            let gc = settings.core_gc_percent.clamp(20, 400);
            cmd.env("GOGC", gc.to_string());
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn {label}: {e}"))?;

    let startup_lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut reader_tasks = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let core_clone = Arc::clone(core);
        let events_clone = events.clone();
        let startup_clone = Arc::clone(&startup_lines);
        let src = label;
        reader_tasks.push(tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                {
                    let mut buf = startup_clone.lock().await;
                    if buf.len() < 32 {
                        buf.push(line.clone());
                    }
                }
                let mut guard = core_clone.lock().await;
                push_log(&mut guard, Some(&events_clone), LogLevel::Info, src, line);
            }
        }));
    }

    if let Some(stderr) = child.stderr.take() {
        let core_clone = Arc::clone(core);
        let events_clone = events.clone();
        let startup_clone = Arc::clone(&startup_lines);
        let src = label;
        reader_tasks.push(tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                {
                    let mut buf = startup_clone.lock().await;
                    if buf.len() < 32 {
                        buf.push(line.clone());
                    }
                }
                let level =
                    if line.contains("ERROR") || line.contains("FATAL") || line.contains("[Error]")
                    {
                        LogLevel::Error
                    } else if line.contains("WARN") || line.contains("[Warning]") {
                        LogLevel::Warn
                    } else {
                        LogLevel::Info
                    };
                let mut guard = core_clone.lock().await;
                push_log(&mut guard, Some(&events_clone), level, src, line);
            }
        }));
    }

    if let Err(error) = prepared.ready(&mut child).await {
        let _ = child.kill().await;
        // Let stdout/stderr reader tasks flush the final error lines before formatting.
        let _ = tokio::time::timeout(
            Duration::from_millis(200),
            futures::future::join_all(reader_tasks),
        )
        .await;
        let captured = startup_lines.lock().await.clone();
        let detail = format_startup_error(
            &error,
            &captured,
            settings.proxy_mode == ProxyMode::Tun,
            &bin,
        );
        let mut state = core.lock().await;
        let message = format!("{label} failed to start: {detail}");
        push_log(
            &mut state,
            Some(events),
            LogLevel::Error,
            "core",
            message.clone(),
        );
        return Err(message);
    }

    let now_ts = Utc::now().timestamp();
    let api_port = settings.clash_api_port;
    let core_for_stats = Arc::clone(core);
    let events_for_stats = events.clone();
    let bin_for_stats = bin.clone();
    let stats_core_type = core_type.clone();
    let stats_setup_id = setup_id.clone();
    let stats_clash_secret = clash_secret.clone();
    let stats_interval_ms = settings.stats_poll_interval_ms.clamp(250, 10_000) as u64;

    // Stamp Connected + Child BEFORE spawning stats_task so stats_task never sees a stale Disconnected state.
    {
        let mut guard = core.lock().await;
        if let Some(old_stats) = guard.stats_task.take() {
            old_stats.abort();
        }
        guard.child = Some(child);
        guard.connection = ConnectionSnapshot {
            status: ConnectionStatus::Connected,
            error: None,
            active_profile_id: Some(profile_id),
            active_node_id: node_id,
            active_node_name: node_name,
            connected_since: Some(now_ts),
            active_group_id: None,
            active_group_name: None,
            setup_id: setup_id.clone(),
        };
        emit_status(&guard, events);
        push_log(
            &mut guard,
            Some(events),
            LogLevel::Info,
            "core",
            format!("Connected successfully ({label})"),
        );
    }

    let activity_for_stats = Arc::clone(&activity);
    let stats_task = tokio::spawn(async move {
        let check_child_exit = || {
            let core_ref = Arc::clone(&core_for_stats);
            let events_ref = events_for_stats.clone();
            async move {
                let mut guard = core_ref.lock().await;
                if guard.connection.status != ConnectionStatus::Connected {
                    return false;
                }
                if let Some(ref mut child) = guard.child {
                    if let Ok(Some(status)) = child.try_wait() {
                        guard.child = None;
                        let msg = format!("{label} exited unexpectedly ({status})");
                        guard.connection.status = ConnectionStatus::Error;
                        guard.connection.error = Some(msg.clone());
                        guard.connection.connected_since = None;
                        emit_status(&guard, &events_ref);
                        push_log(&mut guard, Some(&events_ref), LogLevel::Error, "core", msg);
                        return false;
                    }
                }
                true
            }
        };

        match stats_core_type {
            CoreType::SingBox | CoreType::Mihomo | CoreType::Concord => {
                // The traffic endpoint is a stream that stays open, so the
                // client gets a limit for the connection but not for the
                // whole answer: a limit for the answer would end the stream
                // after a moment.
                let client = reqwest::Client::builder()
                    .no_proxy()
                    .connect_timeout(Duration::from_secs(3))
                    .build()
                    .unwrap_or_default();
                let mut total_up: u64 = 0;
                let mut total_down: u64 = 0;
                let url = format!("http://127.0.0.1:{api_port}/traffic");
                let emit_interval = Duration::from_millis(stats_interval_ms);
                let mut last_emit = std::time::Instant::now() - emit_interval;

                let mut upload_only_intervals = 0;
                loop {
                    let mut req = client.get(&url);
                    if let Some(ref sec) = stats_clash_secret {
                        req = req.bearer_auth(sec);
                    }
                    // A core that stops answering must not keep this task
                    // waiting forever, or the check for an exited core never
                    // runs.
                    match tokio::time::timeout(Duration::from_secs(5), req.send()).await {
                        Ok(Ok(mut resp)) if resp.status().is_success() => {
                            let mut buf: Vec<u8> = Vec::new();
                            while let Ok(Ok(Some(chunk))) =
                                tokio::time::timeout(Duration::from_secs(4), resp.chunk()).await
                            {
                                if buf.len().saturating_add(chunk.len()) > 65_536 {
                                    buf.clear();
                                }
                                buf.extend_from_slice(&chunk);
                                while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                                    let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                                    let line = String::from_utf8_lossy(&line_bytes);
                                    let trimmed = line.trim();
                                    if trimmed.is_empty() {
                                        continue;
                                    }
                                    if let Ok(t) = serde_json::from_str::<ClashTraffic>(trimmed) {
                                        if t.up > 0 && t.down == 0 {
                                            upload_only_intervals += 1;
                                            if upload_only_intervals == 2 {
                                                activity_for_stats.notify_one();
                                            }
                                        } else {
                                            upload_only_intervals = 0;
                                        }
                                        total_up += t.up;
                                        total_down += t.down;
                                        if last_emit.elapsed() >= emit_interval {
                                            last_emit = std::time::Instant::now();
                                            let uptime =
                                                (Utc::now().timestamp() - now_ts).max(0) as u64;
                                            let stats = TrafficStats {
                                                up_speed: t.up,
                                                down_speed: t.down,
                                                total_up,
                                                total_down,
                                                uptime_secs: uptime,
                                                setup_id: stats_setup_id.clone(),
                                            };
                                            let _ =
                                                events_for_stats.send(LuminaEvent::Stats(stats));
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }

                    if !check_child_exit().await {
                        break;
                    }
                    // Also back off on a successful response followed by EOF.
                    tokio::time::sleep(Duration::from_millis(800)).await;
                }
            }
            CoreType::Xray | CoreType::PattCore => {
                let mut counter = TrafficCounter::default();
                let server_arg = format!("127.0.0.1:{api_port}");
                let poll_interval = Duration::from_millis(stats_interval_ms.max(500));

                loop {
                    tokio::time::sleep(poll_interval).await;

                    if !check_child_exit().await {
                        break;
                    }
                    if events_for_stats.receiver_count() == 0 {
                        counter.last = None;
                        continue;
                    }

                    let output = tokio::time::timeout(
                        Duration::from_secs(2),
                        core_command(&bin_for_stats, &stats_core_type)
                            .args(["api", "statsquery", "--server", &server_arg])
                            .output(),
                    )
                    .await
                    .ok()
                    .and_then(Result::ok);

                    let Some(parsed) = output.filter(|out| out.status.success()).and_then(|out| {
                        serde_json::from_slice::<XrayStatsResponse>(&out.stdout).ok()
                    }) else {
                        // Keep the previous timestamp so the next valid delta
                        // covers the whole gap, including the missed poll.
                        continue;
                    };
                    // The traffic of the user is measured where it
                    // arrives, on the inbounds the applications
                    // connect to. Reading the outbounds instead
                    // misses a group, where every server carries a
                    // share of it under its own tag, and counts a
                    // chain hop twice. The api inbound is Xray's own
                    // listener and never carries user traffic.
                    let mut up = 0u64;
                    let mut down = 0u64;
                    for item in parsed.stat {
                        let Some(rest) = item.name.strip_prefix("inbound>>>") else {
                            continue;
                        };
                        let Some((tag, direction)) = rest.split_once(">>>traffic>>>") else {
                            continue;
                        };
                        if tag == "api" {
                            continue;
                        }
                        match direction {
                            "uplink" => up += parse_xray_stat_value(&item.value),
                            "downlink" => down += parse_xray_stat_value(&item.value),
                            _ => {}
                        }
                    }
                    let (total_up, total_down) = (up, down);
                    let (up_speed, down_speed) =
                        counter.sample(Instant::now(), total_up, total_down);
                    let uptime = (Utc::now().timestamp() - now_ts).max(0) as u64;

                    let _ = events_for_stats.send(LuminaEvent::Stats(TrafficStats {
                        up_speed,
                        down_speed,
                        total_up,
                        total_down,
                        uptime_secs: uptime,
                        setup_id: stats_setup_id.clone(),
                    }));
                }
            }
            CoreType::Leaf => {
                // Leaf has no Clash/Xray stats API; just watch for unexpected exit.
                loop {
                    tokio::time::sleep(Duration::from_millis(stats_interval_ms.max(1000))).await;
                    if !check_child_exit().await {
                        break;
                    }
                }
            }
        }
    });

    {
        let mut guard = core.lock().await;
        guard.stats_task = Some(stats_task);
        guard.applied = Some(apply);
        guard.live_choices = std::mem::take(&mut prepared.live_choices);
        let control = match (&core_type, clash_secret) {
            (CoreType::SingBox | CoreType::Mihomo | CoreType::Concord, Some(secret)) => {
                Some(Control::new(api_port, secret))
            }
            (CoreType::Xray | CoreType::PattCore, _) => Some(Control::new_xray(api_port)),
            _ => None,
        };
        if let (Some(plan), Some(control)) = (prepared.health.take(), control) {
            guard.health_task = Some(tokio::spawn(health::supervise(
                plan,
                control,
                activity,
                Arc::clone(core),
                events.clone(),
            )));
        }
    }

    Ok(())
}

/// Stops a running core. The proxy owner is the host and HTTP port
/// Lumina set on the operating system: when it is given, the system proxy is
/// only given back if it still points at Lumina, so the settings of another
/// proxy client are never wiped. None leaves the system proxy alone.
pub async fn stop_core(
    core: &SharedCore,
    events: &EventSender,
    proxy_owner: Option<(&str, u16)>,
) -> Result<(), String> {
    let lifecycle = { core.lock().await.lifecycle_lock.clone() };
    let _op_guard = lifecycle.lock().await;
    stop_core_inner(core, events, proxy_owner).await
}

async fn stop_core_inner(
    core: &SharedCore,
    events: &EventSender,
    proxy_owner: Option<(&str, u16)>,
) -> Result<(), String> {
    let (mut child_opt, stats_opt, health_opt) = {
        let mut guard = core.lock().await;
        if guard.child.is_some() {
            guard.connection.status = ConnectionStatus::Disconnecting;
            emit_status(&guard, events);
        }
        guard.applied = None;
        guard.live_choices.clear();
        (
            guard.child.take(),
            guard.stats_task.take(),
            guard.health_task.take(),
        )
    };

    for handle in [stats_opt, health_opt].into_iter().flatten() {
        handle.abort();
    }

    if let Some(ref mut child) = child_opt {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }

    // The proxy of the machine is only given back when the core was really
    // carrying traffic: a setup that never came up has nothing to take
    // away, and the settings of the machine stay untouched. It is only given
    // back when the system proxy still points at Lumina, so the settings of
    // another proxy client are never wiped.
    if let Some((host, http_port)) = proxy_owner {
        if child_opt.is_some() {
            let _ = clear_system_proxy_if_matches(host, http_port);
        }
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
            active_group_id: None,
            active_group_name: None,
            setup_id: guard.setup_id.clone(),
        };
        emit_status(&guard, events);
        let _ = events.send(LuminaEvent::Stats(TrafficStats {
            setup_id: guard.setup_id.clone(),
            ..TrafficStats::default()
        }));
        if child_opt.is_some() {
            push_log(
                &mut guard,
                Some(events),
                LogLevel::Info,
                "core",
                "Disconnected",
            );
        }
    }

    Ok(())
}

pub async fn switch_active_proxy_with_secret(
    clash_port: u16,
    tag: &str,
    clash_secret: Option<&str>,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let url = format!("http://127.0.0.1:{clash_port}/proxies/proxy");
    let mut req = client.put(url).json(&serde_json::json!({ "name": tag }));
    if let Some(secret) = clash_secret.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(secret);
    }
    req.send()
        .await
        .map_err(|e| format!("Failed to switch proxy via Clash API: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Clash API rejected proxy switch: {e}"))?;
    Ok(())
}

pub async fn switch_active_proxy(clash_port: u16, tag: &str) -> Result<(), String> {
    switch_active_proxy_with_secret(clash_port, tag, None).await
}

/// Points a group at one of its servers while the tunnel stays up.
pub async fn switch_group_proxy_with_secret(
    clash_port: u16,
    group: &str,
    member_tag: &str,
    clash_secret: Option<&str>,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let encoded_group = url::form_urlencoded::byte_serialize(group.as_bytes()).collect::<String>();
    let url = format!("http://127.0.0.1:{clash_port}/proxies/{encoded_group}");
    let mut req = client
        .put(url)
        .json(&serde_json::json!({ "name": member_tag }));
    if let Some(secret) = clash_secret.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(secret);
    }
    req.send()
        .await
        .map_err(|e| format!("Failed to switch group server via Clash API: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Clash API rejected the group switch: {e}"))?;
    Ok(())
}

pub async fn switch_group_proxy(
    clash_port: u16,
    group: &str,
    member_tag: &str,
) -> Result<(), String> {
    switch_group_proxy_with_secret(clash_port, group, member_tag, None).await
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClashConnectionMetadata {
    #[serde(default)]
    pub network: String,
    #[serde(rename = "type", default)]
    pub inbound_type: String,
    #[serde(default)]
    pub source_ip: String,
    #[serde(default)]
    pub destination_ip: String,
    #[serde(default)]
    pub source_port: String,
    #[serde(default)]
    pub destination_port: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub process_path: String,
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClashConnectionItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub metadata: ClashConnectionMetadata,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub chains: Vec<String>,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub rule_payload: String,
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClashConnectionsPayload {
    #[serde(default)]
    pub download_total: u64,
    #[serde(default)]
    pub upload_total: u64,
    #[serde(default)]
    pub memory: Option<u64>,
    #[serde(default)]
    pub connections: Option<Vec<ClashConnectionItem>>,
}

pub async fn fetch_clash_connections(
    clash_port: u16,
    clash_secret: Option<&str>,
) -> Result<ClashConnectionsPayload, String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let url = format!("http://127.0.0.1:{clash_port}/connections");
    let mut req = client.get(url);
    if let Some(secret) = clash_secret.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(secret);
    }
    req.send()
        .await
        .map_err(|e| format!("Failed to fetch connections via Clash API: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Clash API rejected connections query: {e}"))?
        .json::<ClashConnectionsPayload>()
        .await
        .map_err(|e| format!("Failed to parse Clash connections payload: {e}"))
}

pub async fn close_clash_connection(
    clash_port: u16,
    clash_secret: Option<&str>,
    conn_id: &str,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let encoded_id = url::form_urlencoded::byte_serialize(conn_id.as_bytes()).collect::<String>();
    let url = format!("http://127.0.0.1:{clash_port}/connections/{encoded_id}");
    let mut req = client.delete(url);
    if let Some(secret) = clash_secret.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(secret);
    }
    req.send()
        .await
        .map_err(|e| format!("Failed to close connection via Clash API: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Clash API rejected closing connection: {e}"))?;
    Ok(())
}

pub async fn close_all_clash_connections(
    clash_port: u16,
    clash_secret: Option<&str>,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let url = format!("http://127.0.0.1:{clash_port}/connections");
    let mut req = client.delete(url);
    if let Some(secret) = clash_secret.filter(|s| !s.is_empty()) {
        req = req.bearer_auth(secret);
    }
    req.send()
        .await
        .map_err(|e| format!("Failed to close all connections via Clash API: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Clash API rejected closing all connections: {e}"))?;
    Ok(())
}

pub fn core_github_repo(core_type: &CoreType) -> &'static str {
    match core_type {
        CoreType::SingBox => "SagerNet/sing-box",
        CoreType::Xray => "XTLS/Xray-core",
        CoreType::PattCore => "patterniha/Xray-core",
        CoreType::Leaf => "eycorsican/leaf",
        CoreType::Mihomo => "MetaCubeX/mihomo",
        CoreType::Concord => "concord-net/concord",
    }
}

fn normalize_version_tag(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('v')
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string()
}

pub async fn check_core_update(
    app_data_dir: &Path,
    settings: &AppSettings,
    core_type: &CoreType,
) -> Result<crate::models::CoreUpdateInfo, String> {
    let mut check_settings = settings.clone();
    check_settings.core_type = core_type.clone();
    let info = get_core_info(app_data_dir, &check_settings);
    let installed_version = info
        .version
        .as_deref()
        .map(normalize_version_tag)
        .filter(|s| !s.is_empty());

    let repo = core_github_repo(core_type);
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Lumina")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let release: serde_json::Value = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to query GitHub releases: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub API error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse release metadata: {e}"))?;

    let latest_raw = release
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let latest_version = latest_raw
        .as_deref()
        .map(normalize_version_tag)
        .filter(|s| !s.is_empty());
    let release_url = release
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);

    let update_available = match (&installed_version, &latest_version) {
        (Some(inst), Some(lat)) => inst != lat,
        (None, Some(_)) => true,
        _ => false,
    };

    Ok(crate::models::CoreUpdateInfo {
        core_type: core_type.clone(),
        installed_version,
        latest_version,
        update_available,
        release_url,
    })
}

pub async fn upgrade_core_with_rollback(
    app_data_dir: &Path,
    settings: &AppSettings,
    core_type: &CoreType,
    core: &SharedCore,
    events: &EventSender,
) -> Result<CoreInfo, String> {
    let existing = find_core_binary(app_data_dir, settings, core_type);
    let backup_path = existing.as_ref().map(|p| {
        let mut s = p.as_os_str().to_os_string();
        s.push(".bak");
        std::path::PathBuf::from(s)
    });

    if let (Some(orig), Some(bak)) = (&existing, &backup_path) {
        if orig.exists() {
            std::fs::copy(orig, bak)
                .map_err(|e| format!("Failed to create backup before upgrade: {e}"))?;
        }
    }

    let res = download_core_binary(
        app_data_dir,
        settings,
        core_type.clone(),
        None,
        core,
        events,
    )
    .await;
    match res {
        Ok(info) => {
            if let Some(bak) = &backup_path {
                let _ = std::fs::remove_file(bak);
            }
            Ok(info)
        }
        Err(err) => {
            if let (Some(orig), Some(bak)) = (&existing, &backup_path) {
                if bak.exists() {
                    let _ = std::fs::copy(bak, orig);
                    let _ = std::fs::remove_file(bak);
                    return Err(format!(
                        "Upgrade failed ({err}); rolled back to previous binary."
                    ));
                }
            }
            Err(err)
        }
    }
}

#[test]
fn cumulative_stats_use_elapsed_time_and_reset_on_resubscribe() {
    let mut counter = TrafficCounter::default();
    let t = Instant::now();
    assert_eq!(counter.sample(t, 9000, 15000), (0, 0));
    assert_eq!(
        counter.sample(t + Duration::from_millis(500), 9100, 15200),
        (200, 400)
    );
    assert_eq!(
        counter.sample(t + Duration::from_millis(2500), 9400, 15300),
        (150, 50)
    );
    assert_eq!(counter.sample(t + Duration::from_secs(3), 0, 0), (0, 0));
    counter.last = None;
    assert_eq!(
        counter.sample(t + Duration::from_secs(90), 99999, 99999),
        (0, 0)
    );
}

#[cfg(test)]
mod group_switch_tests {
    use super::*;
    use axum::{
        extract::{Path as AxumPath, State},
        http::StatusCode,
        routing::get,
        Json, Router,
    };
    use serde_json::{json, Value};

    type Choices = Arc<Mutex<HashMap<String, String>>>;

    async fn get_choice(
        AxumPath(group): AxumPath<String>,
        State(choices): State<Choices>,
    ) -> Result<Json<Value>, StatusCode> {
        let choices = choices.lock().await;
        let now = choices.get(&group).ok_or(StatusCode::NOT_FOUND)?;
        Ok(Json(json!({"now": now})))
    }

    async fn set_choice(
        AxumPath(group): AxumPath<String>,
        State(choices): State<Choices>,
        Json(body): Json<Value>,
    ) -> StatusCode {
        if group == "reject" {
            return StatusCode::BAD_REQUEST;
        }
        let Some(member) = body["name"].as_str() else {
            return StatusCode::BAD_REQUEST;
        };
        let lost_response = group == "lost" && member == "new-c";
        choices.lock().await.insert(group, member.into());
        if lost_response {
            StatusCode::INTERNAL_SERVER_ERROR
        } else {
            StatusCode::NO_CONTENT
        }
    }

    async fn controller() -> (Control, Choices, tokio::task::JoinHandle<()>) {
        let choices = Arc::new(Mutex::new(HashMap::from([
            ("first".into(), "old-a".into()),
            ("reject".into(), "old-b".into()),
            ("lost".into(), "old-c".into()),
        ])));
        let app = Router::new()
            .route("/proxies/{group}", get(get_choice).put(set_choice))
            .with_state(choices.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (Control::new(port, "test-secret".into()), choices, task)
    }

    fn connected_core() -> SharedCore {
        let mut state = CoreState::default();
        state.connection.status = ConnectionStatus::Connected;
        Arc::new(Mutex::new(state))
    }

    #[tokio::test]
    async fn controller_rejection_restores_earlier_group_switches() {
        let (control, choices, task) = controller().await;
        let core = connected_core();
        let result = apply_group_targets(
            &core,
            control,
            vec![
                ("first".into(), "new-a".into()),
                ("reject".into(), "new-b".into()),
            ],
        )
        .await;
        assert!(result.is_err());
        assert_eq!(choices.lock().await["first"], "old-a");
        assert_eq!(core.lock().await.live_choices["first"], "old-a");
        task.abort();
    }

    #[tokio::test]
    async fn failed_response_after_switch_is_detected_and_restored() {
        let (control, choices, task) = controller().await;
        let core = connected_core();
        let result =
            apply_group_targets(&core, control, vec![("lost".into(), "new-c".into())]).await;
        assert!(result.is_err());
        assert_eq!(choices.lock().await["lost"], "old-c");
        task.abort();
    }

    #[tokio::test]
    async fn rollback_does_not_override_a_newer_recovery_choice() {
        let (control, choices, task) = controller().await;
        let core = connected_core();
        let receipt = apply_group_targets(&core, control, vec![("first".into(), "manual".into())])
            .await
            .unwrap()
            .unwrap();
        choices
            .lock()
            .await
            .insert("first".into(), "healthy-backup".into());
        let error = receipt.rollback().await.unwrap_err();
        assert!(error.contains("changed again"));
        assert_eq!(choices.lock().await["first"], "healthy-backup");
        task.abort();
    }

    #[tokio::test]
    async fn receipt_restores_a_successful_switch() {
        let (control, choices, task) = controller().await;
        let core = connected_core();
        let receipt = apply_group_targets(&core, control, vec![("first".into(), "manual".into())])
            .await
            .unwrap()
            .unwrap();
        receipt.rollback().await.unwrap();
        assert_eq!(choices.lock().await["first"], "old-a");
        assert_eq!(core.lock().await.live_choices["first"], "old-a");
        task.abort();
    }

    #[test]
    fn strip_ansi_removes_color_sequences_from_core_errors() {
        let raw = "\x1b[31mFATAL\x1b[0m[0000] initialize outbound[51]: uTLS is required by reality client";
        assert_eq!(
            strip_ansi(raw),
            "FATAL[0000] initialize outbound[51]: uTLS is required by reality client"
        );
    }

    #[test]
    fn getcap_has_net_admin_parses_libcap_formats() {
        let bin = Path::new("/home/ed/.local/share/app.lumina.client/bin/xray");
        assert!(getcap_has_net_admin(
            "/home/ed/.local/share/app.lumina.client/bin/xray cap_net_admin=ep\n",
            bin
        ));
        assert!(getcap_has_net_admin(
            "/home/ed/.local/share/app.lumina.client/bin/xray cap_net_bind_service,cap_net_admin=ep",
            bin
        ));
        assert!(getcap_has_net_admin(
            "/home/ed/.local/share/app.lumina.client/bin/xray = cap_net_admin+ep",
            bin
        ));
        assert!(getcap_has_net_admin(
            "/home/ed/.local/share/app.lumina.client/bin/xray cap_net_raw=ep cap_net_admin+ep",
            bin
        ));
        assert!(!getcap_has_net_admin("", bin));
        assert!(!getcap_has_net_admin(
            "/home/ed/.local/share/app.lumina.client/bin/xray cap_net_admin=p",
            bin
        ));
        assert!(!getcap_has_net_admin(
            "/home/ed/.local/share/app.lumina.client/bin/xray cap_net_raw=ep",
            bin
        ));
        let spaced = Path::new("/tmp/my cap_net_admin/xray");
        assert!(!getcap_has_net_admin("/tmp/my cap_net_admin/xray", spaced));
    }

    #[test]
    fn format_startup_error_surfaces_tun_permission_error_and_hint() {
        let lines = vec![
            "Xray 26.11.9".to_string(),
            "Failed to start: app/proxyman/inbound: failed to start proxy > operation not permitted"
                .to_string(),
        ];
        let msg = format_startup_error(
            "core exited during startup (exit status: 255)",
            &lines,
            true,
            Path::new("/usr/local/bin/xray"),
        );
        assert!(msg.contains("operation not permitted"));
        assert!(msg.contains("CAP_NET_ADMIN"));
        assert!(msg.contains("setcap"));
    }

    #[test]
    fn format_startup_error_picks_fatal_line_and_strips_ansi() {
        let lines = vec![
            "\x1b[31mFATAL\x1b[0m[0000] bind: address already in use".to_string(),
        ];
        let msg = format_startup_error(
            "core exited during startup (exit status: 1)",
            &lines,
            false,
            Path::new("/usr/local/bin/sing-box"),
        );
        assert_eq!(
            msg,
            "core exited during startup (exit status: 1): FATAL[0000] bind: address already in use"
        );
    }
}
