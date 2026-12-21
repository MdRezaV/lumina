use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::StreamExt;
use tokio::sync::{broadcast, Mutex};
use uuid::Uuid;

use crate::auth::AuthManager;
use crate::config_gen::{
    effective_listen_addr, generate_singbox_config, is_singbox_supported, node_tag,
    SINGBOX_VLESS_ENC_ERR,
};
use crate::core_manager::{
    close_all_clash_connections, close_clash_connection, download_core_binary, emit_status,
    fetch_clash_connections, find_core_binary, get_core_info_async, has_xray_group_balancer,
    push_log, recover_exited_core, start_core, stop_core, switch_active_proxy,
    switch_active_proxy_with_secret, switch_configured_group, switch_xray_configured_group,
    CoreState, EventSender, SharedCore,
};
use crate::graph::{
    active_group_ids_for_connected_setups, compile_graph_to_singbox, compile_graph_to_xray,
    seed_graph_from_legacy, setup_ids_using_group_in_graph, validate_graph, GraphEdgeKind,
    GraphNodeData, GraphSaveResult, RoutingGraph,
};
use crate::groups::{
    build_group_plans, build_group_views, group_chosen_node, group_primary_node, group_servers,
    group_tag, node_fingerprint, pick_test_servers,
};
use crate::latency::{
    classify_error, test_all_nodes, test_latency_via_http_proxy, test_speed_via_http_proxy,
    test_upload_via_http_proxy,
};
use crate::leaf_config::{compile_graph_to_leaf, generate_leaf_config};
use crate::mihomo_config::{compile_graph_to_mihomo, generate_mihomo_config};
use crate::models::{
    ActiveAutoNode, ActiveConnection, ActiveConnectionsSnapshot, AppSettings, AppliedProxy,
    BackupBundle, BootstrapState, ChainConfig, ChainMode, ChainStatus, ConnectionSnapshot,
    ConnectionStatus, CoreInfo, CoreType, CoreUpdateInfo, GroupAutoPolicy, GroupKind, GroupPick,
    GroupView, KillSwitchStatus, LanShareInfo, LatencyTestResult, LeakTestEndpoint, LeakTestResult,
    LogEntry, LogLevel, LuminaEvent, NetworkInfo, NodeReliability, PersistedState, Profile,
    ProxyGroup, ProxyMode, ProxyNode, RouteRule, RouteTestResult, ServerRef, ServiceStatus, Setup,
    SetupView, SpeedTestDirection, SpeedTestNodeResult, SpeedTestProgress, SubscriptionInfo,
    WarpConfig, XrayGroupPlan,
};
use crate::parser::{
    decode_profile_title, detect_country_code, parse_content, parse_subscription_userinfo,
    MAX_SUBSCRIPTION_BYTES,
};
use crate::service;
use crate::storage::Storage;
use crate::system_proxy::{
    apply_system_proxy, clear_system_proxy_if_matches, system_proxy_matches,
};
use crate::warp::register_warp;
use crate::xray_config::{build_xray_latency_probe_config, generate_xray_config};

pub struct LuminaRuntime {
    pub storage: Arc<Storage>,
    pub(crate) website_monitor: crate::monitor_state::WebsiteMonitor,
    pub profiles: Arc<Mutex<Vec<Profile>>>,
    pub settings: Arc<Mutex<AppSettings>>,
    /// Every proxy endpoint of the machine. Each one runs its own core.
    pub setups: Arc<Mutex<Vec<Setup>>>,
    /// One core per setup.
    pub cores: Arc<Mutex<HashMap<String, SharedCore>>>,
    pub auth: Arc<AuthManager>,
    pub events: EventSender,
    pub speed_test_cancel: Arc<AtomicBool>,
    pub speed_test_running: Arc<AtomicBool>,
    pub groups: Arc<Mutex<Vec<ProxyGroup>>>,
    pub group_running: Arc<Mutex<HashSet<String>>>,
    pub group_cancel: Arc<Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>>>,
    /// The setups that are up.
    pub connected_setups: Arc<Mutex<HashSet<String>>>,
    pub graph: Arc<Mutex<RoutingGraph>>,
    // Serialize edits that change a live endpoint, its source, or its mode.
    config_change: Mutex<()>,
    graph_save_lock: Mutex<()>,
    group_select_lock: Mutex<()>,
    subscription_update_lock: Mutex<()>,
    pub telemetry: Arc<Mutex<HashMap<String, NodeReliability>>>,
    pub http_client: reqwest::Client,
    pub shutdown_tx: tokio::sync::watch::Sender<bool>,
    /// The address Lumina put into the system proxy of the operating system.
    pub applied_proxy: Arc<Mutex<Option<AppliedProxy>>>,
}

struct GroupSwitchFailure {
    error: String,
    reloaded_setups: Vec<String>,
}

impl From<String> for GroupSwitchFailure {
    fn from(error: String) -> Self {
        Self {
            error,
            reloaded_setups: Vec::new(),
        }
    }
}

struct AtomicFlagGuard(Arc<AtomicBool>);

impl Drop for AtomicFlagGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct GroupRunningGuard {
    set: Arc<Mutex<HashSet<String>>>,
    group_id: String,
}

impl Drop for GroupRunningGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.set.try_lock() {
            guard.remove(&self.group_id);
        } else {
            let set = Arc::clone(&self.set);
            let gid = self.group_id.clone();
            tokio::spawn(async move {
                set.lock().await.remove(&gid);
            });
        }
    }
}

/// Fill in the missing country codes and give every server its own id.
///
/// A subscription can list the same endpoint twice under different names. A
/// refresh used to hand both entries the id of the first one, which left the
/// core configuration and the UI pointing at two servers with one id. Every
/// node gets a unique id here; the caller saves the profiles when this
/// reports a repair.
fn repair_profiles(profiles: &mut [Profile]) -> bool {
    let mut repaired = false;
    for p in profiles.iter_mut() {
        let mut seen_ids: HashSet<String> = HashSet::new();
        for n in p.nodes.iter_mut() {
            if n.country_code.is_none() {
                n.country_code = detect_country_code(&n.name);
            }
            if !seen_ids.insert(n.id.clone()) {
                n.id = Uuid::new_v4().to_string();
                repaired = true;
            }
        }
    }
    repaired
}

/// Builds the first setup of a machine that was used before the setups
/// existed. Everything it had becomes that one setup: the ports, the
/// subscription, the group, the routing rules and the chain.
fn migrate_to_setup(settings: &AppSettings, rules: &[RouteRule], state: &PersistedState) -> Setup {
    Setup {
        id: Uuid::new_v4().to_string(),
        name: "Default".to_string(),
        mixed_port: settings.mixed_port,
        http_port: settings.http_port,
        clash_api_port: settings.clash_api_port,
        listen_host: settings.proxy_listen_host.clone(),
        profile_id: state.active_profile_id.clone(),
        group_id: state.active_group_id.clone(),
        rules: rules.to_vec(),
        region_preset: settings.region_preset,
        enabled: true,
        autostart: true,
        default: true,
    }
}

/// SOCKS and HTTP share one mixed port. The HTTP field is kept in the stored
/// format for compatibility, but it always mirrors the mixed port.
fn normalize_setup_ports(mixed_port: &mut u16, http_port: &mut u16) -> bool {
    if *mixed_port == 0 && *http_port > 0 {
        *mixed_port = *http_port;
    }
    if *mixed_port == 0 {
        return false;
    }
    if *http_port != *mixed_port {
        *http_port = *mixed_port;
        return true;
    }
    false
}

fn normalize_graph_ports(graph: &mut RoutingGraph) -> bool {
    let mut changed = false;
    for node in graph.nodes.iter_mut() {
        if let GraphNodeData::Setup {
            mixed_port,
            http_port,
            ..
        } = &mut node.data
        {
            let current = (*mixed_port)
                .filter(|port| *port > 0)
                .or_else(|| (*http_port).filter(|port| *port > 0));
            let Some(port) = current else {
                continue;
            };
            if *mixed_port != Some(port) || *http_port != Some(port) {
                *mixed_port = Some(port);
                *http_port = Some(port);
                changed = true;
            }
        }
    }
    changed
}

/// The server the automatic selection landed on, with the subscription it
/// belongs to. The server comes from the active subscription first, the
/// others are the fallback.
fn resolve_auto_node(
    profiles: &[Profile],
    active_profile_id: Option<&str>,
    node_id: &str,
) -> Option<ActiveAutoNode> {
    let owner = active_profile_id
        .and_then(|pid| profiles.iter().find(|p| p.id == pid))
        .and_then(|p| {
            p.nodes
                .iter()
                .find(|n| n.id == node_id)
                .map(|n| (p.id.clone(), n.clone()))
        })
        .or_else(|| {
            profiles.iter().find_map(|p| {
                p.nodes
                    .iter()
                    .find(|n| n.id == node_id)
                    .map(|n| (p.id.clone(), n.clone()))
            })
        });
    owner.map(|(profile_id, node)| ActiveAutoNode {
        name: node.name,
        node_id: node.id,
        profile_id: Some(profile_id),
        latency_ms: node.latency_ms,
    })
}

fn resolve_auto_node_by_tag(
    profiles: &[Profile],
    active_profile_id: Option<&str>,
    outbound_tag: &str,
) -> Option<ActiveAutoNode> {
    let owner = active_profile_id
        .and_then(|pid| profiles.iter().find(|p| p.id == pid))
        .and_then(|p| {
            p.nodes
                .iter()
                .find(|n| outbound_matches_node_id(outbound_tag, &n.id) || n.id == outbound_tag)
                .map(|n| (p.id.clone(), n.clone()))
        })
        .or_else(|| {
            profiles.iter().find_map(|p| {
                p.nodes
                    .iter()
                    .find(|n| outbound_matches_node_id(outbound_tag, &n.id) || n.id == outbound_tag)
                    .map(|n| (p.id.clone(), n.clone()))
            })
        });
    owner.map(|(profile_id, node)| ActiveAutoNode {
        name: node.name,
        node_id: node.id,
        profile_id: Some(profile_id),
        latency_ms: node.latency_ms,
    })
}

fn tag_matches_alias(tag: &str, alias: &str) -> bool {
    tag == alias
        || tag
            .strip_prefix(alias)
            .and_then(|suffix| suffix.strip_prefix('-'))
            .is_some_and(|suffix| suffix.parse::<usize>().is_ok())
}

fn outbound_matches_node_id(tag: &str, node_id: &str) -> bool {
    let matches = |candidate: &str| {
        candidate
            .strip_suffix(node_id)
            .is_some_and(|s| s.ends_with('-'))
    };
    matches(tag)
        || tag
            .rsplit_once('-')
            .is_some_and(|(prefix, num)| num.parse::<usize>().is_ok() && matches(prefix))
}

fn apply_chain_to_settings(settings: &mut AppSettings, chain: &ChainConfig) {
    settings.chain_status = chain.status;
    settings.extra_security_mode = chain.extra_security_mode;
    settings.extra_security_profile_id = chain.extra_security_profile_id.clone();
    settings.unblocker_mode = chain.unblocker_mode;
    settings.unblocker_profile_id = chain.unblocker_profile_id.clone();
}

/// The settings a setup runs with: the global settings with the parts that
/// belong to a setup and its group taken over.
fn effective_settings(
    base: &AppSettings,
    setup: &Setup,
    group: Option<&ProxyGroup>,
    is_default: bool,
) -> AppSettings {
    let mut settings = base.clone();
    settings.mixed_port = setup.mixed_port;
    settings.http_port = setup.http_port;
    settings.clash_api_port = setup.clash_api_port;
    settings.region_preset = setup.region_preset;
    let default_chain = ChainConfig::default();
    let chain = group.map(|g| &g.chain).unwrap_or(&default_chain);
    apply_chain_to_settings(&mut settings, chain);
    settings.proxy_listen_host = if !setup.listen_host.trim().is_empty() {
        setup.listen_host.trim().to_string()
    } else if base.allow_lan {
        "0.0.0.0".to_string()
    } else {
        "127.0.0.1".to_string()
    };
    // A machine has one tunnel device, so only the setup the operating
    // system points at may take it.
    if !is_default && settings.proxy_mode == ProxyMode::Tun {
        settings.proxy_mode = ProxyMode::ProxyOnly;
    }
    settings
}

/// Whether an address belongs to the machine itself or to the local
/// network. A subscription URL is a place the user types, so it must not be
/// able to make the service read the local network for it.
pub(crate) fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                // Carrier grade NAT (100.64.0.0/10) reaches the network of the
                // provider, not the internet.
                || (v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1]))
        }
        std::net::IpAddr::V6(v6) => {
            let v6 = match v6.to_ipv4_mapped() {
                Some(v4) => return is_private_ip(std::net::IpAddr::V4(v4)),
                None => v6,
            };
            v6.is_loopback()
                || v6.is_unspecified()
                // Unique local (fc00::/7) and link local (fe80::/10).
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Whether a host points into the machine or the local network. A name that
/// does not resolve is treated as private: there is nothing to fetch then.
fn is_private_host_blocking(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return is_private_ip(ip);
    }
    use std::net::ToSocketAddrs;
    match (host, 0u16).to_socket_addrs() {
        Ok(mut addrs) => addrs.any(|addr| is_private_ip(addr.ip())),
        Err(_) => true,
    }
}

/// The same check, without blocking a worker thread. Used for the address
/// the subscription URL itself points at.
async fn is_private_host(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return is_private_ip(ip);
    }
    match tokio::net::lookup_host((host, 0u16)).await {
        Ok(mut addrs) => {
            let mut found = false;
            for addr in addrs.by_ref() {
                found = true;
                if is_private_ip(addr.ip()) {
                    return true;
                }
            }
            !found
        }
        Err(_) => true,
    }
}

impl LuminaRuntime {
    pub fn init(data_dir: PathBuf) -> Result<Self, String> {
        let storage = Arc::new(Storage::new(data_dir.clone())?);
        let website_monitor =
            crate::monitor_state::WebsiteMonitor::new(data_dir.join("monitoring.sqlite3"));
        let auth = Arc::new(AuthManager::new(data_dir)?);

        let mut profiles = storage.load_profiles();
        let repaired_ids = repair_profiles(&mut profiles);
        if repaired_ids {
            let _ = storage.save_profiles(&profiles);
        }
        let mut persisted_state = storage.load_state();
        if persisted_state.active_profile_id.is_none() {
            persisted_state.active_profile_id = profiles.first().map(|p| p.id.clone());
        }
        let mut settings = storage.load_settings();
        if normalize_setup_ports(&mut settings.mixed_port, &mut settings.http_port) {
            let _ = storage.save_settings(&settings);
        }
        let rules = storage.load_rules();
        let groups = storage.load_groups();
        let (events, _) = broadcast::channel(256);

        // A machine that was used before the setups existed gets one setup
        // that carries everything it had: the ports, the subscription, the
        // group, the routing rules and the chain.
        let mut setups = storage.load_setups();
        if setups.is_empty() {
            let setup = migrate_to_setup(&settings, &rules, &persisted_state);
            setups.push(setup);
            let _ = storage.save_setups(&setups);
        }
        if !setups.iter().any(|s| s.default) {
            setups[0].default = true;
        }
        let mut setups_changed = false;
        for setup in setups.iter_mut() {
            setups_changed |= normalize_setup_ports(&mut setup.mixed_port, &mut setup.http_port);
        }
        if setups_changed {
            let _ = storage.save_setups(&setups);
        }
        if setups
            .iter()
            .all(|s| s.profile_id.is_none() && s.group_id.is_none())
        {
            let first = profiles.first().map(|p| p.id.clone());
            for setup in setups.iter_mut() {
                if setup.default {
                    setup.profile_id = first.clone();
                    break;
                }
            }
        }

        // The setups that were up when the session ended come back up.
        let mut connected: HashSet<String> = persisted_state
            .connected_setups
            .iter()
            .filter(|id| setups.iter().any(|s| &s.id == *id))
            .cloned()
            .collect();
        if persisted_state.was_connected {
            if let Some(default) = setups.iter().find(|s| s.default) {
                connected.insert(default.id.clone());
            }
        }

        let default_setup_ids: HashSet<String> = setups
            .iter()
            .filter(|s| s.default)
            .map(|s| s.id.clone())
            .collect();

        let mut graph = match storage.load_graph() {
            Some(mut g) => {
                let removed_node_ids: HashSet<String> = g
                    .nodes
                    .iter()
                    .filter(|n| matches!(&n.data, GraphNodeData::Setup { setup_id, .. } if default_setup_ids.contains(setup_id)))
                    .map(|n| n.id.clone())
                    .collect();
                if !removed_node_ids.is_empty() {
                    g.nodes.retain(|n| !removed_node_ids.contains(&n.id));
                    g.edges.retain(|e| {
                        !removed_node_ids.contains(&e.source)
                            && !removed_node_ids.contains(&e.target)
                    });
                    let _ = storage.save_graph(&g);
                }
                g
            }
            None => {
                let seeded = seed_graph_from_legacy(&setups, &groups, &profiles, &settings);
                let _ = storage.save_graph(&seeded);
                seeded
            }
        };
        if normalize_graph_ports(&mut graph) {
            let _ = storage.save_graph(&graph);
        }

        let telemetry = storage.load_telemetry();
        let applied_proxy = storage.load_applied_proxy();
        let (shutdown_tx, _) = tokio::sync::watch::channel(false);
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Ok(Self {
            website_monitor,
            storage,
            profiles: Arc::new(Mutex::new(profiles)),
            settings: Arc::new(Mutex::new(settings)),
            setups: Arc::new(Mutex::new(setups)),
            cores: Arc::new(Mutex::new(HashMap::new())),
            auth,
            events,
            speed_test_cancel: Arc::new(AtomicBool::new(false)),
            speed_test_running: Arc::new(AtomicBool::new(false)),
            groups: Arc::new(Mutex::new(groups)),
            group_running: Arc::new(Mutex::new(HashSet::new())),
            group_cancel: Arc::new(Mutex::new(HashMap::new())),
            connected_setups: Arc::new(Mutex::new(connected)),
            graph: Arc::new(Mutex::new(graph)),
            config_change: Mutex::new(()),
            graph_save_lock: Mutex::new(()),
            group_select_lock: Mutex::new(()),
            subscription_update_lock: Mutex::new(()),
            telemetry: Arc::new(Mutex::new(telemetry)),
            http_client,
            shutdown_tx,
            applied_proxy: Arc::new(Mutex::new(applied_proxy)),
        })
    }

    /// Remembers what was up, so the next session can bring it back.
    async fn persist_state(&self) -> Result<(), String> {
        let default = self.default_setup().await;
        let connected: Vec<String> = {
            let guard = self.connected_setups.lock().await;
            let mut ids: Vec<String> = guard.iter().cloned().collect();
            ids.sort();
            ids
        };
        let was_connected = match default.as_ref() {
            Some(setup) => connected.iter().any(|id| id == &setup.id),
            None => false,
        };
        self.storage.save_state(&PersistedState {
            active_profile_id: default.as_ref().and_then(|s| s.profile_id.clone()),
            was_connected,
            active_group_id: default.as_ref().and_then(|s| s.group_id.clone()),
            connected_setups: connected,
        })
    }

    /// Marks a setup as up (or down) and remembers it for the next session.
    async fn set_setup_connected(&self, setup_id: &str, connected: bool) {
        {
            let mut guard = self.connected_setups.lock().await;
            if connected {
                guard.insert(setup_id.to_string());
            } else {
                guard.remove(setup_id);
            }
        }
        let _ = self.persist_state().await;
    }

    pub async fn maybe_auto_connect_on_startup(&self) {
        let auto_connect = {
            let settings = self.settings.lock().await;
            settings.auto_connect
        };
        let connected = self.connected_setups.lock().await.clone();
        // A session that ended while connected comes back connected: logging
        // out and in again, or a reboot, restores the same setups. The
        // auto-connect setting forces a connection even when the previous
        // run ended disconnected.
        if !auto_connect && connected.is_empty() {
            return;
        }
        let setups = self.setup_list().await;
        let wanted: Vec<String> = if connected.is_empty() {
            setups
                .iter()
                .filter(|s| s.enabled && s.autostart)
                .map(|s| s.id.clone())
                .collect()
        } else {
            setups
                .iter()
                .filter(|s| connected.contains(&s.id))
                .map(|s| s.id.clone())
                .collect()
        };
        for setup_id in wanted {
            let core = self.core_for(&setup_id).await;
            {
                let mut guard = core.lock().await;
                push_log(
                    &mut guard,
                    Some(&self.events),
                    LogLevel::Info,
                    "core",
                    if connected.is_empty() {
                        "Auto-connecting on service startup..."
                    } else {
                        "Restoring the previous connection..."
                    },
                );
            }
            // At boot the network may still be coming up, so retry a few
            // times before giving up.
            for attempt in 1..=5u32 {
                match self.connect_setup(&setup_id).await {
                    Ok(()) => break,
                    Err(err) => {
                        {
                            let mut guard = core.lock().await;
                            push_log(
                                &mut guard,
                                Some(&self.events),
                                LogLevel::Warn,
                                "core",
                                format!("Auto-connect attempt {attempt} failed: {err}"),
                            );
                        }
                        if attempt < 5 {
                            tokio::time::sleep(Duration::from_secs(5)).await;
                        }
                    }
                }
            }
        }
    }

    fn proxy_owner_candidates(
        http_port: u16,
        applied: Option<&AppliedProxy>,
    ) -> Vec<(String, u16)> {
        let mut owners = vec![("127.0.0.1".to_string(), http_port)];
        if let Some(applied) = applied {
            if !owners.iter().any(|(_, port)| *port == applied.http_port) {
                owners.push((applied.host.clone(), applied.http_port));
            }
        }
        owners
    }

    /// Puts the address into the system proxy of the operating system and
    /// writes it down, so it can be given back later.
    async fn apply_owned_system_proxy(
        &self,
        host: &str,
        http_port: u16,
        socks_port: u16,
    ) -> Result<(), String> {
        let host = host.to_string();
        let applied = tokio::task::spawn_blocking({
            let host = host.clone();
            move || apply_system_proxy(&host, http_port, socks_port)
        })
        .await
        .unwrap_or_else(|e| Err(format!("Task failed: {e}")));
        if applied.is_ok() {
            let applied = AppliedProxy {
                host: host.clone(),
                http_port,
                socks_port,
            };
            *self.applied_proxy.lock().await = Some(applied.clone());
            let _ = self.storage.save_applied_proxy(Some(&applied));
        }
        applied
    }

    /// The address the system proxy of the operating system holds because
    /// Lumina put it there. Without a match there is nothing to give back,
    /// and the proxy of another program is never touched.
    async fn owned_proxy_owner(&self, http_port: u16) -> Option<(String, u16)> {
        let applied = self.applied_proxy.lock().await.clone();
        for (host, port) in Self::proxy_owner_candidates(http_port, applied.as_ref()) {
            let matches = tokio::task::spawn_blocking({
                let host = host.clone();
                move || system_proxy_matches(&host, port)
            })
            .await
            .unwrap_or(false);
            if matches {
                return Some((host, port));
            }
        }
        None
    }

    /// Gives the system proxy back to the system, but only when it points at
    /// Lumina.
    async fn clear_owned_system_proxy(&self, http_port: u16) {
        let Some((host, port)) = self.owned_proxy_owner(http_port).await else {
            return;
        };
        let _ =
            tokio::task::spawn_blocking(move || clear_system_proxy_if_matches(&host, port)).await;
        *self.applied_proxy.lock().await = None;
        let _ = self.storage.save_applied_proxy(None);
    }

    /// Keeps the OS proxy pointed at the tunnel while the connection is up.
    /// At boot the desktop session may not exist yet, and the proxy settings
    /// can be cleared by the session itself or by another application.
    pub async fn system_proxy_watchdog(self: Arc<Self>) {
        let mut shutdown_rx = self.shutdown_tx.subscribe();
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
            if *shutdown_rx.borrow() {
                break;
            }
            let Ok(_edit) = self.config_change.try_lock() else {
                continue;
            };
            let settings = self.settings.lock().await.clone();
            if settings.proxy_mode != ProxyMode::SystemProxy {
                continue;
            }
            let Some(setup) = self.default_setup().await else {
                continue;
            };
            let core = self.core_for(&setup.id).await;
            let connected = {
                let guard = core.lock().await;
                guard.connection.status == ConnectionStatus::Connected
            };
            if !connected {
                continue;
            }
            let http_port = setup.http_port;
            let mixed_port = setup.mixed_port;
            let matches =
                tokio::task::spawn_blocking(move || system_proxy_matches("127.0.0.1", http_port))
                    .await
                    .unwrap_or(false);
            if matches {
                continue;
            }
            let apply_res = self
                .apply_owned_system_proxy("127.0.0.1", http_port, mixed_port)
                .await;
            if let Err(err) = apply_res {
                let mut guard = core.lock().await;
                push_log(
                    &mut guard,
                    Some(&self.events),
                    LogLevel::Warn,
                    "system-proxy",
                    format!("Could not re-apply the OS system proxy: {err}"),
                );
            }
        }
    }

    pub fn app_data_dir(&self) -> PathBuf {
        self.storage.base_dir().to_path_buf()
    }

    /// Every setup of the machine.
    pub async fn setup_list(&self) -> Vec<Setup> {
        self.setups.lock().await.clone()
    }

    /// The setup the operating system proxy points at.
    pub async fn default_setup(&self) -> Option<Setup> {
        let setups = self.setups.lock().await;
        setups
            .iter()
            .find(|s| s.default)
            .cloned()
            .or_else(|| setups.first().cloned())
    }

    pub async fn setup_by_id(&self, setup_id: &str) -> Option<Setup> {
        self.setups
            .lock()
            .await
            .iter()
            .find(|s| s.id == setup_id)
            .cloned()
    }

    /// The core of a setup. Every setup gets its own core the first time it
    /// needs one.
    pub async fn core_for(&self, setup_id: &str) -> SharedCore {
        let mut cores = self.cores.lock().await;
        if let Some(core) = cores.get(setup_id) {
            return Arc::clone(core);
        }
        let mut state = CoreState::default();
        state.setup_id = Some(setup_id.to_string());
        state.health_context = Some(crate::health::HealthContext {
            groups: Arc::clone(&self.groups),
            graph: Arc::clone(&self.graph),
            settings: Arc::clone(&self.settings),
            manual_benchmark_running: Arc::clone(&self.speed_test_running),
        });
        let core = Arc::new(Mutex::new(state));
        cores.insert(setup_id.to_string(), Arc::clone(&core));
        core
    }

    /// The core of the default setup: the one the interface reports on.
    pub async fn default_core(&self) -> SharedCore {
        match self.default_setup().await {
            Some(setup) => self.core_for(&setup.id).await,
            None => self.core_for("default").await,
        }
    }

    /// The setups as the interface sees them.
    pub async fn setup_views(&self) -> Vec<SetupView> {
        let setups = self.setup_list().await;
        let mut views = Vec::with_capacity(setups.len());
        for setup in setups {
            let core = self.core_for(&setup.id).await;
            let (status, node_name, group_name, core_type) = {
                let guard = core.lock().await;
                (
                    guard.connection.status,
                    guard.connection.active_node_name.clone(),
                    guard.connection.active_group_name.clone(),
                    guard.active_core.clone(),
                )
            };
            views.push(SetupView {
                setup,
                status,
                active_node_name: node_name,
                active_group_name: group_name,
                core_type,
            });
        }
        views
    }

    pub async fn get_bootstrap_state(&self) -> Result<BootstrapState, String> {
        let profiles = self.profiles.lock().await.clone();
        let settings = self.settings.lock().await.clone();
        let setups = self.setup_views().await;
        let default = self.default_setup().await;
        let groups = self.group_views().await;
        let core_guard = self.default_core().await;
        let (connection, mut logs): (ConnectionSnapshot, Vec<LogEntry>) = {
            let guard = core_guard.lock().await;
            (
                guard.connection.clone(),
                guard.logs.iter().cloned().collect(),
            )
        };
        drop(core_guard);
        // Every core has its own log. The page shows them all.
        for view in setups.iter() {
            let setup = &view.setup;
            if default.as_ref().map(|d| &d.id) == Some(&setup.id) {
                continue;
            }
            let core = self.core_for(&setup.id).await;
            let guard = core.lock().await;
            logs.extend(guard.logs.iter().cloned());
        }
        logs.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
        if logs.len() > 600 {
            let excess = logs.len() - 600;
            logs.drain(..excess);
        }
        let core_info =
            crate::core_manager::get_core_info_async(&self.app_data_dir(), &settings).await;
        let graph = self.get_editor_graph().await;

        Ok(BootstrapState {
            profiles,
            active_profile_id: default.as_ref().and_then(|s| s.profile_id.clone()),
            settings,
            rules: default
                .as_ref()
                .map(|s| s.rules.clone())
                .unwrap_or_default(),
            connection,
            core_info,
            logs,
            groups,
            active_group_id: default.as_ref().and_then(|s| s.group_id.clone()),
            setups,
            graph,
        })
    }

    pub async fn add_profile_from_content(
        &self,
        name: String,
        content: String,
    ) -> Result<Profile, String> {
        let nodes = parse_content(&content);
        if nodes.is_empty() {
            return Err("No valid proxy nodes found in the provided content.".to_string());
        }
        let first_node_id = nodes.first().map(|n| n.id.clone());
        let profile = Profile {
            id: Uuid::new_v4().to_string(),
            name: if name.trim().is_empty() {
                format!("Profile {}", Utc::now().format("%m-%d %H:%M"))
            } else {
                name.trim().to_string()
            },
            url: None,
            nodes,
            active_node_id: first_node_id,
            subscription_info: None,
            last_updated: Utc::now().to_rfc3339(),
            auto_update_hours: 0,
        };

        let mut profiles = self.profiles.lock().await;
        profiles.push(profile.clone());
        self.storage.save_profiles(&profiles)?;
        drop(profiles);

        self.adopt_profile(&profile.id).await?;
        Ok(profile)
    }

    async fn fetch_subscription(
        url: &str,
        user_agent: &str,
    ) -> Result<
        (
            Vec<ProxyNode>,
            Option<SubscriptionInfo>,
            Option<String>,
            u32,
        ),
        String,
    > {
        let ua = if user_agent.trim().is_empty() {
            "Lumina/0.1.0"
        } else {
            user_agent.trim()
        };
        let parsed = url::Url::parse(url.trim())
            .map_err(|_| "Subscription URL is not a valid address.".to_string())?;
        let host = parsed
            .host_str()
            .ok_or_else(|| "Subscription URL has no host.".to_string())?;
        // The service must not read the local network on behalf of a URL the
        // user typed, and it must not follow a server into it either.
        if is_private_host(host).await {
            return Err("Subscription URL must point to a public address.".to_string());
        }

        let client = reqwest::Client::builder()
            .user_agent(ua)
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                match attempt.url().host_str() {
                    Some(host) if is_private_host_blocking(host) => {
                        attempt.error("redirect to a private address")
                    }
                    _ => attempt.follow(),
                }
            }))
            .build()
            .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

        let mut resp = client
            .get(parsed)
            .send()
            .await
            .map_err(|e| format!("Failed to fetch subscription URL: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Subscription server returned error: {e}"))?;

        let sub_info = resp
            .headers()
            .get("subscription-userinfo")
            .and_then(|v| v.to_str().ok())
            .map(parse_subscription_userinfo);

        let remote_title = resp
            .headers()
            .get("profile-title")
            .and_then(|v| v.to_str().ok())
            .map(decode_profile_title)
            .filter(|s| !s.is_empty());

        let update_interval = resp
            .headers()
            .get("profile-update-interval")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(12);

        // The body is read with a limit, so a server that streams without
        // an end cannot fill the memory of the machine.
        let mut body = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Failed to read subscription body: {e}"))?
        {
            if body.len() + chunk.len() > MAX_SUBSCRIPTION_BYTES {
                return Err(format!(
                    "Subscription is larger than the {} MB limit.",
                    MAX_SUBSCRIPTION_BYTES / (1024 * 1024)
                ));
            }
            body.extend_from_slice(&chunk);
        }
        let body = String::from_utf8_lossy(&body).to_string();

        let nodes = parse_content(&body);
        if nodes.is_empty() {
            return Err("Subscription returned no supported proxy nodes.".to_string());
        }

        Ok((nodes, sub_info, remote_title, update_interval))
    }

    pub async fn add_profile_from_url(&self, name: String, url: String) -> Result<Profile, String> {
        let trimmed_url = url.trim().to_string();
        if !(trimmed_url.starts_with("http://") || trimmed_url.starts_with("https://")) {
            return Err("Subscription URL must start with http:// or https://".to_string());
        }

        let ua = self.settings.lock().await.subscription_user_agent.clone();
        let (nodes, sub_info, remote_title, update_interval) =
            Self::fetch_subscription(&trimmed_url, &ua).await?;
        let first_node_id = nodes.first().map(|n| n.id.clone());
        let resolved_name = if !name.trim().is_empty() {
            name.trim().to_string()
        } else if let Some(title) = remote_title {
            title
        } else {
            url::Url::parse(&trimmed_url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_string()))
                .unwrap_or_else(|| "Subscription".to_string())
        };

        let profile = Profile {
            id: Uuid::new_v4().to_string(),
            name: resolved_name,
            url: Some(trimmed_url),
            nodes,
            active_node_id: first_node_id,
            subscription_info: sub_info,
            last_updated: Utc::now().to_rfc3339(),
            auto_update_hours: update_interval,
        };

        let mut profiles = self.profiles.lock().await;
        profiles.push(profile.clone());
        self.storage.save_profiles(&profiles)?;
        drop(profiles);

        self.adopt_profile(&profile.id).await?;
        Ok(profile)
    }

    pub async fn update_profile_subscription(&self, profile_id: String) -> Result<Profile, String> {
        // Subscription refreshes share mutable membership state and may
        // reconnect live Setups. Serialize them so a failed refresh cannot
        // roll back over a newer refresh.
        let _update_guard = self.subscription_update_lock.lock().await;
        let sub_url = {
            let profiles = self.profiles.lock().await;
            profiles
                .iter()
                .find(|p| p.id == profile_id)
                .and_then(|p| p.url.clone())
                .ok_or_else(|| "Profile has no subscription URL to update.".to_string())?
        };

        let ua = self.settings.lock().await.subscription_user_agent.clone();
        let (nodes, sub_info, _, update_interval) = Self::fetch_subscription(&sub_url, &ua).await?;

        self.apply_subscription(profile_id, sub_url, nodes, sub_info, update_interval)
            .await
    }

    async fn apply_subscription(
        &self,
        profile_id: String,
        sub_url: String,
        nodes: Vec<ProxyNode>,
        sub_info: Option<SubscriptionInfo>,
        update_interval: u32,
    ) -> Result<Profile, String> {
        // Fetch outside the configuration lock. Keep it from the membership
        // change through core reloads and rollback, so a manual switch can
        // never select a temporary ID or be overwritten by a failed refresh.
        let edit = self.config_change.lock().await;
        let mut profiles = self.profiles.lock().await;
        let profile = profiles
            .iter_mut()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| "Profile not found".to_string())?;
        let previous = profile.clone();

        if profile.url.as_deref() != Some(&sub_url) {
            return Err("The subscription URL changed while the refresh was running.".into());
        }
        if nodes.is_empty() {
            return Err(
                "The subscription returned no configurations. The previous pool was retained."
                    .into(),
            );
        }
        let previous_members: HashSet<_> =
            profile.nodes.iter().map(|node| node.id.clone()).collect();
        let prev_active_id = profile.active_node_id.clone();
        let prev_active_name = prev_active_id
            .as_ref()
            .and_then(|id| profile.nodes.iter().find(|n| &n.id == id))
            .map(|n| n.name.clone());

        // The servers that were already there keep their id and their
        // measurements: the running core knows them by that id, so a refresh
        // does not change its configuration. An old node is only ever handed
        // out once: a subscription can list the same endpoint twice under
        // different names, and those entries must not share an id.
        let mut prev_by_fp: HashMap<String, VecDeque<ProxyNode>> = HashMap::new();
        for old in profile.nodes.drain(..) {
            prev_by_fp
                .entry(node_fingerprint(&old))
                .or_default()
                .push_back(old);
        }
        let mut nodes = nodes;
        let mut connection_changed = false;
        for node in nodes.iter_mut() {
            let fingerprint = node_fingerprint(node);
            if let Some(old) = prev_by_fp.get_mut(&fingerprint).and_then(|q| q.pop_front()) {
                node.id = old.id;
                if old.tls != node.tls
                    || old.obfs_password != node.obfs_password
                    || old.congestion_control != node.congestion_control
                {
                    connection_changed = true;
                } else {
                    node.latency_ms = old.latency_ms;
                    node.speed_mbps = old.speed_mbps;
                    node.upload_mbps = old.upload_mbps;
                    node.last_error = old.last_error;
                }
            }
        }

        let membership_changed = connection_changed
            || previous_members.len() != nodes.len()
            || nodes
                .iter()
                .any(|node| !previous_members.contains(&node.id));
        profile.nodes = nodes;
        if profile.auto_update_hours == 0 && update_interval > 0 {
            profile.auto_update_hours = update_interval;
        }
        profile.active_node_id = prev_active_id
            .filter(|id| profile.nodes.iter().any(|n| &n.id == id))
            .or_else(|| {
                prev_active_name
                    .and_then(|name| profile.nodes.iter().find(|n| n.name == name))
                    .map(|n| n.id.clone())
            })
            .or_else(|| profile.nodes.first().map(|n| n.id.clone()));
        if sub_info.is_some() {
            profile.subscription_info = sub_info;
        }
        profile.last_updated = Utc::now().to_rfc3339();
        let updated = profile.clone();
        self.storage.save_profiles(&profiles)?;
        drop(profiles);
        if !membership_changed {
            return Ok(updated);
        }
        self.reload_subscription_setups(updated, previous, &edit)
            .await
    }

    async fn reload_subscription_setups(
        &self,
        updated: Profile,
        previous: Profile,
        edit: &tokio::sync::MutexGuard<'_, ()>,
    ) -> Result<Profile, String> {
        let profile_id = updated.id.clone();
        let groups = self.groups.lock().await.clone();
        let graph = self.graph.lock().await.clone();
        let mut affected = crate::graph::setup_ids_using_profile_in_graph(&graph, &profile_id);
        for setup in self.setup_list().await {
            if setup.profile_id.as_deref() == Some(&profile_id) || setup.profile_id.is_none() {
                affected.insert(setup.id);
            }
        }
        for group in groups
            .iter()
            .filter(|group| group.profile_ids.contains(&profile_id))
        {
            affected.extend(self.setups_using_group(&group.id).await);
            affected.extend(self.setups_using_group_as_hop(&group.id).await);
        }
        let affected: Vec<_> = affected.into_iter().collect();
        let failures = self
            .reconnect_connected_setups(affected.clone(), edit)
            .await;
        if !failures.is_empty() {
            // Restore subscription-owned fields only. A name or URL edit may
            // have happened while the cores were reloading.
            {
                let mut profiles = self.profiles.lock().await;
                let profile = profiles
                    .iter_mut()
                    .find(|profile| profile.id == profile_id)
                    .ok_or_else(|| {
                        "Profile disappeared while rolling back its subscription update."
                            .to_string()
                    })?;
                profile.nodes = previous.nodes;
                profile.subscription_info = previous.subscription_info;
                profile.auto_update_hours = previous.auto_update_hours;
                profile.last_updated = previous.last_updated;
                let active_selection_unchanged = profile.active_node_id == updated.active_node_id;
                let active_selection_missing = !profile
                    .nodes
                    .iter()
                    .any(|node| Some(&node.id) == profile.active_node_id.as_ref());
                if active_selection_unchanged || active_selection_missing {
                    profile.active_node_id = previous.active_node_id;
                }
                self.storage.save_profiles(&profiles)?;
            }
            let rollback_failures = self.reconnect_connected_setups(affected, edit).await;
            let mut message = format!(
                "Subscription update was rolled back because a running Setup could not apply it: {}",
                failures.join("; ")
            );
            if !rollback_failures.is_empty() {
                message.push_str(&format!(
                    " The previous configuration also failed to reapply to: {}.",
                    rollback_failures.join("; ")
                ));
            }
            return Err(message);
        }
        // A scheduled refresh can replace node IDs while the dashboard is
        // still open. Notify clients only after all affected cores accepted it.
        let _ = self.events.send(LuminaEvent::Resync);
        Ok(updated)
    }

    pub async fn update_profile_meta(
        &self,
        profile_id: String,
        name: String,
        url: Option<String>,
        auto_update_hours: Option<u32>,
    ) -> Result<Profile, String> {
        let mut profiles = self.profiles.lock().await;
        let profile = profiles
            .iter_mut()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| "Profile not found".to_string())?;

        if !name.trim().is_empty() {
            profile.name = name.trim().to_string();
        }
        let cleaned_url = url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
        if let Some(ref u) = cleaned_url {
            if !u.starts_with("http://") && !u.starts_with("https://") {
                return Err("Subscription URL must start with http:// or https://".to_string());
            }
        }
        profile.url = cleaned_url;
        if let Some(hours) = auto_update_hours {
            profile.auto_update_hours = hours.min(168);
        }
        let updated = profile.clone();
        self.storage.save_profiles(&profiles)?;
        Ok(updated)
    }

    /// Gives a subscription to the default setup when it does not have one.
    async fn adopt_profile(&self, profile_id: &str) -> Result<(), String> {
        let mut setups = self.setups.lock().await;
        if setups
            .iter()
            .any(|s| s.profile_id.as_deref() == Some(profile_id))
        {
            return Ok(());
        }
        let mut changed = false;
        for setup in setups.iter_mut() {
            if setup.default && setup.profile_id.is_none() {
                setup.profile_id = Some(profile_id.to_string());
                changed = true;
                break;
            }
        }
        if changed {
            let snapshot = setups.clone();
            drop(setups);
            self.storage.save_setups(&snapshot)?;
            let _ = self.persist_state().await;
        }
        Ok(())
    }

    pub async fn delete_profile(&self, profile_id: String) -> Result<(), String> {
        let _edit = self.config_change.lock().await;
        let mut profiles = self.profiles.lock().await;
        profiles.retain(|p| p.id != profile_id);
        self.storage.save_profiles(&profiles)?;
        let replacement = profiles.first().map(|p| p.id.clone());
        drop(profiles);

        // A setup that ran through the deleted subscription falls back to
        // another one.
        let mut setups = self.setups.lock().await;
        let mut changed = false;
        for setup in setups.iter_mut() {
            if setup.profile_id.as_deref() == Some(profile_id.as_str()) {
                setup.profile_id = replacement.clone();
                changed = true;
            }
        }
        if changed {
            let snapshot = setups.clone();
            drop(setups);
            self.storage.save_setups(&snapshot)?;
            let _ = self.persist_state().await;
        }
        Ok(())
    }

    pub async fn set_active_profile(&self, profile_id: String) -> Result<(), String> {
        self.choose_profile(profile_id, None).await
    }

    pub async fn select_proxy_node(
        &self,
        profile_id: String,
        node_id: String,
    ) -> Result<(), String> {
        self.choose_profile(profile_id, Some(node_id)).await
    }

    // Validate the selection before touching the saved route. An invalid node,
    // rejected selector change or failed core preflight must leave the previous
    // preference and status intact, including when leaving a group.
    async fn choose_profile(
        &self,
        profile_id: String,
        node_id: Option<String>,
    ) -> Result<(), String> {
        let _edit = self.config_change.lock().await;
        let mut setup = self.default_setup().await.ok_or("No default setup.")?;
        let mut settings = self.settings.lock().await.clone();
        let manual = node_id.as_deref().filter(|id| *id != "auto");
        let target = {
            let profiles = self.profiles.lock().await;
            let profile = profiles
                .iter()
                .find(|p| p.id == profile_id)
                .ok_or("Profile not found")?;
            if profile.nodes.is_empty() {
                return Err("This profile has no servers.".into());
            }
            let xray = matches!(settings.core_type, CoreType::Xray | CoreType::PattCore);
            if xray
                && manual.is_none()
                && !profile
                    .nodes
                    .iter()
                    .any(crate::xray_config::is_xray_supported)
            {
                return Err("This profile requires sing-box. Change the core in Settings before selecting it.".into());
            }
            manual
                .map(|id| {
                    let node = profile
                        .nodes
                        .iter()
                        .find(|n| n.id == id)
                        .ok_or("Node not found")?;
                    if xray && !crate::xray_config::is_xray_supported(node) {
                        return Err(format!(
                            "{} requires sing-box. Change the core in Settings or select a different server.",
                            node.protocol.as_str()
                        ));
                    }
                    Ok((node_tag(node), node.name.clone()))
                })
                .transpose()?
        };
        let same_source =
            setup.group_id.is_none() && setup.profile_id.as_ref() == Some(&profile_id);
        if same_source && node_id.is_none() {
            return Ok(());
        }
        setup.profile_id = Some(profile_id.clone());
        setup.group_id = None;
        if node_id.is_some() {
            settings.auto_select = manual.is_none();
        }

        let core = self.core_for(&setup.id).await;
        let (connected, live_switch) = {
            let state = core.lock().await;
            let connected = state.connection.status == ConnectionStatus::Connected;
            let live = connected
                && same_source
                && state.active_core == CoreType::SingBox
                && settings.core_type == CoreType::SingBox
                && manual.is_some_and(|id| state.configured_nodes.contains(id));
            (
                connected,
                live.then(|| {
                    (
                        state.clash_api_port,
                        state.clash_secret.clone(),
                        state.lifecycle_lock.clone(),
                    )
                }),
            )
        };
        if let (Some((port, secret, lifecycle)), Some((tag, name)), Some(id)) =
            (live_switch, target, manual)
        {
            let _operation = lifecycle.lock().await;
            switch_active_proxy_with_secret(port, &tag, secret.as_deref()).await?;
            let mut state = core.lock().await;
            state.record_manual_proxy(tag, id, name);
            emit_status(&state, &self.events);
        } else if connected {
            self.apply_setup(&setup, &settings, manual).await?;
        }
        if let Some(id) = manual {
            let mut profiles = self.profiles.lock().await;
            let profile = profiles
                .iter_mut()
                .find(|p| p.id == profile_id)
                .ok_or("Profile not found")?;
            profile.active_node_id = Some(id.to_string());
            self.storage.save_profiles(&profiles)?;
        }
        if node_id.is_some() {
            let mut current = self.settings.lock().await;
            current.auto_select = settings.auto_select;
            self.storage.save_settings(&current)?;
        }
        if !same_source {
            self.save_source(setup).await?;
        }
        Ok(())
    }

    async fn save_source(&self, setup: Setup) -> Result<(), String> {
        let mut setups = self.setups.lock().await;
        let current = setups
            .iter_mut()
            .find(|s| s.id == setup.id)
            .ok_or("Setup not found.")?;
        current.profile_id = setup.profile_id;
        current.group_id = setup.group_id;
        self.storage.save_setups(&setups)?;
        drop(setups);
        self.persist_state().await
    }

    pub async fn website_monitor_worker(self: Arc<Self>) {
        self.website_monitor.run(&self).await;
    }

    pub(crate) async fn probe_website(
        &self,
        website: &str,
        setup_ids: Vec<String>,
    ) -> Result<Vec<crate::website_monitor::WebsiteProbe>, String> {
        use crate::website_monitor::{public_website, WebsiteProbe};

        if setup_ids.is_empty() || setup_ids.len() > 64 {
            return Err("Choose between 1 and 64 Setups to monitor.".into());
        }
        let target = public_website(website).await?;
        let mut seen = HashSet::new();
        let listeners = {
            let cores = self.cores.lock().await;
            setup_ids
                .into_iter()
                .filter(|id| seen.insert(id.clone()))
                .map(|id| {
                    let core = cores.get(&id).cloned();
                    (id, core)
                })
                .collect::<Vec<_>>()
        };
        Ok(futures::stream::iter(listeners)
            .map(|(id, core)| {
                let target = target.clone();
                async move {
                    let listener = match core {
                        Some(core) => core.lock().await.active_http_listener(),
                        None => None,
                    };
                    WebsiteProbe::through_setup(id, listener, target).await
                }
            })
            .buffer_unordered(4)
            .collect()
            .await)
    }

    /// Tests whether a setup endpoint is healthy and measures its latency.
    /// When the setup is running, probes through its local proxy port end-to-end;
    /// otherwise tests the setup's active target node directly.
    pub async fn test_setup_latency(&self, setup_id: &str) -> Result<LatencyTestResult, String> {
        let setup = self
            .setups
            .lock()
            .await
            .iter()
            .find(|s| s.id == setup_id)
            .cloned()
            .ok_or_else(|| "Endpoint not found.".to_string())?;

        let (connected, listen_port) = {
            let core_opt = self.cores.lock().await.get(setup_id).cloned();
            if let Some(core) = core_opt {
                let guard = core.lock().await;
                let is_up = guard.connection.status == ConnectionStatus::Connected;
                let port = if setup.http_port > 0 {
                    setup.http_port
                } else {
                    setup.mixed_port
                };
                (is_up && port > 0, port)
            } else {
                (false, 0)
            }
        };

        if connected {
            let (test_url, timeout_ms) = {
                let s = self.settings.lock().await;
                (
                    s.connection_test_url.clone(),
                    s.latency_test_timeout_ms.clamp(500, 30_000) as u64,
                )
            };
            return match crate::latency::test_latency_via_http_proxy(
                listen_port,
                timeout_ms,
                &test_url,
            )
            .await
            {
                Ok(ms) => Ok(LatencyTestResult {
                    latency_ms: Some(ms),
                    error: None,
                }),
                Err(err) => Ok(LatencyTestResult {
                    latency_ms: None,
                    error: Some(err),
                }),
            };
        }

        let target = {
            let groups = self.groups.lock().await.clone();
            let profiles = self.profiles.lock().await.clone();
            if let Some(gid) = setup.group_id.as_deref() {
                groups
                    .iter()
                    .find(|g| g.id == gid)
                    .and_then(|g| {
                        let servers = group_servers(g, &profiles);
                        let pool = if servers.kept.is_empty() {
                            &servers.all
                        } else {
                            &servers.kept
                        };
                        group_chosen_node(g, pool)
                            .and_then(|node| pool.iter().find(|(_, n)| n.id == node.id).cloned())
                            .or_else(|| pool.first().cloned())
                    })
                    .map(|(sr, node)| (sr.profile_id, node.id))
            } else if let Some(pid) = setup.profile_id.as_deref() {
                profiles.iter().find(|p| p.id == pid).and_then(|p| {
                    p.active_node_id
                        .clone()
                        .or_else(|| p.nodes.first().map(|n| n.id.clone()))
                        .map(|nid| (p.id.clone(), nid))
                })
            } else {
                None
            }
        };

        let Some((profile_id, node_id)) = target else {
            return Err("Start this endpoint or assign a profile/group to test it.".to_string());
        };
        self.test_node_latency(profile_id, node_id).await
    }

    pub async fn test_node_latency(
        &self,
        profile_id: String,
        node_id: String,
    ) -> Result<LatencyTestResult, String> {
        let node = {
            let profiles = self.profiles.lock().await;
            let profile = profiles
                .iter()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| "Profile not found".to_string())?;
            profile
                .nodes
                .iter()
                .find(|n| n.id == node_id)
                .cloned()
                .ok_or_else(|| "Node not found".to_string())?
        };
        let (clash_port, clash_secret) = {
            let core = self.default_core().await;
            let guard = core.lock().await;
            if guard.connection.status == ConnectionStatus::Connected
                && guard.active_core == CoreType::SingBox
            {
                (Some(guard.clash_api_port), guard.clash_secret.clone())
            } else {
                (None, None)
            }
        };

        let (test_url, timeout_ms, concurrency, retries, prefer_tcp, core_type) = {
            let s = self.settings.lock().await;
            (
                s.connection_test_url.clone(),
                s.latency_test_timeout_ms.clamp(500, 30000) as u64,
                s.latency_test_concurrency as usize,
                s.latency_test_retries as usize,
                s.prefer_tcp_ping,
                s.core_type.clone(),
            )
        };
        let default_chain_active = self.default_group_id().await;
        let has_active_chain = match default_chain_active {
            Some(gid) => self
                .groups
                .lock()
                .await
                .iter()
                .find(|g| g.id == gid)
                .map(|g| g.chain.status != ChainStatus::None)
                .unwrap_or(false),
            None => false,
        };
        let effective_clash_port = if prefer_tcp && !has_active_chain {
            None
        } else {
            clash_port
        };
        let node_name = node.name.clone();
        let result = if effective_clash_port.is_none()
            && !prefer_tcp
            && matches!(core_type, CoreType::Xray | CoreType::PattCore)
        {
            self.probe_latencies_via_ephemeral_xray(
                std::slice::from_ref(&node),
                timeout_ms,
                &test_url,
                concurrency,
                retries,
            )
            .await
        } else if effective_clash_port.is_some() && !is_singbox_supported(&node) {
            HashMap::from([(
                node.id.clone(),
                LatencyTestResult {
                    latency_ms: None,
                    error: Some(SINGBOX_VLESS_ENC_ERR.to_string()),
                },
            )])
        } else {
            crate::latency::test_all_nodes_with_secret(
                &[node],
                effective_clash_port,
                clash_secret.as_deref(),
                timeout_ms,
                &test_url,
                concurrency,
                retries,
            )
            .await
        };
        let res = result.get(&node_id).cloned().unwrap_or(LatencyTestResult {
            latency_ms: None,
            error: Some("No test result".to_string()),
        });

        let mut tested_fp: Option<String> = None;
        {
            let mut profiles = self.profiles.lock().await;
            if let Some(profile) = profiles.iter_mut().find(|p| p.id == profile_id) {
                if let Some(n) = profile.nodes.iter_mut().find(|n| n.id == node_id) {
                    n.latency_ms = res.latency_ms;
                    n.last_error = res.error.clone();
                    tested_fp = Some(node_fingerprint(n));
                }
                let _ = self.storage.save_profiles(&profiles);
            }
        }
        if let Some(fp) = tested_fp {
            let mut tel = self.telemetry.lock().await;
            crate::telemetry::record_sample(&mut tel, &fp, res.latency_ms);
            let _ = self.storage.save_telemetry(&tel);
        }

        if let Some(ref err) = res.error {
            let core = self.default_core().await;
            let mut guard = core.lock().await;
            push_log(
                &mut guard,
                Some(&self.events),
                LogLevel::Warn,
                "test",
                format!("Ping failed for {node_name}: {err}"),
            );
        }

        Ok(res)
    }

    pub async fn test_all_latencies(
        &self,
        profile_id: String,
    ) -> Result<HashMap<String, LatencyTestResult>, String> {
        let nodes = {
            let profiles = self.profiles.lock().await;
            let profile = profiles
                .iter()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| "Profile not found".to_string())?;
            profile.nodes.clone()
        };
        let (clash_port, clash_secret) = {
            let core = self.default_core().await;
            let guard = core.lock().await;
            if guard.connection.status == ConnectionStatus::Connected
                && guard.active_core == CoreType::SingBox
            {
                (Some(guard.clash_api_port), guard.clash_secret.clone())
            } else {
                (None, None)
            }
        };

        let (test_url, timeout_ms, concurrency, retries, prefer_tcp, core_type) = {
            let s = self.settings.lock().await;
            (
                s.connection_test_url.clone(),
                s.latency_test_timeout_ms.clamp(500, 30000) as u64,
                s.latency_test_concurrency as usize,
                s.latency_test_retries as usize,
                s.prefer_tcp_ping,
                s.core_type.clone(),
            )
        };
        let default_chain_active = self.default_group_id().await;
        let has_active_chain = match default_chain_active {
            Some(gid) => self
                .groups
                .lock()
                .await
                .iter()
                .find(|g| g.id == gid)
                .map(|g| g.chain.status != ChainStatus::None)
                .unwrap_or(false),
            None => false,
        };
        let effective_clash_port = if prefer_tcp && !has_active_chain {
            None
        } else {
            clash_port
        };
        let results = if effective_clash_port.is_none()
            && !prefer_tcp
            && matches!(core_type, CoreType::Xray | CoreType::PattCore)
        {
            self.probe_latencies_via_ephemeral_xray(
                &nodes,
                timeout_ms,
                &test_url,
                concurrency,
                retries,
            )
            .await
        } else if effective_clash_port.is_some() {
            let mut combined = HashMap::new();
            let mut supported = Vec::new();
            for n in &nodes {
                if !is_singbox_supported(n) {
                    combined.insert(
                        n.id.clone(),
                        LatencyTestResult {
                            latency_ms: None,
                            error: Some(SINGBOX_VLESS_ENC_ERR.to_string()),
                        },
                    );
                } else {
                    supported.push(n.clone());
                }
            }
            if !supported.is_empty() {
                combined.extend(
                    crate::latency::test_all_nodes_with_secret(
                        &supported,
                        effective_clash_port,
                        clash_secret.as_deref(),
                        timeout_ms,
                        &test_url,
                        concurrency,
                        retries,
                    )
                    .await,
                );
            }
            combined
        } else {
            crate::latency::test_all_nodes_with_secret(
                &nodes,
                effective_clash_port,
                clash_secret.as_deref(),
                timeout_ms,
                &test_url,
                concurrency,
                retries,
            )
            .await
        };

        let mut fail_count = 0usize;
        let mut first_error: Option<String> = None;
        let mut tel_samples: Vec<(String, Option<u32>)> = Vec::new();
        {
            let mut profiles = self.profiles.lock().await;
            if let Some(profile) = profiles.iter_mut().find(|p| p.id == profile_id) {
                for n in &mut profile.nodes {
                    if let Some(res) = results.get(&n.id) {
                        n.latency_ms = res.latency_ms;
                        n.last_error = res.error.clone();
                        tel_samples.push((node_fingerprint(n), res.latency_ms));
                        if let Some(ref err) = res.error {
                            fail_count += 1;
                            if first_error.is_none() {
                                first_error = Some(format!("{}: {}", n.name, err));
                            }
                        }
                    }
                }
                let _ = self.storage.save_profiles(&profiles);
            }
        }
        if !tel_samples.is_empty() {
            let mut tel = self.telemetry.lock().await;
            for (fp, lat) in tel_samples {
                crate::telemetry::record_sample(&mut tel, &fp, lat);
            }
            let _ = self.storage.save_telemetry(&tel);
        }

        if fail_count > 0 {
            let core = self.default_core().await;
            let mut guard = core.lock().await;
            let sample = first_error.unwrap_or_default();
            push_log(
                &mut guard,
                Some(&self.events),
                LogLevel::Warn,
                "test",
                format!("Latency test: {fail_count} server(s) failed ({sample})"),
            );
        }

        Ok(results)
    }

    async fn probe_latencies_via_ephemeral_xray(
        &self,
        nodes: &[ProxyNode],
        timeout_ms: u64,
        test_url: &str,
        concurrency: usize,
        retries: usize,
    ) -> HashMap<String, LatencyTestResult> {
        let mut results: HashMap<String, LatencyTestResult> = HashMap::new();
        if nodes.is_empty() {
            return results;
        }
        let settings = self.settings.lock().await.clone();
        let app_data_dir = self.app_data_dir();
        let max_attempts = retries.clamp(1, 5);
        let max_concurrency = concurrency.clamp(1, 64);

        for chunk in nodes.chunks(64) {
            let ports = match pick_free_ports(chunk.len()) {
                Ok(p) => p,
                Err(err) => {
                    for n in chunk {
                        results.insert(
                            n.id.clone(),
                            LatencyTestResult {
                                latency_ms: None,
                                error: Some(err.clone()),
                            },
                        );
                    }
                    continue;
                }
            };

            let (cfg, build_errors) = build_xray_latency_probe_config(chunk, &ports, &settings);
            let mut targets: Vec<(String, u16)> = Vec::new();
            for (node, &port) in chunk.iter().zip(ports.iter()) {
                if let Some(err) = build_errors.get(&node.id) {
                    results.insert(
                        node.id.clone(),
                        LatencyTestResult {
                            latency_ms: None,
                            error: Some(err.clone()),
                        },
                    );
                } else {
                    targets.push((node.id.clone(), port));
                }
            }
            if targets.is_empty() {
                continue;
            }

            let (mut child, config_file) =
                match spawn_ephemeral_core(&app_data_dir, &settings, cfg, "latency").await {
                    Ok(pair) => pair,
                    Err(err) => {
                        for (nid, _) in targets {
                            results.insert(
                                nid,
                                LatencyTestResult {
                                    latency_ms: None,
                                    error: Some(err.clone()),
                                },
                            );
                        }
                        continue;
                    }
                };

            let chunk_results: Vec<(String, LatencyTestResult)> = futures::stream::iter(targets)
                .map(|(nid, port)| {
                    let url = test_url.to_string();
                    async move {
                        let mut last_res = Err("No test attempt".to_string());
                        for _ in 0..max_attempts {
                            let res = test_latency_via_http_proxy(port, timeout_ms, &url).await;
                            if res.is_ok() {
                                last_res = res;
                                break;
                            }
                            last_res = res;
                        }
                        let dto = match last_res {
                            Ok(ms) => LatencyTestResult {
                                latency_ms: Some(ms),
                                error: None,
                            },
                            Err(err) => LatencyTestResult {
                                latency_ms: None,
                                error: Some(err),
                            },
                        };
                        (nid, dto)
                    }
                })
                .buffer_unordered(max_concurrency)
                .collect()
                .await;

            for (nid, dto) in chunk_results {
                results.insert(nid, dto);
            }

            let _ = child.kill().await;
            let _ = child.wait().await;
            drop(config_file);
        }

        results
    }

    pub async fn test_node_speed(
        &self,
        profile_id: String,
        node_id: String,
    ) -> Result<SpeedTestNodeResult, String> {
        if self
            .speed_test_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("A speed test is already running.".into());
        }
        let _running = AtomicFlagGuard(Arc::clone(&self.speed_test_running));
        let (mut profile, all_profiles) = {
            let profiles = self.profiles.lock().await;
            let profile = profiles
                .iter()
                .find(|profile| profile.id == profile_id)
                .cloned()
                .ok_or("Profile not found")?;
            (profile, profiles.clone())
        };
        let mut eph_settings = self.settings.lock().await.clone();
        let direction = eph_settings.speed_test_direction.clone();
        let size_bytes = eph_settings.speed_test_size_mb.clamp(1, 50) as usize * 1_000_000;
        let speed_timeout = u64::from(eph_settings.speed_test_timeout_secs);
        let down_url = eph_settings.speed_test_download_url.clone();
        let up_url = eph_settings.speed_test_upload_url.clone();
        eph_settings.auto_select = node_id == "auto";
        if !eph_settings.auto_select {
            let target_node = profile
                .nodes
                .iter()
                .find(|node| node.id == node_id)
                .ok_or("Server not found in this profile.")?;
            if eph_settings.core_type == CoreType::SingBox && !is_singbox_supported(target_node) {
                let err_msg = SINGBOX_VLESS_ENC_ERR.to_string();
                {
                    let mut profiles = self.profiles.lock().await;
                    if let Some(p) = profiles.iter_mut().find(|p| p.id == profile_id) {
                        if let Some(n) = p.nodes.iter_mut().find(|n| n.id == node_id) {
                            n.last_error = Some(err_msg.clone());
                        }
                        let _ = self.storage.save_profiles(&profiles);
                    }
                }
                let core = self.default_core().await;
                let mut guard = core.lock().await;
                push_log(
                    &mut guard,
                    Some(&self.events),
                    LogLevel::Warn,
                    "test",
                    format!("Speed test failed for node-{node_id}: {err_msg}"),
                );
                return Ok(SpeedTestNodeResult {
                    download_mbps: None,
                    upload_mbps: None,
                    error: Some(err_msg),
                });
            }
            profile.active_node_id = Some(node_id.clone());
        }
        let target_tag = if eph_settings.auto_select {
            "auto".into()
        } else {
            format!("node-{node_id}")
        };
        let ports = pick_free_ports(3)?;
        let effective_http_port = ports[1];
        eph_settings.proxy_mode = ProxyMode::ProxyOnly;
        eph_settings.allow_lan = false;
        eph_settings.mixed_port = ports[0];
        eph_settings.http_port = ports[1];
        eph_settings.clash_api_port = ports[2];
        let config = match eph_settings.core_type {
            CoreType::SingBox => {
                generate_singbox_config(&profile, &all_profiles, &eph_settings, &[], &[], None)
            }
            CoreType::Xray | CoreType::PattCore => generate_xray_config(
                &profile,
                &all_profiles,
                &eph_settings,
                &[],
                None,
                None,
                &[],
                None,
            )?,
            CoreType::Leaf => generate_leaf_config(
                &profile,
                &all_profiles,
                &eph_settings,
                &[],
                None,
                None,
                &[],
                None,
            )?,
            CoreType::Mihomo | CoreType::Concord => generate_mihomo_config(
                &profile,
                &all_profiles,
                &eph_settings,
                &[],
                None,
                &[],
                None,
            ),
        };
        let (mut child, file) =
            spawn_ephemeral_core(&self.app_data_dir(), &eph_settings, config, "single").await?;
        if matches!(eph_settings.core_type, CoreType::SingBox | CoreType::Mihomo | CoreType::Concord) {
            switch_active_proxy(ports[2], &target_tag).await?;
        }

        let mut errors: Vec<String> = Vec::new();
        let down = if matches!(
            direction,
            SpeedTestDirection::Download | SpeedTestDirection::Both
        ) {
            match test_speed_via_http_proxy(
                effective_http_port,
                size_bytes,
                speed_timeout,
                &down_url,
            )
            .await
            {
                Ok(v) => Some(v),
                Err(e) => {
                    errors.push(e);
                    None
                }
            }
        } else {
            None
        };
        let up = if matches!(
            direction,
            SpeedTestDirection::Upload | SpeedTestDirection::Both
        ) {
            match test_upload_via_http_proxy(
                effective_http_port,
                size_bytes,
                speed_timeout,
                &up_url,
            )
            .await
            {
                Ok(v) => Some(v),
                Err(e) => {
                    errors.push(e);
                    None
                }
            }
        } else {
            None
        };

        let _ = child.kill().await;
        let _ = child.wait().await;
        drop(file);
        let combined_error = if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        };

        if node_id != "auto" {
            let mut profiles = self.profiles.lock().await;
            if let Some(profile) = profiles.iter_mut().find(|p| p.id == profile_id) {
                if let Some(n) = profile.nodes.iter_mut().find(|n| n.id == node_id) {
                    if down.is_some() {
                        n.speed_mbps = down;
                    }
                    if up.is_some() {
                        n.upload_mbps = up;
                    }
                    if combined_error.is_some() {
                        n.last_error = combined_error.clone();
                    } else if down.is_some() || up.is_some() {
                        n.last_error = None;
                    }
                }
                let _ = self.storage.save_profiles(&profiles);
            }
        }

        if let Some(ref err) = combined_error {
            let core = self.default_core().await;
            let mut guard = core.lock().await;
            push_log(
                &mut guard,
                Some(&self.events),
                LogLevel::Warn,
                "test",
                format!("Speed test failed for {target_tag}: {err}"),
            );
        }

        Ok(SpeedTestNodeResult {
            download_mbps: down,
            upload_mbps: up,
            error: combined_error,
        })
    }

    pub async fn start_speed_test(
        &self,
        profile_id: String,
        node_ids: Vec<String>,
        direction: SpeedTestDirection,
        size_mb: u32,
        limit: u32,
    ) -> Result<(), String> {
        if self
            .speed_test_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("A speed test is already running.".to_string());
        }
        let running_guard = AtomicFlagGuard(Arc::clone(&self.speed_test_running));

        let (speed_timeout, down_url, up_url, settings_snapshot) = {
            let mut settings = self.settings.lock().await;
            settings.speed_test_direction = direction.clone();
            settings.speed_test_size_mb = size_mb.clamp(1, 50);
            settings.speed_test_limit = limit;
            self.storage.save_settings(&settings)?;
            (
                u64::from(settings.speed_test_timeout_secs),
                settings.speed_test_download_url.clone(),
                settings.speed_test_upload_url.clone(),
                settings.clone(),
            )
        };

        let targets: Vec<String> = if limit > 0 {
            node_ids.into_iter().take(limit as usize).collect()
        } else {
            node_ids
        };
        let total = targets.len();
        if total == 0 {
            return Err("No servers selected for speed test.".to_string());
        }

        self.speed_test_cancel.store(false, Ordering::SeqCst);

        let cancel_flag = Arc::clone(&self.speed_test_cancel);
        let profiles_arc = Arc::clone(&self.profiles);
        let storage_arc = Arc::clone(&self.storage);
        let core_arc = self.default_core().await;
        let events_tx = self.events.clone();
        let app_data_dir = self.app_data_dir();
        let size_bytes = (size_mb.clamp(1, 50) as usize) * 1_000_000;

        tokio::spawn(async move {
            let _running_guard = running_guard;
            let _ = events_tx.send(LuminaEvent::SpeedProgress(SpeedTestProgress {
                running: true,
                profile_id: profile_id.clone(),
                group_id: None,
                completed: 0,
                total,
                current_node_id: targets.first().cloned(),
                last_node_id: None,
                download_mbps: None,
                upload_mbps: None,
                last_error: None,
            }));

            let mut shared_ephemeral: Option<(tokio::process::Child, EphemeralConfig, u16, u16)> =
                None;
            if settings_snapshot.core_type == CoreType::SingBox {
                let (profile_opt, all_profiles) = {
                    let profiles = profiles_arc.lock().await;
                    (
                        profiles.iter().find(|p| p.id == profile_id).cloned(),
                        profiles.clone(),
                    )
                };
                if let Some(profile) = profile_opt {
                    if let Ok(ports) = pick_free_ports(3) {
                        let (m, h, a) = (ports[0], ports[1], ports[2]);
                        let mut eph_settings = settings_snapshot.clone();
                        eph_settings.proxy_mode = ProxyMode::ProxyOnly;
                        eph_settings.allow_lan = false;
                        eph_settings.mixed_port = m;
                        eph_settings.http_port = h;
                        eph_settings.clash_api_port = a;
                        let cfg = generate_singbox_config(
                            &profile,
                            &all_profiles,
                            &eph_settings,
                            &[],
                            &[],
                            None,
                        );
                        if let Ok((child, path)) =
                            spawn_ephemeral_core(&app_data_dir, &eph_settings, cfg, "batch").await
                        {
                            shared_ephemeral = Some((child, path, a, h));
                        }
                    }
                }
            }

            let mut completed = 0usize;
            for (idx, nid) in targets.iter().enumerate() {
                if cancel_flag.load(Ordering::SeqCst) {
                    break;
                }
                let tag = format!("node-{nid}");
                let mut down = None;
                let mut up = None;
                let mut node_error: Option<String> = None;

                if let Some((_, _, eph_clash, eph_http)) = shared_ephemeral {
                    let unsupported_for_singbox = {
                        let profiles = profiles_arc.lock().await;
                        profiles
                            .iter()
                            .find(|p| p.id == profile_id)
                            .and_then(|p| p.nodes.iter().find(|n| &n.id == nid))
                            .is_some_and(|n| !is_singbox_supported(n))
                    };
                    if unsupported_for_singbox {
                        node_error = Some(SINGBOX_VLESS_ENC_ERR.to_string());
                    } else if let Err(raw) = switch_active_proxy(eph_clash, &tag).await {
                        node_error = Some(classify_error(&raw));
                    } else {
                        let mut errs: Vec<String> = Vec::new();
                        if matches!(
                            direction,
                            SpeedTestDirection::Download | SpeedTestDirection::Both
                        ) {
                            match test_speed_via_http_proxy(
                                eph_http,
                                size_bytes,
                                speed_timeout,
                                &down_url,
                            )
                            .await
                            {
                                Ok(v) => down = Some(v),
                                Err(e) => errs.push(e),
                            }
                        }
                        if !cancel_flag.load(Ordering::SeqCst)
                            && matches!(
                                direction,
                                SpeedTestDirection::Upload | SpeedTestDirection::Both
                            )
                        {
                            match test_upload_via_http_proxy(
                                eph_http,
                                size_bytes,
                                speed_timeout,
                                &up_url,
                            )
                            .await
                            {
                                Ok(v) => up = Some(v),
                                Err(e) => errs.push(e),
                            }
                        }
                        if !errs.is_empty() {
                            node_error = Some(errs.join("; "));
                        }
                    }
                } else {
                    // Ephemeral per-node Xray (or fallback)
                    let (mut profile_opt, all_profiles) = {
                        let profiles = profiles_arc.lock().await;
                        (
                            profiles.iter().find(|p| p.id == profile_id).cloned(),
                            profiles.clone(),
                        )
                    };
                    if let Some(ref mut profile) = profile_opt {
                        profile.active_node_id = Some(nid.clone());
                        match pick_free_ports(3) {
                            Ok(ports) => {
                                let (m, h, a) = (ports[0], ports[1], ports[2]);
                                let mut eph_settings = settings_snapshot.clone();
                                eph_settings.proxy_mode = ProxyMode::ProxyOnly;
                                eph_settings.allow_lan = false;
                                eph_settings.auto_select = false;
                                eph_settings.mixed_port = m;
                                eph_settings.http_port = h;
                                eph_settings.clash_api_port = a;
                                match generate_xray_config(
                                    profile,
                                    &all_profiles,
                                    &eph_settings,
                                    &[],
                                    None,
                                    None,
                                    &[],
                                    None,
                                ) {
                                    Ok(cfg) => {
                                        match spawn_ephemeral_core(
                                            &app_data_dir,
                                            &eph_settings,
                                            cfg,
                                            "batch-xray",
                                        )
                                        .await
                                        {
                                            Ok((mut child, path)) => {
                                                let mut errs: Vec<String> = Vec::new();
                                                if matches!(
                                                    direction,
                                                    SpeedTestDirection::Download
                                                        | SpeedTestDirection::Both
                                                ) {
                                                    match test_speed_via_http_proxy(
                                                        h,
                                                        size_bytes,
                                                        speed_timeout,
                                                        &down_url,
                                                    )
                                                    .await
                                                    {
                                                        Ok(v) => down = Some(v),
                                                        Err(e) => errs.push(e),
                                                    }
                                                }
                                                if !cancel_flag.load(Ordering::SeqCst)
                                                    && matches!(
                                                        direction,
                                                        SpeedTestDirection::Upload
                                                            | SpeedTestDirection::Both
                                                    )
                                                {
                                                    match test_upload_via_http_proxy(
                                                        h,
                                                        size_bytes,
                                                        speed_timeout,
                                                        &up_url,
                                                    )
                                                    .await
                                                    {
                                                        Ok(v) => up = Some(v),
                                                        Err(e) => errs.push(e),
                                                    }
                                                }
                                                if !errs.is_empty() {
                                                    node_error = Some(errs.join("; "));
                                                }
                                                let _ = child.kill().await;
                                                let _ = child.wait().await;
                                                drop(path);
                                            }
                                            Err(e) => node_error = Some(e),
                                        }
                                    }
                                    Err(e) => node_error = Some(e),
                                }
                            }
                            _ => node_error = Some("Failed to allocate local port".to_string()),
                        }
                    } else {
                        node_error = Some("Profile not found".to_string());
                    }
                }

                {
                    let mut profiles = profiles_arc.lock().await;
                    if let Some(profile) = profiles.iter_mut().find(|p| p.id == profile_id) {
                        if let Some(n) = profile.nodes.iter_mut().find(|n| &n.id == nid) {
                            if down.is_some() {
                                n.speed_mbps = down;
                            }
                            if up.is_some() {
                                n.upload_mbps = up;
                            }
                            if node_error.is_some() {
                                n.last_error = node_error.clone();
                            } else if down.is_some() || up.is_some() {
                                n.last_error = None;
                            }
                        }
                        if idx % 10 == 9 || idx + 1 == total {
                            let _ = storage_arc.save_profiles(&profiles);
                        }
                    }
                }

                if let Some(ref err) = node_error {
                    let mut g = core_arc.lock().await;
                    push_log(
                        &mut g,
                        Some(&events_tx),
                        LogLevel::Warn,
                        "test",
                        format!("Speed test failed for {tag}: {err}"),
                    );
                }

                completed += 1;
                let next_node = targets.get(idx + 1).cloned();
                let _ = events_tx.send(LuminaEvent::SpeedProgress(SpeedTestProgress {
                    running: true,
                    profile_id: profile_id.clone(),
                    group_id: None,
                    completed,
                    total,
                    current_node_id: next_node,
                    last_node_id: Some(nid.clone()),
                    download_mbps: down,
                    upload_mbps: up,
                    last_error: node_error,
                }));
            }

            if let Some((mut child, path, _, _)) = shared_ephemeral {
                let _ = child.kill().await;
                let _ = child.wait().await;
                drop(path);
            }
            {
                let profiles = profiles_arc.lock().await;
                let _ = storage_arc.save_profiles(&profiles);
            }
            let _ = events_tx.send(LuminaEvent::SpeedProgress(SpeedTestProgress {
                running: false,
                profile_id,
                group_id: None,
                completed,
                total,
                current_node_id: None,
                last_node_id: None,
                download_mbps: None,
                upload_mbps: None,
                last_error: None,
            }));
        });

        Ok(())
    }

    /// Speed test over the servers of a group.
    pub async fn start_group_speed_test(
        self: &Arc<Self>,
        group_id: String,
        direction: SpeedTestDirection,
        size_mb: u32,
        limit: u32,
    ) -> Result<(), String> {
        if self
            .speed_test_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("A speed test is already running.".to_string());
        }
        let running_guard = AtomicFlagGuard(Arc::clone(&self.speed_test_running));

        let groups = self.groups.lock().await.clone();
        let profiles = self.profiles.lock().await.clone();
        let group = groups
            .iter()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Group not found.".to_string())?
            .clone();
        if group.auto.pick == GroupPick::Latency {
            return Err(
                "Speed test is disabled while recovery preference is Low latency.".to_string(),
            );
        }
        let servers = group_servers(&group, &profiles);
        let group_chain = group.chain.clone();
        let group_plans = build_group_plans(&groups, &profiles);
        let mut targets: Vec<(String, ProxyNode)> = servers
            .all
            .into_iter()
            .map(|(server_ref, node)| (server_ref.profile_id, node))
            .collect();
        if targets.is_empty() {
            return Err("This group has no servers to test.".into());
        }
        if group.auto.speed_test_random {
            use rand::seq::SliceRandom;
            targets.shuffle(&mut rand::thread_rng());
        }
        if limit > 0 && targets.len() > limit as usize {
            targets.truncate(limit as usize);
        }
        let total = targets.len();

        // One profile holding every server of the group, for the core.
        let synthetic = Profile {
            id: group.id.clone(),
            name: group.name.clone(),
            url: None,
            nodes: targets.iter().map(|(_, node)| node.clone()).collect(),
            active_node_id: None,
            subscription_info: None,
            last_updated: Utc::now().to_rfc3339(),
            auto_update_hours: 0,
        };

        let settings_snapshot = self.settings.lock().await.clone();
        let speed_timeout = u64::from(settings_snapshot.speed_test_timeout_secs);
        let down_url = settings_snapshot.speed_test_download_url.clone();
        let up_url = settings_snapshot.speed_test_upload_url.clone();

        self.speed_test_cancel.store(false, Ordering::SeqCst);

        {
            let mut groups = self.groups.lock().await.clone();
            if let Some(group) = groups.iter_mut().find(|g| g.id == group_id) {
                group.last_speed_test_at = Some(Utc::now().to_rfc3339());
            }
            let _ = self.store_groups(groups).await;
        }

        let cancel_flag = Arc::clone(&self.speed_test_cancel);
        let profiles_arc = Arc::clone(&self.profiles);
        let storage_arc = Arc::clone(&self.storage);
        let core_arc = self.default_core().await;
        let events_tx = self.events.clone();
        let app_data_dir = self.app_data_dir();
        let size_bytes = (size_mb.clamp(1, 50) as usize) * 1_000_000;
        let progress_group_id = group_id.clone();

        tokio::spawn(async move {
            let _running_guard = running_guard;
            let _ = events_tx.send(LuminaEvent::SpeedProgress(SpeedTestProgress {
                running: true,
                profile_id: progress_group_id.clone(),
                group_id: Some(progress_group_id.clone()),
                completed: 0,
                total,
                current_node_id: targets.first().map(|(_, node)| node.id.clone()),
                last_node_id: None,
                download_mbps: None,
                upload_mbps: None,
                last_error: None,
            }));

            // A core of its own with every server of the group.
            let mut shared_ephemeral: Option<(tokio::process::Child, EphemeralConfig, u16, u16)> =
                None;
            if settings_snapshot.core_type == CoreType::SingBox {
                if let Ok(ports) = pick_free_ports(3) {
                    let (m, h, a) = (ports[0], ports[1], ports[2]);
                    let mut eph_settings = settings_snapshot.clone();
                    eph_settings.proxy_mode = ProxyMode::ProxyOnly;
                    eph_settings.allow_lan = false;
                    eph_settings.mixed_port = m;
                    eph_settings.http_port = h;
                    eph_settings.clash_api_port = a;
                    apply_chain_to_settings(&mut eph_settings, &group_chain);
                    let cfg = generate_singbox_config(
                        &synthetic,
                        &profiles,
                        &eph_settings,
                        &[],
                        &group_plans,
                        Some(&progress_group_id),
                    );
                    if let Ok((child, path)) =
                        spawn_ephemeral_core(&app_data_dir, &eph_settings, cfg, "group").await
                    {
                        shared_ephemeral = Some((child, path, a, h));
                    }
                }
            }

            let mut completed = 0usize;
            for (idx, (profile_id, node)) in targets.iter().enumerate() {
                if cancel_flag.load(Ordering::SeqCst) {
                    break;
                }
                let tag = format!("node-{}", node.id);
                let mut down = None;
                let mut up = None;
                let mut node_error: Option<String> = None;

                if let Some((_, _, eph_clash, eph_http)) = shared_ephemeral {
                    if !is_singbox_supported(node) {
                        node_error = Some(SINGBOX_VLESS_ENC_ERR.to_string());
                    } else if let Err(raw) = switch_active_proxy(eph_clash, &tag).await {
                        node_error = Some(classify_error(&raw));
                    } else {
                        let (d, u, errs) = measure_speed(
                            eph_http,
                            size_bytes,
                            speed_timeout,
                            &direction,
                            &down_url,
                            &up_url,
                            &cancel_flag,
                        )
                        .await;
                        down = d;
                        up = u;
                        if !errs.is_empty() {
                            node_error = Some(errs.join("; "));
                        }
                    }
                } else {
                    // Xray: one core per server.
                    let mut single = synthetic.clone();
                    single.active_node_id = Some(node.id.clone());
                    let mut eph_settings = settings_snapshot.clone();
                    eph_settings.proxy_mode = ProxyMode::ProxyOnly;
                    eph_settings.allow_lan = false;
                    eph_settings.auto_select = false;
                    apply_chain_to_settings(&mut eph_settings, &group_chain);
                    match pick_free_ports(3) {
                        Ok(ports) => {
                            let (m, h, a) = (ports[0], ports[1], ports[2]);
                            eph_settings.mixed_port = m;
                            eph_settings.http_port = h;
                            eph_settings.clash_api_port = a;
                            match generate_xray_config(
                                &single,
                                &profiles,
                                &eph_settings,
                                &[],
                                None,
                                None,
                                &group_plans,
                                Some(&progress_group_id),
                            ) {
                                Ok(cfg) => match spawn_ephemeral_core(
                                    &app_data_dir,
                                    &eph_settings,
                                    cfg,
                                    "group-xray",
                                )
                                .await
                                {
                                    Ok((mut child, path)) => {
                                        let (d, u, errs) = measure_speed(
                                            h,
                                            size_bytes,
                                            speed_timeout,
                                            &direction,
                                            &down_url,
                                            &up_url,
                                            &cancel_flag,
                                        )
                                        .await;
                                        down = d;
                                        up = u;
                                        if !errs.is_empty() {
                                            node_error = Some(errs.join("; "));
                                        }
                                        let _ = child.kill().await;
                                        let _ = child.wait().await;
                                        drop(path);
                                    }
                                    Err(e) => node_error = Some(e),
                                },
                                Err(e) => node_error = Some(e),
                            }
                        }
                        _ => node_error = Some("Failed to allocate local port".to_string()),
                    }
                }

                {
                    let mut profiles = profiles_arc.lock().await;
                    if let Some(profile) = profiles.iter_mut().find(|p| p.id == *profile_id) {
                        if let Some(n) = profile.nodes.iter_mut().find(|n| n.id == node.id) {
                            if down.is_some() {
                                n.speed_mbps = down;
                            }
                            if up.is_some() {
                                n.upload_mbps = up;
                            }
                            if node_error.is_some() {
                                n.last_error = node_error.clone();
                            } else if down.is_some() || up.is_some() {
                                n.last_error = None;
                            }
                        }
                    }
                    if idx % 10 == 9 || idx + 1 == total {
                        let _ = storage_arc.save_profiles(&profiles);
                    }
                }

                if let Some(ref err) = node_error {
                    let mut g = core_arc.lock().await;
                    push_log(
                        &mut g,
                        Some(&events_tx),
                        LogLevel::Warn,
                        "test",
                        format!("Speed test failed for {tag}: {err}"),
                    );
                }

                completed += 1;
                let next_node = targets.get(idx + 1).map(|(_, node)| node.id.clone());
                let _ = events_tx.send(LuminaEvent::SpeedProgress(SpeedTestProgress {
                    running: true,
                    profile_id: progress_group_id.clone(),
                    group_id: Some(progress_group_id.clone()),
                    completed,
                    total,
                    current_node_id: next_node,
                    last_node_id: Some(node.id.clone()),
                    download_mbps: down,
                    upload_mbps: up,
                    last_error: node_error,
                }));
            }

            if let Some((mut child, path, _, _)) = shared_ephemeral {
                let _ = child.kill().await;
                let _ = child.wait().await;
                drop(path);
            }
            {
                let profiles = profiles_arc.lock().await;
                let _ = storage_arc.save_profiles(&profiles);
            }
            let _ = events_tx.send(LuminaEvent::SpeedProgress(SpeedTestProgress {
                running: false,
                profile_id: progress_group_id.clone(),
                group_id: Some(progress_group_id.clone()),
                completed,
                total,
                current_node_id: None,
                last_node_id: None,
                download_mbps: None,
                upload_mbps: None,
                last_error: None,
            }));
        });

        Ok(())
    }

    pub fn cancel_speed_test(&self) {
        self.speed_test_cancel.store(true, Ordering::SeqCst);
    }

    /// The server the automatic selection is carrying the traffic with.
    pub async fn get_active_auto_node(&self) -> Result<Option<ActiveAutoNode>, String> {
        let (
            is_connected,
            clash_port,
            clash_secret,
            active_profile_id,
            active_node_id,
            active_core,
            balancer_tag,
        ) = {
            let core = self.default_core().await;
            let guard = core.lock().await;
            // Only the balancer tag is needed after releasing this lock.
            // A configuration may contain thousands of complete outbounds.
            let wanted = guard
                .connection
                .active_group_id
                .as_deref()
                .map(|id| format!("bal-{id}"))
                .unwrap_or_else(|| "bal-auto".into());
            let balancer_tag = guard
                .applied_config()
                .and_then(|config| config["routing"]["balancers"].as_array())
                .and_then(|items| {
                    items
                        .iter()
                        .filter_map(|item| item["tag"].as_str())
                        .find(|tag| *tag == wanted)
                })
                .map(str::to_owned);
            (
                guard.connection.status == ConnectionStatus::Connected,
                guard.clash_api_port,
                guard.clash_secret.clone(),
                guard.connection.active_profile_id.clone(),
                guard.connection.active_node_id.clone(),
                guard.active_core.clone(),
                balancer_tag,
            )
        };
        if !is_connected {
            return Ok(None);
        }

        match active_core {
            CoreType::SingBox | CoreType::Mihomo | CoreType::Concord => {
                let Some(secret) = clash_secret else {
                    return Ok(None);
                };
                let controller = crate::health::Control::new(clash_port, secret);
                let Some(mut now_tag) = controller.current("proxy").await else {
                    return Ok(None);
                };
                if now_tag == "auto" || now_tag.starts_with("group-") {
                    let Some(member) = controller.current(&now_tag).await else {
                        return Ok(None);
                    };
                    now_tag = member;
                }
                let node_id = now_tag
                    .strip_prefix("node-")
                    .unwrap_or(&now_tag)
                    .to_string();
                let profiles = self.profiles.lock().await;
                Ok(resolve_auto_node(
                    &profiles,
                    active_profile_id.as_deref(),
                    &node_id,
                ))
            }
            CoreType::Xray | CoreType::PattCore => {
                if let Some(tag) = balancer_tag {
                    let controller = crate::health::Control::new_xray(clash_port);
                    let Some(now_tag) = controller.current(&tag).await else {
                        return Ok(None);
                    };
                    let profiles = self.profiles.lock().await;
                    return Ok(resolve_auto_node_by_tag(
                        &profiles,
                        active_profile_id.as_deref(),
                        &now_tag,
                    ));
                }
                if let Some(nid) = active_node_id.as_deref() {
                    let profiles = self.profiles.lock().await;
                    return Ok(resolve_auto_node(
                        &profiles,
                        active_profile_id.as_deref(),
                        nid,
                    ));
                }
                if let Some(pid) = active_profile_id.as_deref() {
                    let settings = self.settings.lock().await.clone();
                    if settings.auto_select {
                        let profiles = self.profiles.lock().await;
                        if let Some(profile) = profiles.iter().find(|p| p.id == pid) {
                            let supported: Vec<ProxyNode> = profile
                                .nodes
                                .iter()
                                .filter(|n| crate::xray_config::is_xray_supported(n))
                                .cloned()
                                .collect();
                            if let Some(first) =
                                crate::config_gen::select_auto_candidates(&supported, &settings)
                                    .into_iter()
                                    .next()
                            {
                                return Ok(Some(ActiveAutoNode {
                                    name: first.name.clone(),
                                    node_id: first.id.clone(),
                                    profile_id: Some(profile.id.clone()),
                                    latency_ms: first.latency_ms,
                                }));
                            }
                        }
                    }
                }
                Ok(None)
            }
            CoreType::Leaf => {
                if let Some(nid) = active_node_id.as_deref() {
                    let profiles = self.profiles.lock().await;
                    return Ok(resolve_auto_node(
                        &profiles,
                        active_profile_id.as_deref(),
                        nid,
                    ));
                }
                Ok(None)
            }
        }
    }

    /// Brings every setup that is up.
    pub async fn connect(&self) -> Result<(), String> {
        let setups = self.setup_list().await;
        let default = self.default_setup().await;
        let mut last_error = None;
        let mut connected_any = false;
        for setup in setups {
            if !setup.enabled {
                continue;
            }
            // The default setup comes first: it is the one the whole
            // interface is about.
            let first = default.as_ref().map(|d| d.id == setup.id).unwrap_or(false);
            if !first && !self.is_setup_connected(&setup.id).await {
                // A setup the user did not start stays down.
                continue;
            }
            match self.connect_setup(&setup.id).await {
                Ok(()) => connected_any = true,
                Err(err) => {
                    if first && last_error.is_none() {
                        last_error = Some(err);
                    }
                }
            }
        }
        if connected_any {
            return Ok(());
        }
        match last_error {
            Some(err) => Err(err),
            None => Err("No setup is enabled.".to_string()),
        }
    }

    async fn is_setup_connected(&self, setup_id: &str) -> bool {
        self.connected_setups.lock().await.contains(setup_id)
    }

    /// Brings one setup up. It runs its own core, on its own ports, with its
    /// own rules and its own chain.
    pub async fn get_graph(&self) -> RoutingGraph {
        self.graph.lock().await.clone()
    }

    pub async fn get_editor_graph(&self) -> RoutingGraph {
        if let Some(draft) = self.storage.load_graph_draft() {
            draft
        } else {
            self.get_graph().await
        }
    }

    pub async fn save_graph(
        &self,
        mut graph: RoutingGraph,
        apply: bool,
    ) -> Result<GraphSaveResult, String> {
        let _save = self.graph_save_lock.lock().await;
        normalize_graph_ports(&mut graph);
        let previous_graph = self.get_graph().await;
        let setups = self.setups.lock().await.clone();
        let original_setups = setups.clone();
        let previously_connected = self.connected_setups.lock().await.clone();
        let profiles = self.profiles.lock().await.clone();
        let mut groups = self.groups.lock().await.clone();
        let original_groups = groups.clone();
        let settings = self.settings.lock().await.clone();

        // Default setup lives exclusively on the Home page, never on the Setups canvas.
        let default_setup_ids: HashSet<String> = setups
            .iter()
            .filter(|s| s.default)
            .map(|s| s.id.clone())
            .collect();
        let removed_default_nodes: HashSet<String> = graph
            .nodes
            .iter()
            .filter(|n| matches!(&n.data, GraphNodeData::Setup { setup_id, .. } if default_setup_ids.contains(setup_id)))
            .map(|n| n.id.clone())
            .collect();
        if !removed_default_nodes.is_empty() {
            graph
                .nodes
                .retain(|n| !removed_default_nodes.contains(&n.id));
            graph.edges.retain(|e| {
                !removed_default_nodes.contains(&e.source)
                    && !removed_default_nodes.contains(&e.target)
            });
        }

        let mut group_changed = false;
        let mut graph_changed_group_ids = HashSet::new();
        for node in &graph.nodes {
            let GraphNodeData::Group {
                group_id: Some(group_id),
                ..
            } = &node.data
            else {
                continue;
            };
            let had_members = previous_graph
                .edges
                .iter()
                .any(|edge| edge.kind == GraphEdgeKind::Member && edge.target == node.id);
            let has_members = graph
                .edges
                .iter()
                .any(|edge| edge.kind == GraphEdgeKind::Member && edge.target == node.id);
            if had_members && !has_members {
                if let Some(group) = groups.iter_mut().find(|group| group.id == *group_id) {
                    group.profile_ids.clear();
                    group_changed = true;
                    graph_changed_group_ids.insert(group_id.clone());
                }
            }
        }

        let mut diagnostics = validate_graph(&graph, &setups, &profiles, &groups, &settings);
        if apply {
            let connected = self.connected_setups.lock().await;
            for node in &graph.nodes {
                if matches!(&node.data, GraphNodeData::Setup { setup_id, .. } if connected.contains(setup_id))
                    && !graph
                        .edges
                        .iter()
                        .any(|edge| edge.kind == GraphEdgeKind::Traffic && edge.source == node.id)
                {
                    diagnostics.push(crate::graph::GraphDiagnostic {
                        severity: "error".into(),
                        node_id: Some(node.id.clone()),
                        edge_id: None,
                        message: "A running Input Endpoint needs an explicit traffic path.".into(),
                    });
                }
            }
        }
        if diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == "error")
        {
            self.storage.save_graph_draft(&graph)?;
            return Ok(GraphSaveResult { graph, diagnostics });
        }

        if apply {
            let former_nodes = previous_graph
                .nodes
                .iter()
                .map(|node| (&node.id, &node.data));
            let next_nodes = graph.nodes.iter().map(|node| (&node.id, &node.data));
            let layout_only = previous_graph.nodes.len() == graph.nodes.len()
                && former_nodes
                    .zip(next_nodes)
                    .all(|((old_id, old), (id, next))| {
                        old_id == id
                            && serde_json::to_value(old).ok() == serde_json::to_value(next).ok()
                    })
                && serde_json::to_value(&previous_graph.edges).ok()
                    == serde_json::to_value(&graph.edges).ok();
            if layout_only {
                self.storage.save_graph(&graph)?;
                self.storage.clear_graph_draft()?;
                *self.graph.lock().await = graph.clone();
                return Ok(GraphSaveResult { graph, diagnostics });
            }
        }

        // Sync directly wired Subscription -> Group (members) edges back to ProxyGroup.profile_ids
        for node in &graph.nodes {
            if let GraphNodeData::Group {
                group_id: Some(gid),
                name,
                group_kind,
                ..
            } = &node.data
            {
                if let Some(bg) = groups.iter_mut().find(|g| &g.id == gid) {
                    let mut wired_profiles: Vec<String> = Vec::new();
                    for edge in graph
                        .edges
                        .iter()
                        .filter(|e| e.kind == GraphEdgeKind::Member && e.target == node.id)
                    {
                        if let Some(src) = graph.nodes.iter().find(|n| n.id == edge.source) {
                            if let GraphNodeData::Subscription { profile_id, .. } = &src.data {
                                if profiles.iter().any(|p| &p.id == profile_id)
                                    && !wired_profiles.contains(profile_id)
                                {
                                    wired_profiles.push(profile_id.clone());
                                }
                            }
                        }
                    }
                    if !wired_profiles.is_empty() && bg.profile_ids != wired_profiles {
                        bg.profile_ids = wired_profiles;
                        group_changed = true;
                        graph_changed_group_ids.insert(gid.clone());
                    }
                    if &bg.name != name && !name.trim().is_empty() {
                        bg.name = name.clone();
                        group_changed = true;
                        graph_changed_group_ids.insert(gid.clone());
                    }
                    if &bg.kind != group_kind {
                        let leaving_select =
                            bg.kind == GroupKind::Select && *group_kind != GroupKind::Select;
                        bg.kind = group_kind.clone();
                        if leaving_select {
                            bg.manual_override = false;
                            bg.active_fingerprint = None;
                        }
                        group_changed = true;
                        graph_changed_group_ids.insert(gid.clone());
                    }
                }
            }
        }
        // Check every wired Setup with the draft membership before
        // persisting changes or stopping any process.
        for setup in setups.iter().filter(|setup| !setup.default) {
            let active_group = groups
                .iter()
                .find(|group| Some(&group.id) == setup.group_id.as_ref());
            let effective = effective_settings(&settings, setup, active_group, false);
            let compiled = match effective.core_type {
                CoreType::SingBox => {
                    compile_graph_to_singbox(&graph, setup, &profiles, &groups, &effective)
                }
                CoreType::Xray | CoreType::PattCore => {
                    compile_graph_to_xray(&graph, setup, &profiles, &groups, &effective)
                }
                CoreType::Leaf => {
                    compile_graph_to_leaf(&graph, setup, &profiles, &groups, &effective)
                }
                CoreType::Mihomo | CoreType::Concord => {
                    compile_graph_to_mihomo(&graph, setup, &profiles, &groups, &effective)
                }
            };
            if let Err(message) = compiled {
                let node_id = graph.nodes.iter().find_map(|node| {
                    matches!(&node.data, GraphNodeData::Setup { setup_id, .. } if setup_id == &setup.id)
                        .then(|| node.id.clone())
                });
                diagnostics.push(crate::graph::GraphDiagnostic {
                    severity: "error".into(),
                    node_id,
                    edge_id: None,
                    message,
                });
            }
        }
        if diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == "error")
        {
            self.storage.save_graph_draft(&graph)?;
            return Ok(GraphSaveResult { graph, diagnostics });
        }

        if group_changed {
            let mut guard = self.groups.lock().await;
            let mut merged = guard.clone();
            for group in &mut merged {
                if let Some(updated) = groups.iter().find(|updated| updated.id == group.id) {
                    let leaving_select =
                        group.kind == GroupKind::Select && updated.kind != GroupKind::Select;
                    group.profile_ids.clone_from(&updated.profile_ids);
                    group.name.clone_from(&updated.name);
                    group.kind.clone_from(&updated.kind);
                    if leaving_select {
                        group.manual_override = false;
                        group.active_fingerprint = None;
                    }
                }
            }
            self.storage.save_groups(&merged)?;
            *guard = merged;
        }

        // Delete any orphaned managed groups that are no longer present on the canvas
        // (unless still referenced by the default setup or by another group's hop chain).
        let mut referenced_group_ids: HashSet<String> = graph
            .nodes
            .iter()
            .filter_map(|n| match &n.data {
                GraphNodeData::Group {
                    group_id: Some(gid),
                    ..
                } => Some(gid.clone()),
                _ => None,
            })
            .collect();
        let default_group_id = setups
            .iter()
            .find(|s| s.default)
            .and_then(|s| s.group_id.clone());
        if let Some(ref dgid) = default_group_id {
            referenced_group_ids.insert(dgid.clone());
        }
        for g in &groups {
            if referenced_group_ids.contains(&g.id) {
                for hop in [
                    g.chain.extra_security_profile_id.as_deref(),
                    g.chain.unblocker_profile_id.as_deref(),
                ]
                .into_iter()
                .flatten()
                {
                    if let Some(gid) = hop.strip_prefix("group:") {
                        referenced_group_ids.insert(gid.to_string());
                    }
                }
            }
        }
        let orphan_group_ids: Vec<String> = groups
            .iter()
            .filter(|g| !referenced_group_ids.contains(&g.id))
            .map(|g| g.id.clone())
            .collect();
        if !apply {
            for orphan_gid in orphan_group_ids {
                let _ = self.delete_group(orphan_gid).await;
            }
        }

        // Sync Input (Setup) node IP, ports, and name back to setups.json when valid,
        // and delete any orphaned setups that are no longer present on the canvas.
        let referenced_setup_ids: HashSet<String> = graph
            .nodes
            .iter()
            .filter_map(|n| match &n.data {
                GraphNodeData::Setup { setup_id, .. } => Some(setup_id.clone()),
                _ => None,
            })
            .collect();

        let mut setups = setups;
        let orphan_ids: Vec<String> = setups
            .iter()
            .filter(|s| !s.default && !referenced_setup_ids.contains(&s.id))
            .map(|s| s.id.clone())
            .collect();
        if !apply {
            for orphan_id in orphan_ids {
                let _ = self.delete_setup(orphan_id).await;
            }
            setups = self.setups.lock().await.clone();
        }

        let has_errors = diagnostics.iter().any(|d| d.severity == "error");
        let mut graph_changed_setup_ids = HashSet::new();
        if !has_errors {
            let mut setup_changed = false;
            for node in &graph.nodes {
                if let GraphNodeData::Setup {
                    setup_id,
                    label,
                    listen_host,
                    mixed_port,
                    http_port,
                } = &node.data
                {
                    if let Some(s) = setups.iter_mut().find(|s| &s.id == setup_id) {
                        if let Some(lbl) = label {
                            let trimmed = lbl.trim();
                            if !trimmed.is_empty() && s.name != trimmed {
                                s.name = trimmed.to_string();
                                setup_changed = true;
                                graph_changed_setup_ids.insert(setup_id.clone());
                            }
                        }
                        if let Some(host) = listen_host {
                            let trimmed = host.trim();
                            if !trimmed.is_empty() && s.listen_host != trimmed {
                                s.listen_host = trimmed.to_string();
                                setup_changed = true;
                                graph_changed_setup_ids.insert(setup_id.clone());
                            }
                        }
                        if let Some(port) =
                            (*mixed_port).filter(|p| *p > 0).or((*http_port).filter(|p| *p > 0))
                        {
                            if s.mixed_port != port || s.http_port != port {
                                s.mixed_port = port;
                                s.http_port = port;
                                setup_changed = true;
                                graph_changed_setup_ids.insert(setup_id.clone());
                            }
                        }
                    }
                }
            }
            if setup_changed {
                let mut guard = self.setups.lock().await;
                *guard = setups.clone();
                drop(guard);
                self.storage.save_setups(&setups)?;
                let _ = self.persist_state().await;
            }
        }

        self.storage.save_graph(&graph)?;
        self.storage.clear_graph_draft()?;
        {
            let mut guard = self.graph.lock().await;
            *guard = graph.clone();
        }

        if apply {
            let mut disconnected_by_apply = HashSet::new();
            for node in &previous_graph.nodes {
                if let GraphNodeData::Setup { setup_id, .. } = &node.data {
                    if !referenced_setup_ids.contains(setup_id)
                        && self.is_setup_connected(setup_id).await
                    {
                        self.disconnect_setup(setup_id).await?;
                        disconnected_by_apply.insert(setup_id.clone());
                    }
                }
            }
            let mut to_reconnect = Vec::new();
            for setup in &setups {
                let has_error = diagnostics.iter().any(|d| d.severity == "error");
                if has_error {
                    continue;
                }
                let is_wired = graph.nodes.iter().any(|n| {
                    matches!(&n.data, GraphNodeData::Setup { setup_id, .. } if setup_id == &setup.id)
                        && graph.edges.iter().any(|e| {
                            e.kind == GraphEdgeKind::Traffic && e.source == n.id
                        })
                });
                if is_wired {
                    to_reconnect.push(setup.id.clone());
                }
            }
            let mut diagnostics = diagnostics;
            for id in to_reconnect {
                if self.is_setup_connected(&id).await {
                    if let Err(error) = self.connect_setup(&id).await {
                        let node_id = graph.nodes.iter().find_map(|node| {
                            matches!(&node.data, GraphNodeData::Setup { setup_id, .. } if setup_id == &id)
                                .then(|| node.id.clone())
                        });
                        diagnostics.push(crate::graph::GraphDiagnostic {
                            severity: "error".into(),
                            node_id,
                            edge_id: None,
                            message: format!("Setup could not apply the saved graph. {error}"),
                        });
                        let mut rollback_errors = Vec::new();
                        if let Err(error) = self.storage.save_graph(&previous_graph) {
                            rollback_errors
                                .push(format!("could not save the previous graph: {error}"));
                        }
                        if let Err(error) = self.storage.clear_graph_draft() {
                            rollback_errors
                                .push(format!("could not clear the rejected graph draft: {error}"));
                        }
                        *self.graph.lock().await = previous_graph.clone();

                        if !graph_changed_group_ids.is_empty() {
                            let mut current = self.groups.lock().await;
                            for id in &graph_changed_group_ids {
                                let (Some(group), Some(original)) = (
                                    current.iter_mut().find(|group| &group.id == id),
                                    original_groups.iter().find(|group| &group.id == id),
                                ) else {
                                    continue;
                                };
                                group.profile_ids.clone_from(&original.profile_ids);
                                group.name.clone_from(&original.name);
                                group.kind.clone_from(&original.kind);
                            }
                            if let Err(error) = self.storage.save_groups(&current) {
                                rollback_errors
                                    .push(format!("could not save the previous Groups: {error}"));
                            }
                        }

                        if !graph_changed_setup_ids.is_empty() {
                            let mut current = self.setups.lock().await;
                            for id in &graph_changed_setup_ids {
                                let (Some(setup), Some(original)) = (
                                    current.iter_mut().find(|setup| &setup.id == id),
                                    original_setups.iter().find(|setup| &setup.id == id),
                                ) else {
                                    continue;
                                };
                                setup.name.clone_from(&original.name);
                                setup.listen_host.clone_from(&original.listen_host);
                                setup.mixed_port = original.mixed_port;
                                setup.http_port = original.http_port;
                            }
                            if let Err(error) = self.storage.save_setups(&current) {
                                rollback_errors.push(format!(
                                    "could not save the previous Setup endpoints: {error}"
                                ));
                            }
                        }

                        if let Err(error) = self.persist_state().await {
                            rollback_errors.push(format!(
                                "could not save the previous runtime state: {error}"
                            ));
                        }
                        let still_connected = self.connected_setups.lock().await.clone();
                        for previous_id in &previously_connected {
                            let should_restore = still_connected.contains(previous_id)
                                || disconnected_by_apply.contains(previous_id);
                            if should_restore && self.setup_by_id(previous_id).await.is_some() {
                                if let Err(rollback_error) = self.connect_setup(previous_id).await {
                                    rollback_errors.push(format!(
                                        "Setup '{previous_id}' could not restore its previous traffic path: {rollback_error}"
                                    ));
                                }
                            }
                        }
                        if !rollback_errors.is_empty() {
                            diagnostics.push(crate::graph::GraphDiagnostic {
                                severity: "error".into(),
                                node_id: None,
                                edge_id: None,
                                message: format!(
                                    "Graph rollback was incomplete: {}",
                                    rollback_errors.join("; ")
                                ),
                            });
                        }
                        return Ok(GraphSaveResult {
                            graph: previous_graph,
                            diagnostics,
                        });
                    }
                }
            }
            return Ok(GraphSaveResult { graph, diagnostics });
        }

        Ok(GraphSaveResult { graph, diagnostics })
    }

    pub async fn reset_graph(&self) -> Result<GraphSaveResult, String> {
        let setups = self.setups.lock().await.clone();
        let groups = self.groups.lock().await.clone();
        let profiles = self.profiles.lock().await.clone();
        let settings = self.settings.lock().await.clone();
        let graph = seed_graph_from_legacy(&setups, &groups, &profiles, &settings);
        self.save_graph(graph, false).await
    }

    pub async fn connect_setup(&self, setup_id: &str) -> Result<(), String> {
        let edit = self.config_change.lock().await;
        self.connect_setup_locked(setup_id, &edit).await
    }

    async fn connect_setup_locked(
        &self,
        setup_id: &str,
        _edit: &tokio::sync::MutexGuard<'_, ()>,
    ) -> Result<(), String> {
        let setup = self
            .setup_by_id(setup_id)
            .await
            .ok_or_else(|| "Setup not found.".to_string())?;

        let settings = self.settings.lock().await.clone();
        self.apply_setup(&setup, &settings, None).await
    }

    async fn apply_setup(
        &self,
        setup: &Setup,
        base_settings: &AppSettings,
        manual_node: Option<&str>,
    ) -> Result<(), String> {
        let setup_id = setup.id.as_str();
        let group_id = setup.group_id.clone();
        let profile_id = setup.profile_id.clone();

        let mut all_profiles = self.profiles.lock().await.clone();
        if let Some(node_id) = manual_node {
            let profile = all_profiles
                .iter_mut()
                .find(|p| Some(&p.id) == profile_id.as_ref())
                .ok_or("Profile not found")?;
            profile.active_node_id = Some(node_id.to_string());
        }

        let groups = self.groups.lock().await.clone();
        let plans = build_group_plans(&groups, &all_profiles);
        let active_group = groups.iter().find(|g| Some(&g.id) == group_id.as_ref());
        let active_plan =
            active_group.and_then(|group| plans.iter().find(|plan| plan.id == group.id).cloned());

        let settings = effective_settings(base_settings, setup, active_group, setup.default);
        let graph = self.graph.lock().await.clone();

        let graph_compiled = match settings.core_type {
            CoreType::SingBox => {
                compile_graph_to_singbox(&graph, setup, &all_profiles, &groups, &settings)?
            }
            CoreType::Xray | CoreType::PattCore => {
                compile_graph_to_xray(&graph, setup, &all_profiles, &groups, &settings)?
            }
            CoreType::Leaf => {
                compile_graph_to_leaf(&graph, setup, &all_profiles, &groups, &settings)?
            }
            CoreType::Mihomo | CoreType::Concord => {
                compile_graph_to_mihomo(&graph, setup, &all_profiles, &groups, &settings)?
            }
        };

        if graph_compiled.is_none() {
            if group_id.is_some() && active_plan.is_none() {
                return Err("The configured Group is disabled, missing, or empty.".into());
            }
            if !setup.default && graph.nodes.iter().any(|node| {
                matches!(&node.data, GraphNodeData::Setup { setup_id: id, .. } if id == setup_id)
            }) {
                return Err("Connect this Input Endpoint to a traffic path before starting it.".into());
            }
        }

        let (config, configured_nodes, resolved_profile_id, node_id, node_name) =
            if let Some((cfg, nodes)) = graph_compiled {
                let group_node = match (active_group, &active_plan) {
                    (Some(group), Some(plan)) => group_primary_node(&plan.members, group),
                    _ => None,
                };
                let (nid, nname) = if let Some(gn) = group_node {
                    (Some(gn.id), Some(gn.name))
                } else {
                    (None, Some(setup.name.clone()))
                };
                (cfg, nodes, profile_id.unwrap_or_default(), nid, nname)
            } else {
                let profile = match profile_id.as_ref() {
                    Some(id) => all_profiles.iter().find(|p| &p.id == id),
                    None => all_profiles.first(),
                }
                .ok_or_else(|| {
                    "No subscription selected. Add or select a profile first.".to_string()
                })?;

                if profile.nodes.is_empty() && active_plan.is_none() {
                    return Err("The subscription of this setup has no proxy nodes.".to_string());
                }

                // The server a group points at: the picked one, the fastest, or the first.
                let group_node = match (active_group, &active_plan) {
                    (Some(group), Some(plan)) => group_primary_node(&plan.members, group),
                    _ => None,
                };

                let (node_id, node_name) = match &active_plan {
                    Some(plan) => (
                        group_node.as_ref().map(|n| n.id.clone()),
                        group_node
                            .as_ref()
                            .map(|n| n.name.clone())
                            .or_else(|| Some(plan.name.clone())),
                    ),
                    None => {
                        if settings.auto_select {
                            (None, Some("Auto (Best)".to_string()))
                        } else {
                            let active_node = profile
                                .active_node_id
                                .as_ref()
                                .and_then(|id| profile.nodes.iter().find(|n| &n.id == id))
                                .or_else(|| profile.nodes.first());
                            (
                                active_node.map(|n| n.id.clone()),
                                active_node.map(|n| n.name.clone()),
                            )
                        }
                    }
                };

                let rules = setup.rules.clone();
                let xray_group = active_group.map(|group| XrayGroupPlan {
                    id: group.id.clone(),
                    kind: group.kind.clone(),
                    members: group_servers(group, &all_profiles)
                        .all
                        .into_iter()
                        .map(|(_, node)| node)
                        .collect(),
                    active_node: group_node.clone(),
                });
                let config = match settings.core_type {
                    CoreType::SingBox => generate_singbox_config(
                        profile,
                        &all_profiles,
                        &settings,
                        &rules,
                        &plans,
                        group_id.as_deref(),
                    ),
                    CoreType::Xray | CoreType::PattCore => generate_xray_config(
                        profile,
                        &all_profiles,
                        &settings,
                        &rules,
                        group_node.as_ref(),
                        xray_group.as_ref(),
                        &plans,
                        group_id.as_deref(),
                    )?,
                    CoreType::Leaf => generate_leaf_config(
                        profile,
                        &all_profiles,
                        &settings,
                        &rules,
                        group_node.as_ref(),
                        xray_group.as_ref(),
                        &plans,
                        group_id.as_deref(),
                    )?,
                    CoreType::Mihomo | CoreType::Concord => generate_mihomo_config(
                        profile,
                        &all_profiles,
                        &settings,
                        &rules,
                        xray_group.as_ref(),
                        &plans,
                        group_id.as_deref(),
                    ),
                };

                let mut configured_nodes: HashSet<String> =
                    profile.nodes.iter().map(|node| node.id.clone()).collect();
                for plan in &plans {
                    configured_nodes.extend(plan.members.iter().map(|node| node.id.clone()));
                }
                (
                    config,
                    configured_nodes,
                    profile.id.clone(),
                    node_id,
                    node_name,
                )
            };

        if settings.core_type == CoreType::SingBox && setup.default {
            let expected = match settings.chain_status {
                ChainStatus::Unblocker => Some("unblocker-out"),
                ChainStatus::ExtraSecurity => Some("extra-security-out"),
                ChainStatus::None => None,
            };
            if let Some(tag) = expected {
                let exists = ["outbounds", "endpoints"].into_iter().any(|key| {
                    config[key]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|outbound| outbound["tag"] == tag)
                });
                if !exists {
                    return Err("The configured chain hop is unavailable.".into());
                }
            }
        }

        let core = self.core_for(setup_id).await;
        start_core(
            &core,
            &self.events,
            &self.app_data_dir(),
            &settings,
            config,
            resolved_profile_id,
            node_id,
            node_name,
            Some(setup_id.to_string()),
        )
        .await?;

        {
            let mut guard = core.lock().await;
            guard.configured_nodes = configured_nodes;
            guard.connection.active_group_id = group_id.clone();
            guard.connection.active_group_name = active_plan.as_ref().map(|p| p.name.clone());
            emit_status(&guard, &self.events);
        }

        // Only the setup the operating system points at takes over the
        // system proxy.
        if setup.default {
            // The proxy tools of the operating system are programs that block
            // until they are done, so they run outside the worker that also
            // serves the rest of the service.
            let http_port = setup.http_port;
            let mixed_port = setup.mixed_port;
            if settings.proxy_mode == ProxyMode::SystemProxy {
                let applied = self
                    .apply_owned_system_proxy("127.0.0.1", http_port, mixed_port)
                    .await;
                if let Err(err) = applied {
                    let mut guard = core.lock().await;
                    push_log(
                        &mut guard,
                        Some(&self.events),
                        LogLevel::Warn,
                        "system-proxy",
                        format!("Could not set OS system proxy automatically: {err}"),
                    );
                }
            } else {
                self.clear_owned_system_proxy(http_port).await;
            }
        }

        self.set_setup_connected(setup_id, true).await;
        Ok(())
    }

    /// Takes every setup down. This is what the user asked for, so the setups
    /// are forgotten: they stay down the next time the service starts.
    pub async fn disconnect(&self) -> Result<(), String> {
        let setups = self.setup_list().await;
        let mut last_error = None;
        for setup in setups {
            if let Err(err) = self.disconnect_setup(&setup.id).await {
                last_error = Some(err);
            }
        }
        match last_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Takes one setup down.
    pub async fn disconnect_setup(&self, setup_id: &str) -> Result<(), String> {
        let _edit = self.config_change.lock().await;
        let core = self.core_for(setup_id).await;
        let is_default = self
            .default_setup()
            .await
            .map(|s| s.id == setup_id)
            .unwrap_or(false);
        let clear_proxy =
            is_default && self.settings.lock().await.proxy_mode == ProxyMode::SystemProxy;
        let owner = match (clear_proxy, self.setup_by_id(setup_id).await) {
            (true, Some(setup)) => self.owned_proxy_owner(setup.http_port).await,
            _ => None,
        };
        let proxy_owner = owner.as_ref().map(|(host, port)| (host.as_str(), *port));
        let res = stop_core(&core, &self.events, proxy_owner).await;
        self.set_setup_connected(setup_id, false).await;
        res
    }

    /// Writes everything the interface can change to disk. The state is
    /// written as it changes, so a crash loses nothing; this is the last word
    /// before the app goes away.
    pub async fn persist_all(&self) -> Result<(), String> {
        let profiles = self.profiles.lock().await.clone();
        self.storage.save_profiles(&profiles)?;
        let settings = self.settings.lock().await.clone();
        self.storage.save_settings(&settings)?;
        let groups = self.groups.lock().await.clone();
        self.storage.save_groups(&groups)?;
        let setups = self.setups.lock().await.clone();
        self.storage.save_setups(&setups)?;
        let graph = self.graph.lock().await.clone();
        self.storage.save_graph(&graph)?;
        self.persist_state().await
    }

    /// Takes every core down and keeps the state. The setups that were up
    /// come back up the next time the service starts, with the same groups
    /// and the same servers: only a connection that was closed on purpose
    /// stays closed.
    pub async fn shutdown(&self) -> Result<(), String> {
        let _ = self.shutdown_tx.send(true);
        let mut last_error = None;
        let proxy_is_system = self.settings.lock().await.proxy_mode == ProxyMode::SystemProxy;
        for setup in self.setup_list().await {
            let core = self.core_for(&setup.id).await;
            let is_default = self
                .default_setup()
                .await
                .map(|s| s.id == setup.id)
                .unwrap_or(false);
            let owner = match (is_default && proxy_is_system, setup.http_port) {
                (true, port) => self.owned_proxy_owner(port).await,
                _ => None,
            };
            let proxy_owner = owner.as_ref().map(|(host, port)| (host.as_str(), *port));
            if let Err(err) = stop_core(&core, &self.events, proxy_owner).await {
                last_error = Some(err);
            }
        }
        // The state is written after the cores are down, and the setups that
        // were up are still remembered: the service brings them back.
        if let Err(err) = self.persist_all().await {
            last_error = Some(err);
        }
        match last_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    pub async fn save_settings(&self, mut settings: AppSettings) -> Result<AppSettings, String> {
        normalize_setup_ports(&mut settings.mixed_port, &mut settings.http_port);
        if let Some(p) = settings
            .custom_core_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            crate::core_manager::validate_custom_core_path(&CoreType::SingBox, p)?;
        }
        if let Some(p) = settings
            .custom_xray_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            crate::core_manager::validate_custom_core_path(&CoreType::Xray, p)?;
        }
        if let Some(p) = settings
            .custom_pattcore_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            crate::core_manager::validate_custom_core_path(&CoreType::PattCore, p)?;
        }
        if let Some(p) = settings
            .custom_leaf_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            crate::core_manager::validate_custom_core_path(&CoreType::Leaf, p)?;
        }
        if let Some(p) = settings
            .custom_mihomo_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            crate::core_manager::validate_custom_core_path(&CoreType::Mihomo, p)?;
        }
        if let Some(p) = settings
            .custom_concord_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            crate::core_manager::validate_custom_core_path(&CoreType::Concord, p)?;
        }
        let _edit = self.config_change.lock().await;
        let previous = self.settings.lock().await.clone();
        let auto_tuning_changed = previous.auto_select != settings.auto_select
            || ((previous.auto_select || settings.auto_select)
                && (previous.preferred_country != settings.preferred_country
                    || previous.max_active_servers != settings.max_active_servers
                    || previous.url_test_interval_secs != settings.url_test_interval_secs
                    || previous.url_test_tolerance_ms != settings.url_test_tolerance_ms
                    || previous.connection_test_url != settings.connection_test_url));
        let all = previous.allow_lan != settings.allow_lan
            || previous.proxy_listen_host != settings.proxy_listen_host
            || auto_tuning_changed;
        let mode_changed = previous.proxy_mode != settings.proxy_mode;
        let mut applied = Vec::new();
        let result = async {
            if all || mode_changed {
                for setup in self.setup_list().await {
                    if !all && !setup.default {
                        continue;
                    }
                    let core = self.core_for(&setup.id).await;
                    if core.lock().await.connection.status != ConnectionStatus::Connected {
                        continue;
                    }
                    if !all
                        && previous.proxy_mode != ProxyMode::Tun
                        && settings.proxy_mode != ProxyMode::Tun
                    {
                        if settings.proxy_mode == ProxyMode::SystemProxy {
                            self.apply_owned_system_proxy(
                                "127.0.0.1",
                                setup.http_port,
                                setup.mixed_port,
                            )
                            .await?;
                        } else {
                            self.clear_owned_system_proxy(setup.http_port).await;
                        }
                    } else {
                        self.apply_setup(&setup, &settings, None).await?;
                    }
                    applied.push(setup);
                }
            }
            self.storage.save_settings(&settings)
        }
        .await;
        if let Err(mut error) = result {
            for setup in applied {
                if let Err(rollback) = self.apply_setup(&setup, &previous, None).await {
                    error.push_str(&format!(" Could not restore {}: {rollback}", setup.name));
                }
            }
            return Err(error);
        }
        *self.settings.lock().await = settings.clone();
        Ok(settings)
    }

    /// The routing rules of a setup.
    pub async fn save_setup_rules(
        &self,
        setup_id: String,
        rules: Vec<RouteRule>,
    ) -> Result<Vec<RouteRule>, String> {
        let mut setups = self.setups.lock().await;
        let setup = setups
            .iter_mut()
            .find(|s| s.id == setup_id)
            .ok_or_else(|| "Setup not found.".to_string())?;
        setup.rules = rules.clone();
        let snapshot = setups.clone();
        drop(setups);
        self.storage.save_setups(&snapshot)?;
        Ok(rules)
    }

    pub async fn clear_logs(&self) -> Result<(), String> {
        let cores: Vec<SharedCore> = self.cores.lock().await.values().cloned().collect();
        for core in cores {
            let mut guard = core.lock().await;
            guard.logs.clear();
        }
        Ok(())
    }

    pub async fn get_core_info(&self) -> CoreInfo {
        let settings = self.settings.lock().await.clone();
        get_core_info_async(&self.app_data_dir(), &settings).await
    }

    pub async fn download_core(
        &self,
        core_type: Option<CoreType>,
        tag: Option<String>,
    ) -> Result<CoreInfo, String> {
        let settings = self.settings.lock().await.clone();
        let target = core_type.unwrap_or_else(|| settings.core_type.clone());
        let core = self.default_core().await;
        download_core_binary(
            &self.app_data_dir(),
            &settings,
            target,
            tag,
            &core,
            &self.events,
        )
        .await
    }
    /// The configuration a setup would run, as text.
    pub async fn export_setup_config(&self, setup_id: &str) -> Result<String, String> {
        let setup = self
            .setup_by_id(setup_id)
            .await
            .ok_or_else(|| "Setup not found.".to_string())?;
        let profiles = self.profiles.lock().await.clone();
        let base_settings = self.settings.lock().await.clone();
        let groups = self.groups.lock().await.clone();
        let active_group_id = setup.group_id.clone();
        let active_group = active_group_id
            .as_ref()
            .and_then(|gid| groups.iter().find(|g| &g.id == gid));
        let settings = effective_settings(&base_settings, &setup, active_group, setup.default);
        let graph = self.graph.lock().await.clone();
        let graph_compiled = match settings.core_type {
            CoreType::SingBox => {
                compile_graph_to_singbox(&graph, &setup, &profiles, &groups, &settings)?
            }
            CoreType::Xray | CoreType::PattCore => {
                compile_graph_to_xray(&graph, &setup, &profiles, &groups, &settings)?
            }
            CoreType::Leaf => {
                compile_graph_to_leaf(&graph, &setup, &profiles, &groups, &settings)?
            }
            CoreType::Mihomo | CoreType::Concord => {
                compile_graph_to_mihomo(&graph, &setup, &profiles, &groups, &settings)?
            }
        };
        if let Some((cfg, _)) = graph_compiled {
            return serde_json::to_string_pretty(&cfg)
                .map_err(|e| format!("Serialization failed: {e}"));
        }

        let profile = match setup.profile_id.as_ref() {
            Some(id) => profiles
                .iter()
                .find(|p| &p.id == id)
                .cloned()
                .ok_or_else(|| "The subscription of this setup was not found.".to_string())?,
            None => profiles
                .first()
                .cloned()
                .ok_or_else(|| "No subscription selected.".to_string())?,
        };
        let rules = setup.rules.clone();
        let plans = build_group_plans(&groups, &profiles);
        let group_node = active_group_id
            .as_ref()
            .and_then(|gid| groups.iter().find(|g| &g.id == gid))
            .and_then(|group| {
                plans
                    .iter()
                    .find(|plan| plan.id == group.id)
                    .and_then(|plan| group_primary_node(&plan.members, group))
            });
        let xray_group = active_group_id
            .as_ref()
            .and_then(|gid| groups.iter().find(|g| &g.id == gid))
            .map(|group| XrayGroupPlan {
                id: group.id.clone(),
                kind: group.kind.clone(),
                members: group_servers(group, &profiles)
                    .all
                    .into_iter()
                    .map(|(_, node)| node)
                    .collect(),
                active_node: group_node.clone(),
            });
        let cfg = match settings.core_type {
            CoreType::SingBox => generate_singbox_config(
                &profile,
                &profiles,
                &settings,
                &rules,
                &plans,
                active_group_id.as_deref(),
            ),
            CoreType::Xray | CoreType::PattCore => generate_xray_config(
                &profile,
                &profiles,
                &settings,
                &rules,
                group_node.as_ref(),
                xray_group.as_ref(),
                &plans,
                active_group_id.as_deref(),
            )?,
            CoreType::Leaf => generate_leaf_config(
                &profile,
                &profiles,
                &settings,
                &rules,
                group_node.as_ref(),
                xray_group.as_ref(),
                &plans,
                active_group_id.as_deref(),
            )?,
            CoreType::Mihomo | CoreType::Concord => generate_mihomo_config(
                &profile,
                &profiles,
                &settings,
                &rules,
                xray_group.as_ref(),
                &plans,
                active_group_id.as_deref(),
            ),
        };
        serde_json::to_string_pretty(&cfg).map_err(|e| format!("Serialization failed: {e}"))
    }

    pub async fn register_warp_account(&self) -> Result<WarpConfig, String> {
        let settings_snapshot = self.settings.lock().await.clone();
        let (bin, used_core) = find_core_binary(
            &self.app_data_dir(),
            &settings_snapshot,
            &settings_snapshot.core_type,
        )
        .map(|p| (p, settings_snapshot.core_type.clone()))
        .or_else(|| {
            [CoreType::SingBox, CoreType::Xray, CoreType::PattCore]
                .into_iter()
                .find_map(|c| {
                    find_core_binary(&self.app_data_dir(), &settings_snapshot, &c).map(|p| (p, c))
                })
        })
        .ok_or_else(|| {
            "No proxy core is installed. Download sing-box or xray first to generate WARP keys."
                .to_string()
        })?;
        let warp_cfg = register_warp(&bin, &used_core).await?;
        let mut guard = self.settings.lock().await;
        guard.warp_config = Some(warp_cfg.clone());
        self.storage.save_settings(&guard)?;
        Ok(warp_cfg)
    }

    /// The setups that run through a group.
    async fn setups_using_group(&self, group_id: &str) -> Vec<String> {
        let graph = self.graph.lock().await.clone();
        let graph_setups = setup_ids_using_group_in_graph(&graph, group_id);
        self.setups
            .lock()
            .await
            .iter()
            .filter(|s| {
                s.group_id.as_deref() == Some(group_id)
                    || (!s.default && graph_setups.contains(&s.id))
            })
            .map(|s| s.id.clone())
            .collect()
    }

    /// The setups whose active group uses `hop_group_id` as a chain hop.
    async fn setups_using_group_as_hop(&self, hop_group_id: &str) -> Vec<String> {
        let target = format!("group:{hop_group_id}");
        let groups = self.groups.lock().await.clone();
        let hop_users: HashSet<String> = groups
            .iter()
            .filter(|g| match g.chain.status {
                ChainStatus::Unblocker => {
                    g.chain.unblocker_mode == ChainMode::Profile
                        && g.chain.unblocker_profile_id.as_deref() == Some(target.as_str())
                }
                ChainStatus::ExtraSecurity => {
                    g.chain.extra_security_mode == ChainMode::Profile
                        && g.chain.extra_security_profile_id.as_deref() == Some(target.as_str())
                }
                ChainStatus::None => false,
            })
            .map(|g| g.id.clone())
            .collect();
        if hop_users.is_empty() {
            return Vec::new();
        }
        self.setups
            .lock()
            .await
            .iter()
            .filter(|s| {
                s.group_id
                    .as_ref()
                    .map(|gid| hop_users.contains(gid))
                    .unwrap_or(false)
            })
            .map(|s| s.id.clone())
            .collect()
    }

    async fn reconnect_connected_setups(
        &self,
        setup_ids: Vec<String>,
        edit: &tokio::sync::MutexGuard<'_, ()>,
    ) -> Vec<String> {
        let mut failures = Vec::new();
        for setup_id in setup_ids {
            let core = self.core_for(&setup_id).await;
            let connected = {
                let guard = core.lock().await;
                guard.connection.status == ConnectionStatus::Connected
            };
            if connected {
                if let Err(error) = self.connect_setup_locked(&setup_id, edit).await {
                    failures.push(format!("Setup {setup_id}: {error}"));
                }
            }
        }
        failures
    }

    /// The group the default setup runs through.
    async fn default_group_id(&self) -> Option<String> {
        self.default_setup().await.and_then(|s| s.group_id)
    }

    // ---------------------------------------------------------------- setups

    /// Creates a setup. It gets its own ports, so it can run next to the
    /// other ones.
    pub async fn create_setup(
        &self,
        name: String,
        mixed_port: Option<u16>,
        http_port: Option<u16>,
    ) -> Result<SetupView, String> {
        let _edit = self.config_change.lock().await;
        let base = self.settings.lock().await.clone();
        let setups = self.setup_list().await;
        let mut used: Vec<u16> = setups.iter().map(|s| s.mixed_port).collect();
        used.extend(setups.iter().map(|s| s.http_port));
        used.extend(setups.iter().map(|s| s.clash_api_port));

        let port = match mixed_port.or(http_port) {
            Some(port) if port > 0 => port,
            _ => free_port(&used)?,
        };
        if used.contains(&port) {
            return Err(format!(
                "Port {port} is already used by a proxy or core controller."
            ));
        }
        used.push(port);
        let clash = free_port(&used)?;

        let setup = Setup {
            id: Uuid::new_v4().to_string(),
            name: if name.trim().is_empty() {
                format!("Setup {}", setups.len() + 1)
            } else {
                name.trim().to_string()
            },
            mixed_port: port,
            http_port: port,
            clash_api_port: clash,
            listen_host: base.proxy_listen_host.clone(),
            profile_id: None,
            group_id: None,
            rules: Vec::new(),
            region_preset: base.region_preset,
            enabled: true,
            autostart: false,
            default: false,
        };

        let mut all = self.setups.lock().await;
        all.push(setup.clone());
        let snapshot = all.clone();
        drop(all);
        self.storage.save_setups(&snapshot)?;

        self.setup_view(&setup.id)
            .await
            .ok_or_else(|| "Setup not found.".to_string())
    }

    /// Saves a setup. The ports of two setups never share a number.
    pub async fn update_setup(&self, mut setup: Setup) -> Result<SetupView, String> {
        let _edit = self.config_change.lock().await;
        let setups = self.setups.lock().await;
        let Some(existing) = setups.iter().find(|s| s.id == setup.id).cloned() else {
            return Err("Setup not found.".to_string());
        };
        if setup.name.trim().is_empty() {
            setup.name = existing.name.clone();
        }
        setup.listen_host = setup.listen_host.trim().to_string();
        if !setup.listen_host.is_empty() && setup.listen_host.parse::<std::net::IpAddr>().is_err() {
            return Err("Enter a valid listener IP address.".into());
        }
        normalize_setup_ports(&mut setup.mixed_port, &mut setup.http_port);
        if setup.mixed_port == 0 {
            return Err("Choose a listener port between 1 and 65535.".into());
        }
        // The chain and the rules are taken as they come: the interface sends
        // the whole setup, so a chain that was turned off stays off.

        if setup.clash_api_port == setup.mixed_port {
            return Err(format!(
                "Port {} is reserved for core control.",
                setup.mixed_port
            ));
        }
        if setup.clash_api_port == 0 {
            return Err("Choose a controller port between 1 and 65535.".into());
        }
        for other in setups.iter().filter(|s| s.id != setup.id) {
            if other.clash_api_port == setup.mixed_port {
                return Err(format!(
                    "Port {} is reserved for core control.",
                    setup.mixed_port
                ));
            }
            if [other.mixed_port, other.http_port, other.clash_api_port]
                .contains(&setup.clash_api_port)
            {
                return Err(format!(
                    "Controller port {} is already used by '{}'.",
                    setup.clash_api_port, other.name
                ));
            }
            if other.mixed_port == setup.mixed_port || other.http_port == setup.mixed_port {
                return Err(format!(
                    "The port {} is already used by the setup '{}'.",
                    setup.mixed_port, other.name
                ));
            }
        }

        let endpoint_changed = existing.listen_host != setup.listen_host
            || existing.clash_api_port != setup.clash_api_port
            || existing.mixed_port != setup.mixed_port
            || existing.http_port != setup.http_port;

        drop(setups);
        if endpoint_changed {
            let core = self.core_for(&setup.id).await;
            if core.lock().await.connection.status == ConnectionStatus::Connected {
                let settings = self.settings.lock().await.clone();
                self.apply_setup(&setup, &settings, None).await?;
            }
        }
        let mut setups = self.setups.lock().await;
        // Only one setup is the default.
        if setup.default {
            for other in setups.iter_mut() {
                if other.id != setup.id {
                    other.default = false;
                }
            }
        }

        let index = setups
            .iter()
            .position(|s| s.id == setup.id)
            .ok_or_else(|| "Setup not found.".to_string())?;
        setups[index] = setup.clone();
        let snapshot = setups.clone();
        drop(setups);
        self.storage.save_setups(&snapshot)?;

        if setup.default && endpoint_changed {
            let mut settings_guard = self.settings.lock().await;
            settings_guard.mixed_port = setup.mixed_port;
            settings_guard.http_port = setup.http_port;
            let settings_snapshot = settings_guard.clone();
            drop(settings_guard);
            self.storage.save_settings(&settings_snapshot)?;
        }

        self.setup_view(&setup.id)
            .await
            .ok_or_else(|| "Setup not found.".to_string())
    }

    /// The setup the operating system proxy points at.
    pub async fn set_default_setup(&self, setup_id: String) -> Result<SetupView, String> {
        let _edit = self.config_change.lock().await;
        let mut setups = self.setups.lock().await;
        if !setups.iter().any(|s| s.id == setup_id) {
            return Err("Setup not found.".to_string());
        }
        for setup in setups.iter_mut() {
            setup.default = setup.id == setup_id;
        }
        let snapshot = setups.clone();
        drop(setups);
        self.storage.save_setups(&snapshot)?;

        // The system proxy follows the default setup: point it at the new
        // one, or give it back to the system when the new one is down.
        let setup = self.setup_by_id(&setup_id).await;
        if let Some(setup) = setup {
            let core = self.core_for(&setup.id).await;
            let connected = {
                let guard = core.lock().await;
                guard.connection.status == ConnectionStatus::Connected
            };
            let settings = self.settings.lock().await.clone();
            let http_port = setup.http_port;
            let mixed_port = setup.mixed_port;
            if connected && settings.proxy_mode == ProxyMode::SystemProxy {
                let _ = self
                    .apply_owned_system_proxy("127.0.0.1", http_port, mixed_port)
                    .await;
            } else {
                self.clear_owned_system_proxy(http_port).await;
            }
        }

        self.setup_view(&setup_id)
            .await
            .ok_or_else(|| "Setup not found.".to_string())
    }

    /// Removes a setup and takes its core down.
    pub async fn delete_setup(&self, setup_id: String) -> Result<(), String> {
        let _edit = self.config_change.lock().await;
        let mut setups = self.setups.lock().await;
        if setups.len() <= 1 {
            return Err("A machine needs at least one setup.".to_string());
        }
        let Some(index) = setups.iter().position(|s| s.id == setup_id) else {
            return Err("Setup not found.".to_string());
        };
        let was_default = setups[index].default;
        let removed_http_port = setups[index].http_port;
        setups.remove(index);
        if was_default {
            if let Some(first) = setups.first_mut() {
                first.default = true;
            }
        }
        let snapshot = setups.clone();
        drop(setups);
        self.storage.save_setups(&snapshot)?;

        // The setup that held the system proxy is gone: give the port back
        // to the system before the new default takes over.
        let clear_proxy =
            was_default && self.settings.lock().await.proxy_mode == ProxyMode::SystemProxy;
        let owner = if clear_proxy {
            self.owned_proxy_owner(removed_http_port).await
        } else {
            None
        };
        let proxy_owner = owner.as_ref().map(|(host, port)| (host.as_str(), *port));
        let core = self.core_for(&setup_id).await;
        stop_core(&core, &self.events, proxy_owner).await?;
        self.cores.lock().await.remove(&setup_id);
        self.connected_setups.lock().await.remove(&setup_id);

        // Remove any Input block for this setup (and its incident edges) from the canvas graph.
        {
            let mut graph = self.graph.lock().await;
            let removed_node_ids: HashSet<String> = graph
                .nodes
                .iter()
                .filter(|n| {
                    matches!(&n.data, GraphNodeData::Setup { setup_id: sid, .. } if sid == &setup_id)
                })
                .map(|n| n.id.clone())
                .collect();
            if !removed_node_ids.is_empty() {
                graph.nodes.retain(|n| !removed_node_ids.contains(&n.id));
                graph.edges.retain(|e| {
                    !removed_node_ids.contains(&e.source) && !removed_node_ids.contains(&e.target)
                });
                let _ = self.storage.save_graph(&graph);
            }
        }

        let _ = self.persist_state().await;
        Ok(())
    }

    pub async fn setup_view(&self, setup_id: &str) -> Option<SetupView> {
        self.setup_views()
            .await
            .into_iter()
            .find(|view| view.setup.id == setup_id)
    }

    // ---------------------------------------------------------------- groups

    async fn live_group_selections(
        &self,
        groups: &[ProxyGroup],
        graph: &RoutingGraph,
    ) -> (HashMap<String, Vec<String>>, HashMap<String, Vec<(String, u16)>>) {
        let mut group_aliases: Vec<(String, String)> = Vec::new();
        let mut fallback_aliases: Vec<(String, String)> = Vec::new();
        for group in groups {
            group_aliases.push((group_tag(&group.id), group.id.clone()));
            group_aliases.push((format!("bal-{}", group.id), group.id.clone()));
        }
        for node in &graph.nodes {
            if let GraphNodeData::Group {
                group_id: Some(gid),
                ..
            } = &node.data
            {
                group_aliases.push((format!("group-node-{}", node.id), gid.clone()));
                group_aliases.push((format!("xgroup-{}", node.id), gid.clone()));
                fallback_aliases.push((format!("x-{}", node.id), gid.clone()));
            }
        }

        let cores: Vec<SharedCore> = self.cores.lock().await.values().cloned().collect();
        let mut preferred: HashMap<String, Vec<String>> = HashMap::new();
        let mut defaults: HashMap<String, Vec<String>> = HashMap::new();
        let mut fallback_endpoints: HashMap<String, Vec<(String, u16)>> = HashMap::new();

        for core in cores {
            let guard = core.lock().await;
            if guard.connection.status != ConnectionStatus::Connected {
                continue;
            }
            let Some(config) = guard.applied_config() else {
                continue;
            };
            let dns_hosts = config["dns"]["hosts"].as_object();

            for outbound in config["outbounds"].as_array().into_iter().flatten() {
                let Some(tag) = outbound["tag"].as_str() else {
                    continue;
                };
                let kind = outbound["type"].as_str().unwrap_or_default();
                if matches!(kind, "selector" | "urltest") {
                    let Some((_, gid)) = group_aliases
                        .iter()
                        .find(|(alias, _)| tag_matches_alias(tag, alias))
                    else {
                        continue;
                    };
                    if let Some(live) = guard.live_choices.get(tag) {
                        preferred.entry(gid.clone()).or_default().push(live.clone());
                    } else if let Some(default) = outbound["default"].as_str().or_else(|| {
                        outbound["outbounds"]
                            .as_array()
                            .and_then(|members| members.first())
                            .and_then(serde_json::Value::as_str)
                    }) {
                        defaults
                            .entry(gid.clone())
                            .or_default()
                            .push(default.to_string());
                    }
                } else if let Some((_, gid)) = fallback_aliases
                    .iter()
                    .find(|(alias, _)| tag_matches_alias(tag, alias))
                {
                    let endpoint = outbound["settings"]["vnext"][0]
                        .as_object()
                        .or_else(|| outbound["settings"]["servers"][0].as_object())
                        .and_then(|entry| {
                            let raw_host = entry.get("address")?.as_str()?;
                            let host = dns_hosts
                                .and_then(|hosts| hosts.get(raw_host))
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or(raw_host);
                            let port = entry.get("port")?.as_u64()? as u16;
                            Some((host.to_string(), port))
                        });
                    if let Some((host, port)) = endpoint {
                        fallback_endpoints
                            .entry(gid.clone())
                            .or_default()
                            .push((host, port));
                    }
                }
            }

            for balancer in config["routing"]["balancers"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some(tag) = balancer["tag"].as_str() else {
                    continue;
                };
                let Some((_, gid)) = group_aliases
                    .iter()
                    .find(|(alias, _)| tag_matches_alias(tag, alias))
                else {
                    continue;
                };
                if let Some(live) = guard.live_choices.get(tag) {
                    preferred.entry(gid.clone()).or_default().push(live.clone());
                } else if balancer["strategy"]["type"] == "random" {
                    if let Some(selected) = balancer["selector"]
                        .as_array()
                        .and_then(|s| s.first())
                        .and_then(serde_json::Value::as_str)
                    {
                        defaults
                            .entry(gid.clone())
                            .or_default()
                            .push(selected.to_string());
                    }
                }
            }
        }

        let mut merged = defaults;
        for (gid, tags) in preferred {
            let entry = merged.entry(gid).or_default();
            let existing = std::mem::take(entry);
            *entry = tags;
            entry.extend(existing);
        }
        (merged, fallback_endpoints)
    }

    /// The groups as the interface sees them.
    pub async fn group_views(&self) -> Vec<GroupView> {
        let groups = self.groups.lock().await.clone();
        if groups.is_empty() {
            return Vec::new();
        }
        let profiles = self.profiles.lock().await.clone();
        let running = self.group_running.lock().await.clone();
        let active_group_id = self.default_group_id().await;
        let configured = self.configured_node_ids().await;
        let graph = self.graph.lock().await.clone();
        let (live_tags, fallback_endpoints) = self.live_group_selections(&groups, &graph).await;
        let mut views = build_group_views(&groups, &profiles, &running, active_group_id.as_deref());
        for view in views.iter_mut() {
            let saved_active_node_id = view
                .servers
                .iter()
                .find(|server| server.active)
                .map(|server| server.node_id.clone());

            let mut matched_idx = live_tags.get(&view.group.id).and_then(|tags| {
                tags.iter().find_map(|tag| {
                    view.servers
                        .iter()
                        .enumerate()
                        .filter(|(_, server)| outbound_matches_node_id(tag, &server.node_id))
                        .max_by_key(|(_, server)| server.node_id.len())
                        .map(|(idx, _)| idx)
                })
            });
            if matched_idx.is_none() {
                matched_idx = fallback_endpoints.get(&view.group.id).and_then(|endpoints| {
                    endpoints.iter().find_map(|(host, port)| {
                        view.servers.iter().position(|server| {
                            server.server == *host
                                && server.port == *port
                                && configured.contains(&server.node_id)
                        })
                    })
                });
            }
            if let Some(active_idx) = matched_idx {
                for (idx, server) in view.servers.iter_mut().enumerate() {
                    server.active = idx == active_idx;
                }
            }

            // The server the group points at has to be one the running core
            // knows, otherwise it cannot be used until the next reconnect.
            let check_node_id = if view.group.kind == GroupKind::Select {
                saved_active_node_id.or_else(|| {
                    view.servers
                        .iter()
                        .find(|server| server.active)
                        .map(|server| server.node_id.clone())
                })
            } else {
                view.servers
                    .iter()
                    .find(|server| server.active)
                    .map(|server| server.node_id.clone())
            };
            view.needs_reconnect = check_node_id
                .map(|node_id| !configured.contains(&node_id))
                .unwrap_or(false);
        }
        views
    }

    pub async fn group_view(&self, group_id: &str) -> Option<GroupView> {
        self.group_views()
            .await
            .into_iter()
            .find(|view| view.group.id == group_id)
    }

    async fn store_groups(&self, groups: Vec<ProxyGroup>) -> Result<(), String> {
        let mut guard = self.groups.lock().await;
        self.storage.save_groups(&groups)?;
        *guard = groups;
        Ok(())
    }

    /// The subscriptions a group may follow.
    async fn known_profile_ids(&self, profile_ids: Vec<String>) -> Vec<String> {
        let profiles = self.profiles.lock().await.clone();
        profile_ids
            .into_iter()
            .filter(|id| profiles.iter().any(|p| &p.id == id))
            .collect()
    }

    pub async fn create_group(
        &self,
        name: String,
        kind: GroupKind,
        profile_ids: Vec<String>,
    ) -> Result<GroupView, String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("The group needs a name.".to_string());
        }
        if name.chars().count() > 80 {
            return Err("The group name is too long (80 characters at most).".to_string());
        }
        let mut groups = self.groups.lock().await.clone();
        if groups.iter().any(|g| g.name.eq_ignore_ascii_case(&name)) {
            return Err("A group with this name already exists.".to_string());
        }
        let group = ProxyGroup {
            id: Uuid::new_v4().to_string(),
            name,
            kind,
            profile_ids: self.known_profile_ids(profile_ids).await,
            ..Default::default()
        };
        groups.push(group.clone());
        self.store_groups(groups).await?;
        self.group_view(&group.id)
            .await
            .ok_or_else(|| "The group was not created.".to_string())
    }

    pub async fn update_group(
        &self,
        group_id: String,
        name: Option<String>,
        kind: Option<GroupKind>,
        enabled: Option<bool>,
    ) -> Result<GroupView, String> {
        let mut groups = self.groups.lock().await.clone();
        let group = groups
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Group not found.".to_string())?;
        if let Some(name) = name {
            let name = name.trim().to_string();
            if name.is_empty() {
                return Err("The group needs a name.".to_string());
            }
            group.name = name;
        }
        if let Some(kind) = kind {
            if kind != GroupKind::Select && group.kind == GroupKind::Select {
                group.manual_override = false;
                group.active_fingerprint = None;
            }
            group.kind = kind;
        }
        if let Some(enabled) = enabled {
            group.enabled = enabled;
        }
        self.store_groups(groups).await?;
        self.group_view(&group_id)
            .await
            .ok_or_else(|| "Group not found.".to_string())
    }

    pub async fn delete_group(&self, group_id: String) -> Result<(), String> {
        let mut groups = self.groups.lock().await.clone();
        groups.retain(|g| g.id != group_id);
        self.store_groups(groups).await?;
        // Every setup that ran through the group goes back to its
        // subscription.
        let mut setups = self.setups.lock().await;
        let mut changed = false;
        for setup in setups.iter_mut() {
            if setup.group_id.as_deref() == Some(group_id.as_str()) {
                setup.group_id = None;
                changed = true;
            }
        }
        if changed {
            let snapshot = setups.clone();
            drop(setups);
            self.storage.save_setups(&snapshot)?;
            let _ = self.persist_state().await;
        }
        Ok(())
    }

    /// The subscriptions that feed the group. Their servers are the servers
    /// of the group.
    pub async fn set_group_profiles(
        &self,
        group_id: String,
        profile_ids: Vec<String>,
    ) -> Result<GroupView, String> {
        let valid = self.known_profile_ids(profile_ids).await;
        let profiles = self.profiles.lock().await.clone();
        let mut groups = self.groups.lock().await.clone();
        let group = groups
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Group not found.".to_string())?;
        group.profile_ids = valid;
        // The server the group pointed at may be gone with the subscription.
        let servers = group_servers(group, &profiles);
        if let Some(fp) = group.active_fingerprint.clone() {
            if !servers.all.iter().any(|(r, _)| r.fingerprint == fp) {
                group.active_fingerprint = None;
            }
        }
        self.store_groups(groups).await?;
        self.group_view(&group_id)
            .await
            .ok_or_else(|| "Group not found.".to_string())
    }

    /// Points a group at one of its servers.
    pub async fn select_group_member(
        &self,
        group_id: String,
        fingerprint: String,
    ) -> Result<GroupView, String> {
        let _selection = self.group_select_lock.lock().await;
        let profiles = self.profiles.lock().await.clone();
        let previous = {
            let mut groups = self.groups.lock().await;
            let group = groups
                .iter()
                .find(|g| g.id == group_id)
                .ok_or_else(|| "Group not found.".to_string())?;
            let servers = group_servers(group, &profiles);
            if !servers
                .kept
                .iter()
                .chain(servers.all.iter())
                .any(|(server, _)| server.fingerprint == fingerprint)
            {
                return Err("This server is not in the group.".to_string());
            }
            let previous = (group.active_fingerprint.clone(), group.manual_override);
            let mut updated = groups.clone();
            let group = updated
                .iter_mut()
                .find(|g| g.id == group_id)
                .ok_or_else(|| "Group not found.".to_string())?;
            group.active_fingerprint = Some(fingerprint.clone());
            group.manual_override = true;
            self.storage.save_groups(&updated)?;
            *groups = updated;
            previous
        };

        if let Err(failure) = self.switch_group_server(&group_id, &fingerprint).await {
            let mut restored_selection = false;
            {
                let mut groups = self.groups.lock().await;
                let mut restored = groups.clone();
                if let Some(group) = restored.iter_mut().find(|group| group.id == group_id) {
                    // Preserve a newer selection made while the switch was running.
                    if group.active_fingerprint.as_deref() == Some(fingerprint.as_str())
                        && group.manual_override
                    {
                        group.active_fingerprint = previous.0;
                        group.manual_override = previous.1;
                        self.storage.save_groups(&restored).map_err(|rollback| {
                            format!(
                                "{} Could not restore the previous saved selection: {rollback}",
                                failure.error
                            )
                        })?;
                        *groups = restored;
                        restored_selection = true;
                    }
                }
            }
            let mut rollback_failures = Vec::new();
            if restored_selection {
                // A fixed Xray Group is compiled directly into the core. Reapply
                // the restored selection to each Setup already reloaded before
                // another Setup failed. Do not hold the groups lock: compilation
                // reads it, and each reload already has its own lifecycle lock.
                for setup_id in failure.reloaded_setups {
                    if let Err(rollback) = self.connect_setup(&setup_id).await {
                        rollback_failures.push(format!("Setup '{setup_id}': {rollback}"));
                    }
                }
            } else if !failure.reloaded_setups.is_empty() {
                rollback_failures.push(
                    "The saved selection changed before its Setups could be restored".to_string(),
                );
            }
            return if rollback_failures.is_empty() {
                Err(failure.error)
            } else {
                Err(format!(
                    "{} Rollback was incomplete: {}",
                    failure.error,
                    rollback_failures.join("; ")
                ))
            };
        }

        self.group_view(&group_id)
            .await
            .ok_or_else(|| "Group not found.".to_string())
    }

    /// Runs the tunnel through a group, or through the profile again.
    pub async fn set_active_group(&self, group_id: Option<String>) -> Result<(), String> {
        let _edit = self.config_change.lock().await;
        if let Some(id) = &group_id {
            let groups = self.groups.lock().await.clone();
            let profiles = self.profiles.lock().await.clone();
            let group = groups
                .iter()
                .find(|g| &g.id == id)
                .ok_or_else(|| "Group not found.".to_string())?;
            if !group.enabled {
                return Err("This group is disabled.".into());
            }
            let servers = group_servers(group, &profiles);
            if servers.all.is_empty() {
                return Err("This group has no servers yet.".to_string());
            }
        }

        let mut setup = self.default_setup().await.ok_or("No default setup.")?;
        setup.group_id = group_id;
        let core = self.core_for(&setup.id).await;
        if core.lock().await.connection.status == ConnectionStatus::Connected {
            let settings = self.settings.lock().await.clone();
            self.apply_setup(&setup, &settings, None).await?;
        }
        self.save_source(setup).await
    }

    pub async fn save_group_policy(
        &self,
        group_id: String,
        policy: GroupAutoPolicy,
    ) -> Result<GroupView, String> {
        let speed_test_enabled = match policy.pick {
            GroupPick::Latency => false,
            GroupPick::Speed | GroupPick::UploadSpeed => {
                policy.enabled || policy.speed_test_enabled
            }
        };
        let policy = GroupAutoPolicy {
            enabled: policy.enabled,
            update_hours: policy.update_hours.clamp(0, 168),
            test_minutes: policy.test_minutes.clamp(5, 1440),
            max_latency_ms: policy.max_latency_ms.min(10000),
            max_members: policy.max_members.min(500),
            test_limit: policy.test_limit.min(1000),
            test_random: policy.test_random,
            pick: policy.pick,
            speed_test_enabled,
            speed_test_interval_hours: policy.speed_test_interval_hours.clamp(1, 168),
            speed_test_size_mb: policy.speed_test_size_mb.clamp(1, 50),
            speed_test_limit: policy.speed_test_limit.min(100),
            speed_test_random: policy.speed_test_random,
            speed_test_alive_only: policy.speed_test_alive_only,
            speed_test_direction: policy.speed_test_direction,
        };

        let mut groups = self.groups.lock().await.clone();
        let group = groups
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Group not found.".to_string())?;
        let was_enabled = group.auto.enabled;
        group.auto = policy;
        if !was_enabled && group.auto.enabled {
            group.last_run_at = None;
            group.last_update_at = None;
        }
        self.store_groups(groups).await?;
        self.group_view(&group_id)
            .await
            .ok_or_else(|| "Group not found.".to_string())
    }

    pub async fn save_group_chain(
        &self,
        group_id: String,
        chain: ChainConfig,
    ) -> Result<GroupView, String> {
        let mut groups = self.groups.lock().await.clone();
        let group = groups
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Group not found.".to_string())?;
        group.chain = chain;
        self.store_groups(groups).await?;
        {
            let edit = self.config_change.lock().await;
            self.reconnect_connected_setups(self.setups_using_group(&group_id).await, &edit)
                .await;
        }
        self.group_view(&group_id)
            .await
            .ok_or_else(|| "Group not found.".to_string())
    }

    /// Cancels an active health / ping test for the given group.
    pub async fn cancel_group_policy(&self, group_id: &str) {
        if let Some(tx) = self.group_cancel.lock().await.get(group_id) {
            let _ = tx.send(true);
        }
    }

    /// Tests the servers of a group and keeps only the healthy ones.
    pub async fn run_group_policy(
        &self,
        group_id: &str,
        refresh_subscriptions: bool,
    ) -> Result<String, String> {
        let (cancel_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
        {
            let mut running = self.group_running.lock().await;
            if !running.insert(group_id.to_string()) {
                return Err("A run is already in progress for this group.".to_string());
            }
            self.group_cancel
                .lock()
                .await
                .insert(group_id.to_string(), cancel_tx);
        }
        let _guard = GroupRunningGuard {
            set: Arc::clone(&self.group_running),
            group_id: group_id.to_string(),
        };
        let res = tokio::select! {
            res = self.run_group_policy_inner(group_id, refresh_subscriptions) => res,
            _ = cancel_rx.changed() => {
                let summary = "Latency diagnostics cancelled.".to_string();
                self.record_group_run(group_id, &summary, false).await;
                Ok(summary)
            }
        };
        self.group_cancel.lock().await.remove(group_id);
        res
    }

    async fn run_group_policy_inner(
        &self,
        group_id: &str,
        refresh_subscriptions: bool,
    ) -> Result<String, String> {
        let group = {
            let groups = self.groups.lock().await.clone();
            groups
                .iter()
                .find(|g| g.id == group_id)
                .cloned()
                .ok_or_else(|| "Group not found.".to_string())?
        };

        let mut note = String::new();
        let mut refreshed_subs = false;
        if refresh_subscriptions && !group.profile_ids.is_empty() {
            refreshed_subs = true;
            let profiles = self.profiles.lock().await.clone();
            let followed: Vec<String> = group
                .profile_ids
                .iter()
                .filter(|id| profiles.iter().any(|p| p.id == **id && p.url.is_some()))
                .cloned()
                .collect();
            let mut failed = 0;
            for profile_id in followed {
                if self.update_profile_subscription(profile_id).await.is_err() {
                    failed += 1;
                }
            }
            note = if failed == 0 {
                format!("updated {} subscription(s); ", group.profile_ids.len())
            } else {
                format!("{failed} subscription(s) failed to update; ")
            };
        }

        let profiles = self.profiles.lock().await.clone();
        let servers = group_servers(&group, &profiles);
        if servers.all.is_empty() {
            let summary = format!("{note}this group follows no subscription yet.");
            self.record_group_run(group_id, &summary, refreshed_subs)
                .await;
            return Ok(summary);
        }

        // The run can measure a part of the servers only. They are picked at
        // random when the group says so, so the same servers are not always
        // the ones that get measured.
        let limit = if group.auto.test_limit == 0 {
            32
        } else {
            group.auto.test_limit
        };
        let (candidates, total_candidates) =
            pick_test_servers(&servers.all, limit, group.auto.test_random);
        let picked = candidates.len() < total_candidates;
        let pick_note = if picked {
            let how = if group.auto.test_random {
                " at random"
            } else {
                ""
            };
            format!(
                " (picked {} of {total_candidates} {}{how})",
                candidates.len(),
                if total_candidates == 1 {
                    "server"
                } else {
                    "servers"
                },
            )
        } else {
            String::new()
        };

        let results = self.test_group_candidates(&group, &candidates).await;

        {
            let mut profiles = self.profiles.lock().await;
            for (server_ref, node) in &candidates {
                let Some(result) = results.get(&node.id) else {
                    continue;
                };
                if let Some(profile) = profiles.iter_mut().find(|p| p.id == server_ref.profile_id) {
                    if let Some(n) = profile.nodes.iter_mut().find(|n| n.id == node.id) {
                        n.latency_ms = result.latency_ms;
                        n.last_error = result.error.clone();
                    }
                }
            }
            let _ = self.storage.save_profiles(&profiles);
        }

        let answered = results
            .values()
            .filter(|result| result.latency_ms.is_some())
            .count();
        let summary = format!(
            "{note}{answered} of {} configurations answered{pick_note}. Live selection uses its own path checks.",
            candidates.len(),
        );
        self.record_group_run(group_id, &summary, refreshed_subs)
            .await;

        {
            let core = self.default_core().await;
            let mut guard = core.lock().await;
            push_log(
                &mut guard,
                Some(&self.events),
                LogLevel::Info,
                "group",
                format!("Group '{}': {summary}", group.name),
            );
        }

        Ok(summary)
    }

    /// Points the running tunnel at another server of the group, without
    /// restarting the core.
    async fn switch_group_server(
        &self,
        group_id: &str,
        fingerprint: &str,
    ) -> Result<(), GroupSwitchFailure> {
        let groups = self.groups.lock().await.clone();
        let profiles = self.profiles.lock().await.clone();
        let group = groups
            .iter()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Group not found.".to_string())?
            .clone();
        let servers = group_servers(&group, &profiles);
        let node = servers
            .all
            .iter()
            .find(|(server_ref, _)| server_ref.fingerprint == fingerprint)
            .map(|(_, node)| node.clone())
            .ok_or_else(|| "This server is not in the group.".to_string())?;

        let graph = self.graph.lock().await.clone();
        let mut aliases = vec![group_tag(group_id)];
        let mut xray_aliases = vec![format!("bal-{group_id}")];
        for graph_node in &graph.nodes {
            if matches!(&graph_node.data, GraphNodeData::Group { group_id: Some(id), .. } if id == group_id)
            {
                aliases.push(format!("group-node-{}", graph_node.id));
                xray_aliases.push(format!("xgroup-{}", graph_node.id));
            }
        }
        let mut receipts = Vec::new();
        let mut reloaded_setups = Vec::new();
        let hops: HashSet<_> = self
            .setups_using_group_as_hop(group_id)
            .await
            .into_iter()
            .collect();
        let mut ids: HashSet<_> = self
            .setups_using_group(group_id)
            .await
            .into_iter()
            .collect();
        ids.extend(hops.iter().cloned());
        let mut ids: Vec<_> = ids.into_iter().collect();
        ids.sort_unstable();
        for id in ids {
            let core = self.core_for(&id).await;
            let active_core = {
                let state = core.lock().await;
                if state.connection.status != ConnectionStatus::Connected {
                    continue;
                }
                state.active_core.clone()
            };
            let result = match active_core {
                CoreType::SingBox | CoreType::Mihomo | CoreType::Concord => {
                    let mut setup_aliases = aliases.clone();
                    if hops.contains(&id) {
                        setup_aliases.extend(["unblocker-out".into(), "extra-security-out".into()]);
                    }
                    switch_configured_group(&core, &setup_aliases, &node.id).await
                }
                CoreType::Xray | CoreType::PattCore if group.kind != GroupKind::Select => {
                    switch_xray_configured_group(&core, &xray_aliases, &node.id).await
                }
                CoreType::Xray | CoreType::PattCore if group.kind == GroupKind::Select => {
                    if has_xray_group_balancer(&core, &xray_aliases).await {
                        switch_xray_configured_group(&core, &xray_aliases, &node.id).await
                    } else {
                        match self.connect_setup(&id).await {
                            Ok(()) => {
                                reloaded_setups.push(id.clone());
                                Ok(None)
                            }
                            Err(error) => Err(error),
                        }
                    }
                }
                CoreType::Leaf => match self.connect_setup(&id).await {
                    Ok(()) => {
                        reloaded_setups.push(id.clone());
                        Ok(None)
                    }
                    Err(error) => Err(error),
                },
                _ => Err(
                    "This core controls automatic groups. Use Fixed server for manual selection."
                        .into(),
                ),
            };
            match result {
                Ok(Some(receipt)) => receipts.push(receipt),
                Ok(None) => {}
                Err(error) => {
                    let mut failures = Vec::new();
                    while let Some(receipt) = receipts.pop() {
                        if let Err(rollback) = receipt.rollback().await {
                            failures.push(rollback);
                        }
                    }
                    let error = if failures.is_empty() {
                        error
                    } else {
                        format!("{error} Rollback was incomplete: {}", failures.join("; "))
                    };
                    return Err(GroupSwitchFailure {
                        error,
                        reloaded_setups,
                    });
                }
            }
        }
        Ok(())
    }

    /// Remembers when a group was last looked after and what came out of it.
    async fn record_group_run(&self, group_id: &str, summary: &str, refreshed_subs: bool) {
        let now = Utc::now().to_rfc3339();
        let mut groups = self.groups.lock().await.clone();
        if let Some(group) = groups.iter_mut().find(|g| g.id == group_id) {
            group.last_run_at = Some(now.clone());
            group.last_test_at = Some(now.clone());
            if refreshed_subs {
                group.last_update_at = Some(now);
            }
            group.last_summary = Some(summary.to_string());
        }
        let _ = self.store_groups(groups).await;
    }

    /// Measures the servers of a group. They are all measured the same way:
    /// through the core when it knows them all (or when the group uses a chain),
    /// over TCP otherwise.
    async fn test_group_candidates(
        &self,
        group: &ProxyGroup,
        candidates: &[(ServerRef, ProxyNode)],
    ) -> HashMap<String, LatencyTestResult> {
        let settings_snapshot = self.settings.lock().await.clone();
        let test_url = settings_snapshot.connection_test_url.clone();
        let timeout_ms = settings_snapshot.latency_test_timeout_ms.clamp(500, 30000) as u64;
        let concurrency = settings_snapshot.latency_test_concurrency as usize;
        let retries = settings_snapshot.latency_test_retries as usize;
        let nodes: Vec<ProxyNode> = candidates.iter().map(|(_, node)| node.clone()).collect();
        let has_chain = group.chain.status != ChainStatus::None;

        if has_chain {
            if let Ok(ports) = pick_free_ports(3) {
                let (m, h, a) = (ports[0], ports[1], ports[2]);
                let all_profiles = self.profiles.lock().await.clone();
                let groups = self.groups.lock().await.clone();
                let plans = build_group_plans(&groups, &all_profiles);
                let synthetic = Profile {
                    id: group.id.clone(),
                    name: group.name.clone(),
                    url: None,
                    nodes: nodes.clone(),
                    active_node_id: None,
                    subscription_info: None,
                    last_updated: Utc::now().to_rfc3339(),
                    auto_update_hours: 0,
                };
                let mut eph_settings = settings_snapshot.clone();
                eph_settings.core_type = CoreType::SingBox;
                eph_settings.proxy_mode = ProxyMode::ProxyOnly;
                eph_settings.allow_lan = false;
                eph_settings.mixed_port = m;
                eph_settings.http_port = h;
                eph_settings.clash_api_port = a;
                apply_chain_to_settings(&mut eph_settings, &group.chain);
                let cfg = generate_singbox_config(
                    &synthetic,
                    &all_profiles,
                    &eph_settings,
                    &[],
                    &plans,
                    Some(&group.id),
                );
                if let Ok((mut child, path)) =
                    spawn_ephemeral_core(&self.app_data_dir(), &eph_settings, cfg, "group-test")
                        .await
                {
                    let results = test_all_nodes(
                        &nodes,
                        Some(a),
                        timeout_ms,
                        &test_url,
                        concurrency,
                        retries,
                    )
                    .await;
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    drop(path);
                    return results;
                }
            }
        }

        test_all_nodes(&nodes, None, timeout_ms, &test_url, concurrency, retries).await
    }

    /// The servers the running configurations know.
    async fn configured_node_ids(&self) -> HashSet<String> {
        let cores: Vec<SharedCore> = self.cores.lock().await.values().cloned().collect();
        let mut ids = HashSet::new();
        for core in cores {
            let guard = core.lock().await;
            ids.extend(guard.configured_nodes.iter().cloned());
        }
        ids
    }

    /// Keeps the automatic groups healthy, minute by minute.
    pub async fn core_recovery_worker(self: Arc<Self>) {
        let mut shutdown = self.shutdown_tx.subscribe();
        let mut attempts = HashMap::<String, (u8, tokio::time::Instant)>::new();
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                _ = shutdown.changed() => break,
            }
            let connected = self.connected_setups.lock().await.clone();
            attempts.retain(|id, _| connected.contains(id));
            let cores = self.cores.lock().await.clone();
            let mut due = Vec::new();
            for id in connected {
                let Some(core) = cores.get(&id) else { continue };
                let exited = {
                    let mut state = core.lock().await;
                    state.connection.status == ConnectionStatus::Error
                        || state
                            .child
                            .as_mut()
                            .is_some_and(|child| matches!(child.try_wait(), Ok(Some(_))))
                };
                if !exited {
                    attempts.remove(&id);
                    continue;
                }
                if attempts
                    .get(&id)
                    .is_none_or(|(_, next)| *next <= tokio::time::Instant::now())
                {
                    due.push((id, core.clone()));
                }
            }
            let runtime = &self;
            let results: Vec<_> = futures::stream::iter(due)
                .map(|(id, core)| async move {
                    let result =
                        recover_exited_core(&core, &runtime.events, &runtime.app_data_dir()).await;
                    if let Err(ref error) = result {
                        let mut state = core.lock().await;
                        push_log(
                            &mut state,
                            Some(&runtime.events),
                            LogLevel::Warn,
                            "core",
                            format!("Core recovery failed: {error}"),
                        );
                    }
                    (id, result)
                })
                .buffer_unordered(2)
                .collect()
                .await;
            for (id, result) in results {
                if result.is_ok() {
                    attempts.remove(&id);
                } else {
                    let count = attempts
                        .get(&id)
                        .map(|(n, _)| *n)
                        .unwrap_or(0)
                        .saturating_add(1);
                    let delay = Duration::from_secs(1 << count.min(5));
                    attempts.insert(id, (count, tokio::time::Instant::now() + delay));
                }
            }
            if *shutdown.borrow() {
                break;
            }
        }
    }

    pub async fn group_auto_worker(self: Arc<Self>) {
        let mut shutdown_rx = self.shutdown_tx.subscribe();
        let mut ticker = tokio::time::interval(Duration::from_secs(60));
        let mut last_ssid: Option<String> = None;
        ticker.tick().await;
        loop {
            tokio::select! {
                _ = ticker.tick() => {}
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
            if *shutdown_rx.borrow() {
                break;
            }
            let mut due: HashSet<_> = self.due_profile_updates().await.into_iter().collect();
            // Existing group-level refresh schedules remain honored, with
            // overlapping profiles refreshed once per worker cycle.
            let legacy_due = self.due_group_runs().await;
            {
                let groups = self.groups.lock().await;
                for (id, refresh) in &legacy_due {
                    if *refresh {
                        if let Some(group) = groups.iter().find(|group| group.id == *id) {
                            due.extend(group.profile_ids.iter().cloned());
                        }
                    }
                }
            }
            let refreshes = futures::stream::iter(due).for_each_concurrent(2, |profile_id| {
                let runtime = &self;
                async move {
                    if let Err(err) = runtime.update_profile_subscription(profile_id).await {
                        let core = runtime.default_core().await;
                        let mut guard = core.lock().await;
                        push_log(
                            &mut guard,
                            Some(&runtime.events),
                            LogLevel::Warn,
                            "profile",
                            format!("Automatic profile update failed: {err}"),
                        );
                    }
                }
            });
            tokio::select! {
                _ = refreshes => {}
                _ = shutdown_rx.changed() => break,
            }
            for (id, refresh) in legacy_due {
                if refresh {
                    self.record_group_run(&id, "Scheduled subscription refresh attempted.", true)
                        .await;
                }
            }
            let has_network_rules = !self.settings.lock().await.network_rules.is_empty();
            if has_network_rules {
                let info =
                    tokio::task::spawn_blocking(crate::network_monitor::current_network_info)
                        .await
                        .ok();
                if let Some(ssid) = info.and_then(|i| i.ssid) {
                    if last_ssid.as_deref() != Some(ssid.as_str()) {
                        last_ssid = Some(ssid.clone());
                        let _ = self.evaluate_network_auto_switch(&ssid).await;
                    }
                }
            }
        }
    }

    /// Measures the speed of the servers of a group, with the settings of the
    /// group.
    pub async fn run_group_speed_test(self: &Arc<Self>, group_id: &str) -> Result<(), String> {
        let policy = {
            let groups = self.groups.lock().await;
            let group = groups
                .iter()
                .find(|g| g.id == group_id)
                .ok_or_else(|| "Group not found.".to_string())?;
            group.auto.clone()
        };
        if policy.pick == GroupPick::Latency {
            return Err("Speed test is disabled while picking by latency.".to_string());
        }
        if !policy.speed_test_enabled && !policy.enabled {
            return Err("The speed test of this group is off.".to_string());
        }
        if policy.speed_test_alive_only {
            let _ = self.run_group_policy(group_id, false).await;
        }
        self.start_group_speed_test(
            group_id.to_string(),
            policy.speed_test_direction.clone(),
            policy.speed_test_size_mb,
            policy.speed_test_limit,
        )
        .await
    }

    /// The IDs of groups that lie on the path of at least one currently
    /// connected setup. Groups behind disconnected endpoints stay idle.
    async fn active_group_ids(&self) -> HashSet<String> {
        let connected = self.connected_setups.lock().await.clone();
        if connected.is_empty() {
            return HashSet::new();
        }
        let graph = self.graph.lock().await.clone();
        let setups = self.setups.lock().await.clone();
        let groups = self.groups.lock().await.clone();
        active_group_ids_for_connected_setups(&graph, &connected, &setups, &groups)
    }

    /// Profiles whose scheduled subscription refresh is due.
    async fn due_profile_updates(&self) -> Vec<String> {
        let profiles = self.profiles.lock().await.clone();
        let now = Utc::now();
        let mut due = Vec::new();
        for profile in profiles {
            if profile.url.is_none() || profile.auto_update_hours == 0 {
                continue;
            }
            let interval_mins = profile.auto_update_hours.min(168) as i64 * 60;
            let last = DateTime::parse_from_rfc3339(&profile.last_updated)
                .ok()
                .map(|dt| dt.with_timezone(&Utc));
            let is_due = match last {
                None => true,
                Some(dt) => (now - dt).num_minutes() >= interval_mins,
            };
            if is_due {
                due.push(profile.id);
            }
        }
        due
    }

    /// The groups that are due for a run, with the flag that tells the run to
    /// refresh the followed subscriptions first.
    async fn due_group_runs(&self) -> Vec<(String, bool)> {
        let active_groups = self.active_group_ids().await;
        if active_groups.is_empty() {
            return Vec::new();
        }
        let groups = self.groups.lock().await.clone();
        let now = Utc::now();
        let mut due = Vec::new();
        for group in groups {
            if !group.enabled
                || !group.auto.enabled
                || group.auto.pick != GroupPick::Latency
                || !active_groups.contains(&group.id)
            {
                continue;
            }
            let interval = group.auto.test_minutes.clamp(5, 1440) as i64;
            let last_run = group
                .last_run_at
                .as_ref()
                .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
                .map(|value| value.with_timezone(&Utc));
            let minutes_since_last = last_run.map(|last| (now - last).num_minutes());
            let is_due = match minutes_since_last {
                None => true,
                Some(minutes) => minutes >= interval,
            };
            if !is_due {
                continue;
            }
            // The subscriptions are refreshed on their own cadence, tracked
            // separately from test_minutes so frequent tests don't starve
            // subscription refreshes.
            let last_update = group
                .last_update_at
                .as_ref()
                .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
                .map(|value| value.with_timezone(&Utc));
            let refresh = group.auto.update_hours > 0
                && last_update
                    .map(|last| (now - last).num_minutes() >= group.auto.update_hours as i64 * 60)
                    .unwrap_or(true);
            due.push((group.id, refresh));
        }
        due
    }

    pub fn get_service_status(&self) -> ServiceStatus {
        service::service_status()
    }

    pub fn set_start_on_boot(&self, enabled: bool) -> Result<ServiceStatus, String> {
        if enabled {
            service::enable_on_boot()?;
        } else {
            service::disable_on_boot()?;
        }
        Ok(service::service_status())
    }
}

/// Measures the download and the upload of one server through the local proxy.
async fn measure_speed(
    http_port: u16,
    size_bytes: usize,
    speed_timeout: u64,
    direction: &SpeedTestDirection,
    down_url: &str,
    up_url: &str,
    cancel: &AtomicBool,
) -> (Option<f64>, Option<f64>, Vec<String>) {
    let mut errs: Vec<String> = Vec::new();
    let mut down = None;
    let mut up = None;
    if matches!(
        direction,
        SpeedTestDirection::Download | SpeedTestDirection::Both
    ) {
        match test_speed_via_http_proxy(http_port, size_bytes, speed_timeout, down_url).await {
            Ok(v) => down = Some(v),
            Err(e) => errs.push(e),
        }
    }
    if !cancel.load(Ordering::SeqCst)
        && matches!(
            direction,
            SpeedTestDirection::Upload | SpeedTestDirection::Both
        )
    {
        match test_upload_via_http_proxy(http_port, size_bytes, speed_timeout, up_url).await {
            Ok(v) => up = Some(v),
            Err(e) => errs.push(e),
        }
    }
    (down, up, errs)
}

fn pick_free_ports(count: usize) -> Result<Vec<u16>, String> {
    let mut listeners = Vec::with_capacity(count);
    let mut ports = Vec::with_capacity(count);
    for _ in 0..count {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed to bind ephemeral port: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("Failed to read ephemeral port: {e}"))?
            .port();
        ports.push(port);
        listeners.push(listener);
    }
    drop(listeners);
    Ok(ports)
}

fn pick_free_port() -> Result<u16, String> {
    Ok(pick_free_ports(1)?[0])
}

/// A port nobody uses yet: not one of the setups, and not one the machine
/// has taken.
fn free_port(used: &[u16]) -> Result<u16, String> {
    for _ in 0..50 {
        let port = pick_free_port()?;
        if !used.contains(&port) {
            return Ok(port);
        }
    }
    Err("Could not find a free port for the setup.".to_string())
}

impl LuminaRuntime {
    async fn resolve_target_setup(&self, setup_id: Option<String>) -> Result<Setup, String> {
        match setup_id {
            Some(id) => self
                .setup_by_id(&id)
                .await
                .ok_or_else(|| "Setup not found".to_string()),
            None => self
                .default_setup()
                .await
                .ok_or_else(|| "No setup configured".to_string()),
        }
    }

    pub async fn get_connections(
        &self,
        setup_id: Option<String>,
    ) -> Result<ActiveConnectionsSnapshot, String> {
        let setup = self.resolve_target_setup(setup_id).await?;
        let core = self.core_for(&setup.id).await;
        let (status, active_core, clash_port, clash_secret) = {
            let guard = core.lock().await;
            (
                guard.connection.status,
                guard.active_core.clone(),
                guard.clash_api_port,
                guard.clash_secret.clone(),
            )
        };

        if !matches!(active_core, CoreType::SingBox | CoreType::Mihomo | CoreType::Concord) {
            return Ok(ActiveConnectionsSnapshot {
                setup_id: setup.id,
                core_type: active_core,
                supported: false,
                upload_total: 0,
                download_total: 0,
                memory: None,
                connections: Vec::new(),
            });
        }

        if status != ConnectionStatus::Connected {
            return Ok(ActiveConnectionsSnapshot {
                setup_id: setup.id,
                core_type: active_core,
                supported: true,
                upload_total: 0,
                download_total: 0,
                memory: None,
                connections: Vec::new(),
            });
        }

        let payload = fetch_clash_connections(clash_port, clash_secret.as_deref()).await?;
        let setup_id_str = setup.id.clone();
        let setup_name = setup.name.clone();
        let connections = payload
            .connections
            .unwrap_or_default()
            .into_iter()
            .map(|c| {
                let host = if !c.metadata.host.is_empty() {
                    c.metadata.host
                } else {
                    c.metadata.destination_ip.clone()
                };
                ActiveConnection {
                    id: c.id,
                    setup_id: setup_id_str.clone(),
                    setup_name: setup_name.clone(),
                    host,
                    destination_ip: c.metadata.destination_ip,
                    destination_port: c.metadata.destination_port,
                    source_ip: c.metadata.source_ip,
                    source_port: c.metadata.source_port,
                    network: c.metadata.network,
                    inbound_type: c.metadata.inbound_type,
                    process_path: c.metadata.process_path,
                    rule: c.rule,
                    rule_payload: c.rule_payload,
                    chains: c.chains,
                    upload: c.upload,
                    download: c.download,
                    start: c.start,
                }
            })
            .collect();

        Ok(ActiveConnectionsSnapshot {
            setup_id: setup.id,
            core_type: active_core,
            supported: true,
            upload_total: payload.upload_total,
            download_total: payload.download_total,
            memory: payload.memory,
            connections,
        })
    }

    pub async fn close_connection(
        &self,
        setup_id: Option<String>,
        connection_id: String,
    ) -> Result<(), String> {
        let setup = self.resolve_target_setup(setup_id).await?;
        let core = self.core_for(&setup.id).await;
        let (status, active_core, clash_port, clash_secret) = {
            let guard = core.lock().await;
            (
                guard.connection.status,
                guard.active_core.clone(),
                guard.clash_api_port,
                guard.clash_secret.clone(),
            )
        };
        if !matches!(active_core, CoreType::SingBox | CoreType::Mihomo | CoreType::Concord) {
            return Err(
                "Live connection closing is only supported on sing-box, Mihomo, and Concord".to_string(),
            );
        }
        if status != ConnectionStatus::Connected {
            return Err("Setup is not connected".to_string());
        }
        close_clash_connection(clash_port, clash_secret.as_deref(), &connection_id).await
    }

    pub async fn close_all_connections(&self, setup_id: Option<String>) -> Result<(), String> {
        let setup = self.resolve_target_setup(setup_id).await?;
        let core = self.core_for(&setup.id).await;
        let (status, active_core, clash_port, clash_secret) = {
            let guard = core.lock().await;
            (
                guard.connection.status,
                guard.active_core.clone(),
                guard.clash_api_port,
                guard.clash_secret.clone(),
            )
        };
        if !matches!(active_core, CoreType::SingBox | CoreType::Mihomo | CoreType::Concord) {
            return Err(
                "Live connection closing is only supported on sing-box, Mihomo, and Concord".to_string(),
            );
        }
        if status != ConnectionStatus::Connected {
            return Err("Setup is not connected".to_string());
        }
        close_all_clash_connections(clash_port, clash_secret.as_deref()).await
    }

    pub async fn test_route(
        &self,
        setup_id: Option<String>,
        query: String,
        port: Option<u16>,
    ) -> Result<RouteTestResult, String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Err("Enter a domain, URL, or IP address to test".to_string());
        }
        let setup = self.resolve_target_setup(setup_id).await?;
        let profiles = self.profiles.lock().await.clone();
        let groups = self.groups.lock().await.clone();
        let graph = self.graph.lock().await.clone();
        let settings = self.settings.lock().await.clone();
        Ok(crate::route_test::evaluate_route(
            &setup, trimmed, port, &profiles, &groups, &graph, &settings,
        ))
    }

    pub async fn run_leak_test(&self, setup_id: Option<String>) -> Result<LeakTestResult, String> {
        let setup = self.resolve_target_setup(setup_id).await?;
        let settings = self.settings.lock().await.clone();
        let http_port = setup.http_port;

        let probe_endpoint = |via_proxy: bool| async move {
            let started = std::time::Instant::now();
            let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(5));
            if via_proxy {
                let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{http_port}"))
                    .map_err(|e| e.to_string());
                match proxy {
                    Ok(p) => builder = builder.proxy(p),
                    Err(e) => {
                        return LeakTestEndpoint {
                            ip: None,
                            country: None,
                            org: None,
                            latency_ms: None,
                            error: Some(e),
                        }
                    }
                }
            }
            let client = match builder.build() {
                Ok(c) => c,
                Err(e) => {
                    return LeakTestEndpoint {
                        ip: None,
                        country: None,
                        org: None,
                        latency_ms: None,
                        error: Some(e.to_string()),
                    }
                }
            };
            match client.get("https://ipwho.is/").send().await {
                Ok(resp) => {
                    let latency_ms = started.elapsed().as_millis() as u64;
                    match resp.json::<serde_json::Value>().await {
                        Ok(v) => LeakTestEndpoint {
                            ip: v
                                .get("ip")
                                .and_then(|s| s.as_str())
                                .map(ToString::to_string),
                            country: v
                                .get("country")
                                .and_then(|s| s.as_str())
                                .map(ToString::to_string),
                            org: v
                                .get("connection")
                                .and_then(|c| c.get("isp"))
                                .and_then(|s| s.as_str())
                                .map(ToString::to_string),
                            latency_ms: Some(latency_ms),
                            error: None,
                        },
                        Err(e) => LeakTestEndpoint {
                            ip: None,
                            country: None,
                            org: None,
                            latency_ms: Some(latency_ms),
                            error: Some(e.to_string()),
                        },
                    }
                }
                Err(e) => LeakTestEndpoint {
                    ip: None,
                    country: None,
                    org: None,
                    latency_ms: None,
                    error: Some(e.to_string()),
                },
            }
        };

        let (proxied, direct) = tokio::join!(probe_endpoint(true), probe_endpoint(false));
        let ip_changed = match (&proxied.ip, &direct.ip) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        };

        let mut dns_servers = Vec::new();
        if let Ok(resolv) = std::fs::read_to_string("/etc/resolv.conf") {
            for line in resolv.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("nameserver") {
                    let ns = rest.trim();
                    if !ns.is_empty() {
                        dns_servers.push(ns.to_string());
                    }
                }
            }
        }

        Ok(LeakTestResult {
            proxied,
            direct,
            ip_changed,
            dns_servers,
            remote_dns: settings.remote_dns,
            direct_dns: settings.direct_dns,
            fake_ip: settings.fake_ip,
            tun_mode: settings.proxy_mode == ProxyMode::Tun,
        })
    }

    pub async fn get_lan_share_info(
        &self,
        setup_id: Option<String>,
    ) -> Result<LanShareInfo, String> {
        let setup = self.resolve_target_setup(setup_id).await?;
        let settings = self.settings.lock().await.clone();
        let mut lan_ips = Vec::new();
        if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if sock.connect("8.8.8.8:80").is_ok() {
                if let Ok(local) = sock.local_addr() {
                    let ip_str = local.ip().to_string();
                    if !ip_str.starts_with("127.") {
                        lan_ips.push(ip_str);
                    }
                }
            }
        }
        // The address the proxy really listens on: the address of the setup,
        // but only when the sharing with the network is switched on. The
        // report has to match the core, or the code that is handed out points
        // at a port nobody listens on.
        let listen_host = effective_listen_addr(settings.allow_lan, &setup.listen_host);
        let exposed = listen_host != "127.0.0.1";
        // A machine that is not on a network of its own has no address to
        // share, so the code points at the loopback until there is one.
        let share_ip = if exposed {
            lan_ips
                .first()
                .cloned()
                .unwrap_or_else(|| "127.0.0.1".to_string())
        } else {
            "127.0.0.1".to_string()
        };
        let socks_uri = format!("socks5://{share_ip}:{}", setup.mixed_port);
        let http_uri = format!("http://{share_ip}:{}", setup.http_port);
        Ok(LanShareInfo {
            setup_id: setup.id,
            setup_name: setup.name,
            allow_lan: exposed,
            listen_host,
            lan_ips,
            mixed_port: setup.mixed_port,
            http_port: setup.http_port,
            socks_uri,
            http_uri,
        })
    }

    pub async fn get_kill_switch_status(&self) -> KillSwitchStatus {
        let enabled = self.settings.lock().await.kill_switch_enabled;
        // The firewall rules are read with a program that blocks, so it runs
        // outside the worker that also serves the rest of the service.
        tokio::task::spawn_blocking(move || crate::kill_switch::kill_switch_status(enabled))
            .await
            .unwrap_or_else(|_| KillSwitchStatus {
                enabled,
                active: false,
                supported: false,
                backend: String::new(),
                detail: "The kill switch status could not be read.".to_string(),
            })
    }

    pub async fn set_kill_switch(&self, enabled: bool) -> Result<KillSwitchStatus, String> {
        let allowed_ips: Vec<String> = {
            let profiles = self.profiles.lock().await;
            profiles
                .iter()
                .flat_map(|p| p.nodes.iter().map(|n| n.server.clone()))
                .filter(|s| s.parse::<std::net::IpAddr>().is_ok())
                .collect()
        };
        // The firewall rules are written with a program that blocks, and the
        // fallback asks for a password on the screen, so it runs outside the
        // worker that also serves the rest of the service.
        let status = tokio::task::spawn_blocking(move || {
            if enabled {
                crate::kill_switch::apply_kill_switch(&allowed_ips)
            } else {
                crate::kill_switch::clear_kill_switch()
            }
        })
        .await
        .map_err(|e| format!("Task failed: {e}"))??;
        {
            let mut settings = self.settings.lock().await;
            settings.kill_switch_enabled = enabled;
            self.storage.save_settings(&settings)?;
        }
        Ok(status)
    }

    pub async fn export_backup(&self) -> Result<BackupBundle, String> {
        let profiles = self.profiles.lock().await.clone();
        let settings = self.settings.lock().await.clone();
        let setups = self.setups.lock().await.clone();
        let groups = self.groups.lock().await.clone();
        let graph = self.graph.lock().await.clone();
        let rules = setups
            .iter()
            .find(|s| s.default)
            .or_else(|| setups.first())
            .map(|s| s.rules.clone())
            .unwrap_or_default();
        Ok(BackupBundle {
            version: 1,
            exported_at: Utc::now().to_rfc3339(),
            profiles,
            settings,
            rules,
            setups,
            groups,
            graph,
        })
    }

    pub async fn import_backup(&self, bundle: BackupBundle) -> Result<BootstrapState, String> {
        if bundle.version == 0 {
            return Err("Invalid backup bundle version".to_string());
        }
        // A backup is a file the user picked, so the settings inside it are not
        // trusted: a custom core path would run a program the file's author
        // chose, sharing the proxy would open it to the network, and insecure
        // would turn off the check of the server certificates. Those are put
        // back to the safe values of this machine.
        let mut settings = bundle.settings;
        settings.custom_core_path = None;
        settings.custom_xray_path = None;
        settings.custom_pattcore_path = None;
        settings.custom_leaf_path = None;
        settings.custom_mihomo_path = None;
        settings.custom_concord_path = None;
        settings.allow_lan = false;
        settings.proxy_listen_host = "127.0.0.1".to_string();
        settings.allow_insecure = false;

        self.storage.save_profiles(&bundle.profiles)?;
        self.storage.save_settings(&settings)?;
        self.storage.save_rules(&bundle.rules)?;
        self.storage.save_setups(&bundle.setups)?;
        self.storage.save_groups(&bundle.groups)?;
        self.storage.save_graph(&bundle.graph)?;
        self.storage.clear_graph_draft()?;

        *self.profiles.lock().await = bundle.profiles;
        *self.settings.lock().await = settings;
        *self.setups.lock().await = bundle.setups;
        *self.groups.lock().await = bundle.groups;
        *self.graph.lock().await = bundle.graph;

        self.get_bootstrap_state().await
    }

    pub async fn get_current_network(&self) -> NetworkInfo {
        tokio::task::spawn_blocking(crate::network_monitor::current_network_info)
            .await
            .unwrap_or(NetworkInfo {
                ssid: None,
                supported: false,
                backend: "error".to_string(),
            })
    }

    pub async fn evaluate_network_auto_switch(&self, ssid: &str) -> Result<Option<String>, String> {
        let rules = self.settings.lock().await.network_rules.clone();
        let Some(matched) = crate::network_monitor::match_network_rule(ssid, &rules) else {
            return Ok(None);
        };
        let action = matched.action.clone();
        let setup_id = matched.setup_id.clone();
        match action.as_str() {
            "connect" => {
                self.connect().await?;
                Ok(Some(format!("Connected on Wi-Fi '{ssid}'")))
            }
            "disconnect" => {
                self.disconnect().await?;
                Ok(Some(format!("Disconnected on Wi-Fi '{ssid}'")))
            }
            "switchSetup" => {
                if let Some(sid) = setup_id {
                    self.connect_setup(&sid).await?;
                    Ok(Some(format!("Switched setup on Wi-Fi '{ssid}'")))
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }

    pub async fn get_node_reliability(&self) -> HashMap<String, NodeReliability> {
        let tel = self.telemetry.lock().await;
        let profiles = self.profiles.lock().await;
        let mut out = tel.clone();
        for p in profiles.iter() {
            for n in &p.nodes {
                let fp = node_fingerprint(n);
                if let Some(entry) = tel.get(&fp) {
                    out.insert(n.id.clone(), entry.clone());
                }
            }
        }
        out
    }

    pub async fn check_core_update(
        &self,
        core_type: Option<CoreType>,
    ) -> Result<CoreUpdateInfo, String> {
        let settings = self.settings.lock().await.clone();
        let target = core_type.unwrap_or_else(|| settings.core_type.clone());
        crate::core_manager::check_core_update(&self.app_data_dir(), &settings, &target).await
    }

    pub async fn upgrade_core(&self, core_type: Option<CoreType>) -> Result<CoreInfo, String> {
        let settings = self.settings.lock().await.clone();
        let target = core_type.unwrap_or_else(|| settings.core_type.clone());
        let core = self.default_core().await;
        crate::core_manager::upgrade_core_with_rollback(
            &self.app_data_dir(),
            &settings,
            &target,
            &core,
            &self.events,
        )
        .await
    }
}

struct EphemeralConfig(PathBuf);

impl Drop for EphemeralConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn spawn_ephemeral_core(
    app_data_dir: &std::path::Path,
    settings: &AppSettings,
    config_json: serde_json::Value,
    tag_id: &str,
) -> Result<(tokio::process::Child, EphemeralConfig), String> {
    let bin = find_core_binary(app_data_dir, settings, &settings.core_type).ok_or_else(|| {
        "Proxy core is not installed. Download it first from Home or Settings.".to_string()
    })?;
    let config_path =
        EphemeralConfig(app_data_dir.join(format!("speedtest-{tag_id}-{}.json", Uuid::new_v4())));
    let config_str = serde_json::to_string_pretty(&config_json)
        .map_err(|e| format!("Failed to serialize speedtest config: {e}"))?;
    crate::storage::write_atomic_bytes(&config_path.0, config_str.as_bytes())
        .map_err(|e| format!("Failed to write speedtest config: {e}"))?;

    let mut cmd = tokio::process::Command::new(&bin);
    match settings.core_type {
        CoreType::Leaf => {
            cmd.arg("-c").arg(&config_path.0);
        }
        CoreType::Mihomo => {
            let mihomo_dir = app_data_dir.join("mihomo");
            let _ = std::fs::create_dir_all(&mihomo_dir);
            cmd.arg("-d").arg(mihomo_dir).arg("-f").arg(&config_path.0);
        }
        CoreType::Concord => {
            let concord_dir = app_data_dir.join("concord");
            let _ = std::fs::create_dir_all(&concord_dir);
            cmd.arg("run")
                .arg("-d")
                .arg(concord_dir)
                .arg("-c")
                .arg(&config_path.0);
        }
        _ => {
            cmd.arg("run").arg("-c").arg(&config_path.0);
        }
    }
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    if matches!(settings.core_type, CoreType::Xray | CoreType::PattCore) {
        if let Some(parent) = bin.parent() {
            cmd.env("XRAY_LOCATION_ASSET", parent);
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn speedtest core: {e}"))?;
    tokio::time::sleep(Duration::from_millis(350)).await;
    if let Ok(Some(status)) = child.try_wait() {
        return Err(format!("Speedtest core exited immediately ({status})"));
    }
    Ok((child, config_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_network_is_recognized() {
        use std::net::IpAddr;
        use std::str::FromStr;
        for private in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(
                is_private_ip(IpAddr::from_str(private).unwrap()),
                "{private} must be treated as private"
            );
        }
        for public in ["1.1.1.1", "8.8.8.8", "172.32.0.1", "2606:4700::1111"] {
            assert!(
                !is_private_ip(IpAddr::from_str(public).unwrap()),
                "{public} must be treated as public"
            );
        }
    }

    #[tokio::test]
    async fn a_backup_cannot_bring_a_custom_core_or_an_open_proxy() {
        let dir = std::env::temp_dir().join(format!("lumina-backup-test-{}", uuid::Uuid::new_v4()));
        let rt = LuminaRuntime::init(dir.clone()).expect("runtime");
        let bundle = BackupBundle {
            version: 1,
            exported_at: "2026-01-01T00:00:00Z".into(),
            profiles: vec![],
            settings: AppSettings {
                allow_lan: true,
                proxy_listen_host: "0.0.0.0".into(),
                allow_insecure: true,
                custom_core_path: Some("/tmp/xray".into()),
                custom_xray_path: Some("/tmp/xray".into()),
                custom_pattcore_path: Some("/tmp/pattcore".into()),
                ..Default::default()
            },
            rules: vec![],
            setups: vec![],
            groups: vec![],
            graph: RoutingGraph::default(),
        };

        rt.import_backup(bundle).await.expect("import");

        let settings = rt.settings.lock().await.clone();
        assert!(!settings.allow_lan, "the backup must not open the proxy");
        assert_eq!(settings.proxy_listen_host, "127.0.0.1");
        assert!(!settings.allow_insecure, "the backup must not weaken TLS");
        assert!(settings.custom_core_path.is_none());
        assert!(settings.custom_xray_path.is_none());
        assert!(settings.custom_pattcore_path.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    use crate::graph::GraphNode;
    use crate::models::{
        ChainMode, ProxyNode, ProxyProtocol, RegionPreset, RuleAction, RuleMatchType, TlsSettings,
        TransportSettings,
    };

    fn node(id: &str, name: &str) -> ProxyNode {
        ProxyNode {
            id: id.to_string(),
            name: name.to_string(),
            protocol: ProxyProtocol::Vless,
            server: "example.com".into(),
            port: 443,
            uuid_or_password: "uuid-1".into(),
            method: None,
            flow: None,
            obfs: None,
            obfs_password: None,
            congestion_control: None,
            transport: TransportSettings::default(),
            tls: TlsSettings::default(),
            raw_uri: String::new(),
            latency_ms: None,
            speed_mbps: None,
            upload_mbps: None,
            last_error: None,
            country_code: None,
        }
    }

    fn profile(nodes: Vec<ProxyNode>) -> Profile {
        Profile {
            id: "p1".into(),
            name: "Test".into(),
            url: None,
            nodes,
            active_node_id: None,
            subscription_info: None,
            last_updated: String::new(),
            auto_update_hours: 0,
        }
    }

    #[test]
    fn finds_the_server_the_automatic_selection_landed_on() {
        let mut first = profile(vec![node("a", "Berlin 1"), node("b", "Berlin 2")]);
        first.id = "p1".into();
        let mut other = profile(vec![node("c", "Tehran 1")]);
        other.id = "p2".into();

        // The server of the active subscription wins.
        let found = resolve_auto_node(&[first.clone(), other.clone()], Some("p1"), "b");
        let found = found.expect("the server");
        assert_eq!(found.node_id, "b");
        assert_eq!(found.profile_id.as_deref(), Some("p1"));
        assert_eq!(found.name, "Berlin 2");

        // A server of another subscription is still found.
        let found = resolve_auto_node(&[first.clone(), other.clone()], Some("p1"), "c");
        assert_eq!(found.map(|n| n.profile_id), Some(Some("p2".to_string())));

        // A server nobody has is nothing.
        assert!(resolve_auto_node(&[first, other], Some("p1"), "zzz").is_none());
    }

    #[test]
    fn gives_every_node_its_own_id() {
        let mut profiles = vec![profile(vec![
            node("same", "Berlin 1"),
            node("same", "Berlin 3"),
            node("other", "Berlin 2"),
        ])];

        assert!(repair_profiles(&mut profiles));

        let ids: HashSet<&str> = profiles[0].nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids.len(), 3);
        // The first entry keeps its id, the others get a fresh one.
        assert_eq!(profiles[0].nodes[0].id, "same");
        assert_ne!(profiles[0].nodes[1].id, "same");
    }

    #[test]
    fn leaves_unique_ids_alone() {
        let mut profiles = vec![profile(vec![node("a", "Berlin 1"), node("b", "Berlin 2")])];

        assert!(!repair_profiles(&mut profiles));
        assert_eq!(profiles[0].nodes[0].id, "a");
        assert_eq!(profiles[0].nodes[1].id, "b");
    }

    #[test]
    fn a_setup_takes_the_ports_and_the_rules_of_the_old_tunnel() {
        let settings = AppSettings::default();
        let state = PersistedState {
            active_profile_id: Some("p1".into()),
            active_group_id: Some("g1".into()),
            ..Default::default()
        };
        let rules = vec![RouteRule {
            id: "r1".into(),
            enabled: true,
            match_type: RuleMatchType::DomainSuffix,
            value: ".example.com".into(),
            action: RuleAction::Direct,
            note: None,
        }];

        let setup = migrate_to_setup(&settings, &rules, &state);

        assert_eq!(setup.mixed_port, settings.mixed_port);
        assert_eq!(setup.http_port, settings.http_port);
        assert_eq!(setup.profile_id.as_deref(), Some("p1"));
        assert_eq!(setup.group_id.as_deref(), Some("g1"));
        assert_eq!(setup.rules.len(), 1);
        assert!(setup.default);
    }

    #[test]
    fn a_setup_runs_with_its_own_ports_and_chain() {
        let base = AppSettings::default();
        let setup = Setup {
            id: "s2".into(),
            name: "Games".into(),
            mixed_port: 20000,
            http_port: 20001,
            clash_api_port: 20002,
            region_preset: RegionPreset::China,
            ..Setup::default()
        };
        let group = ProxyGroup {
            id: "g1".into(),
            chain: ChainConfig {
                status: ChainStatus::Unblocker,
                extra_security_mode: ChainMode::Warp,
                extra_security_profile_id: None,
                unblocker_mode: ChainMode::Profile,
                unblocker_profile_id: Some("p2".into()),
            },
            ..ProxyGroup::default()
        };

        let settings = effective_settings(&base, &setup, Some(&group), false);

        assert_eq!(settings.mixed_port, 20000);
        assert_eq!(settings.http_port, 20001);
        assert_eq!(settings.clash_api_port, 20002);
        assert_eq!(settings.region_preset, RegionPreset::China);
        assert_eq!(settings.chain_status, ChainStatus::Unblocker);
        assert_eq!(settings.unblocker_mode, ChainMode::Profile);
        assert_eq!(settings.unblocker_profile_id.as_deref(), Some("p2"));
    }

    #[test]
    fn only_the_default_setup_may_take_the_tunnel_device() {
        let base = AppSettings {
            proxy_mode: ProxyMode::Tun,
            ..AppSettings::default()
        };
        let setup = Setup::default();

        let other = effective_settings(&base, &setup, None, false);
        let main = effective_settings(&base, &setup, None, true);

        assert_eq!(other.proxy_mode, ProxyMode::ProxyOnly);
        assert_eq!(main.proxy_mode, ProxyMode::Tun);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("lumina-runtime-test-{name}-{nanos}"))
    }

    /// A runtime with one subscription and one group that follows it.
    async fn runtime_with_group(dir: PathBuf) -> (LuminaRuntime, String) {
        let rt = LuminaRuntime::init(dir).unwrap();
        {
            let mut profiles = rt.profiles.lock().await;
            profiles.push(profile(vec![node("n1", "Berlin 1")]));
        }
        let group = rt
            .create_group("AUTO".into(), GroupKind::UrlTest, vec!["p1".into()])
            .await
            .unwrap();
        (rt, group.group.id)
    }

    async fn fixed_group_rollback(binary: std::ffi::OsString, core_type: CoreType) {
        let dir = temp_dir("fixed-group-rollback");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let mut first = node("first", "First");
        first.uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        let mut second = first.clone();
        second.id = "second".into();
        second.name = "Second".into();
        second.server = "example.net".into();
        rt.profiles
            .lock()
            .await
            .push(profile(vec![first, second.clone()]));
        let group = rt
            .create_group("Fixed".into(), GroupKind::Select, vec!["p1".into()])
            .await
            .unwrap();
        {
            let mut settings = rt.settings.lock().await;
            settings.core_type = core_type.clone();
            match core_type {
                CoreType::Xray => {
                    settings.custom_xray_path = Some(binary.to_string_lossy().into_owned())
                }
                CoreType::PattCore => {
                    settings.custom_pattcore_path = Some(binary.to_string_lossy().into_owned())
                }
                _ => unreachable!(),
            }
            settings.proxy_mode = ProxyMode::ProxyOnly;
        }
        *rt.graph.lock().await = RoutingGraph::default();
        let sockets: Vec<_> = (0..6)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        let ports: Vec<_> = sockets
            .iter()
            .map(|s| s.local_addr().unwrap().port())
            .collect();
        let blocked = sockets[4].try_clone().unwrap();
        drop(sockets);
        let good = Setup {
            id: "a".into(),
            name: "A".into(),
            default: false,
            group_id: Some(group.group.id.clone()),
            mixed_port: ports[0],
            http_port: ports[1],
            clash_api_port: ports[2],
            region_preset: RegionPreset::Global,
            ..Setup::default()
        };
        let bad = Setup {
            id: "z".into(),
            name: "Z".into(),
            default: false,
            group_id: Some(group.group.id.clone()),
            mixed_port: ports[3],
            http_port: ports[4],
            clash_api_port: ports[5],
            region_preset: RegionPreset::Global,
            ..Setup::default()
        };
        *rt.setups.lock().await = vec![good.clone(), bad.clone()];
        rt.connect_setup(&good.id).await.unwrap();
        let good_core = rt.core_for(&good.id).await;
        assert_eq!(
            good_core.lock().await.connection.active_node_id.as_deref(),
            Some("first")
        );
        let original_pid = good_core
            .lock()
            .await
            .child
            .as_ref()
            .and_then(tokio::process::Child::id)
            .unwrap();
        let bad_core = rt.core_for(&bad.id).await;
        {
            let mut state = bad_core.lock().await;
            state.connection.status = ConnectionStatus::Connected;
            state.active_core = core_type;
        }
        let error = rt
            .select_group_member(group.group.id.clone(), node_fingerprint(&second))
            .await
            .unwrap_err();
        assert!(!error.contains("Rollback was incomplete"), "{error}");
        let state = good_core.lock().await;
        assert_eq!(state.connection.status, ConnectionStatus::Connected);
        assert_eq!(state.connection.active_node_id.as_deref(), Some("first"));
        assert_eq!(
            state.child.as_ref().and_then(tokio::process::Child::id),
            Some(original_pid)
        );
        drop(state);
        let control = crate::health::Control::new_xray(ports[2]);
        assert_eq!(
            control
                .current(&format!("bal-{}", group.group.id))
                .await
                .as_deref(),
            Some(format!("g-{}-00000005-first", group.group.id).as_str())
        );
        let persisted = rt.storage.load_groups();
        assert!(persisted
            .iter()
            .find(|g| g.id == group.group.id)
            .unwrap()
            .active_fingerprint
            .is_none());
        drop(blocked);
        rt.disconnect_setup(&good.id).await.unwrap();
        drop(rt);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn fixed_xray_group_rolls_back_earlier_setup_after_later_failure() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") {
            fixed_group_rollback(binary, CoreType::Xray).await;
        }
    }

    #[tokio::test]
    async fn fixed_pattcore_group_rolls_back_earlier_setup_after_later_failure() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_PATTCORE") {
            fixed_group_rollback(binary, CoreType::PattCore).await;
        }
    }

    async fn fixed_group_vless_fixture(body: &'static str) -> (u16, tokio::task::JoinHandle<()>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let read = async {
                        let mut header = [0u8; 18];
                        socket.read_exact(&mut header).await.ok()?;
                        let mut addons = vec![0; header[17] as usize];
                        socket.read_exact(&mut addons).await.ok()?;
                        let mut target = [0u8; 4];
                        socket.read_exact(&mut target).await.ok()?;
                        let len = match target[3] {
                            1 => 4,
                            2 => usize::from(socket.read_u8().await.ok()?),
                            3 => 16,
                            _ => return None,
                        };
                        let mut address = vec![0; len];
                        socket.read_exact(&mut address).await.ok()?;
                        let mut request = Vec::new();
                        while let Ok(byte) = socket.read_u8().await {
                            request.push(byte);
                            if request.ends_with(b"\r\n\r\n") {
                                return Some((
                                    request.windows(5).any(|bytes| bytes == b"/hold"),
                                    request.windows(13).any(|bytes| bytes == b"/generate_204"),
                                ));
                            }
                            if request.len() > 8192 {
                                return None;
                            }
                        }
                        None
                    };
                    let Ok(Some((hold, probe))) =
                        tokio::time::timeout(Duration::from_secs(3), read).await
                    else {
                        return;
                    };
                    if probe {
                        let _ = socket
                            .write_all(b"\0\0HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                            .await;
                        return;
                    }
                    if hold {
                        if socket.write_all(b"\0\0HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nfirst").await.is_ok() {
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            let _ = socket.write_all(b"later").await;
                        }
                        return;
                    }
                    let response = format!(
                        "\0\0HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        (port, task)
    }

    async fn fixed_group_vless_forwarder(
        fail: Arc<AtomicBool>,
    ) -> (
        u16,
        Arc<std::sync::atomic::AtomicUsize>,
        tokio::task::JoinHandle<()>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = count.clone();
        let task = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let seen = seen.clone();
                let fail = fail.clone();
                tokio::spawn(async move {
                    if fail.load(Ordering::Relaxed) {
                        return;
                    }
                    let read = async {
                        let mut header = [0u8; 18];
                        socket.read_exact(&mut header).await.ok()?;
                        let mut addons = vec![0; header[17] as usize];
                        socket.read_exact(&mut addons).await.ok()?;
                        let mut target = [0u8; 4];
                        socket.read_exact(&mut target).await.ok()?;
                        let port = u16::from_be_bytes([target[1], target[2]]);
                        let host = match target[3] {
                            1 => {
                                let mut bytes = [0u8; 4];
                                socket.read_exact(&mut bytes).await.ok()?;
                                std::net::Ipv4Addr::from(bytes).to_string()
                            }
                            2 => {
                                let len = socket.read_u8().await.ok()? as usize;
                                let mut bytes = vec![0; len];
                                socket.read_exact(&mut bytes).await.ok()?;
                                String::from_utf8(bytes).ok()?
                            }
                            3 => {
                                let mut bytes = [0u8; 16];
                                socket.read_exact(&mut bytes).await.ok()?;
                                std::net::Ipv6Addr::from(bytes).to_string()
                            }
                            _ => return None,
                        };
                        Some((host, port))
                    };
                    let Ok(Some((host, port))) =
                        tokio::time::timeout(Duration::from_secs(3), read).await
                    else {
                        return;
                    };
                    let Ok(mut target) =
                        tokio::net::TcpStream::connect((host.as_str(), port)).await
                    else {
                        return;
                    };
                    if socket.write_all(b"\0\0").await.is_err() {
                        return;
                    }
                    seen.fetch_add(1, Ordering::Relaxed);
                    let _ = tokio::io::copy_bidirectional(&mut socket, &mut target).await;
                });
            }
        });
        (port, count, task)
    }

    async fn fixed_legacy_chain_switches_live(binary: std::ffi::OsString, core_type: CoreType) {
        let dir = temp_dir("fixed-legacy-chain");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let (first_port, first_count, first_server) =
            fixed_group_vless_forwarder(Arc::new(AtomicBool::new(false))).await;
        let (second_port, second_count, second_server) =
            fixed_group_vless_forwarder(Arc::new(AtomicBool::new(false))).await;
        let (exit_port, exit_server) = fixed_group_vless_fixture("exit").await;
        let mut first = node("first", "First");
        first.server = "127.0.0.1".into();
        first.port = first_port;
        first.uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        let mut second = first.clone();
        second.id = "second".into();
        second.name = "Second".into();
        second.port = second_port;
        let mut exit_node = first.clone();
        exit_node.id = "exit".into();
        exit_node.port = exit_port;
        let mut exit_profile = profile(vec![exit_node]);
        exit_profile.id = "exit-profile".into();
        *rt.profiles.lock().await = vec![profile(vec![first, second.clone()]), exit_profile];
        let group = rt
            .create_group("Fixed".into(), GroupKind::Select, vec!["p1".into()])
            .await
            .unwrap();
        {
            let mut groups = rt.groups.lock().await;
            let group = groups.iter_mut().find(|g| g.id == group.group.id).unwrap();
            group.chain.status = ChainStatus::ExtraSecurity;
            group.chain.extra_security_mode = ChainMode::Profile;
            group.chain.extra_security_profile_id = Some("exit-profile".into());
        }
        {
            let mut settings = rt.settings.lock().await;
            settings.core_type = core_type.clone();
            settings.proxy_mode = ProxyMode::ProxyOnly;
            match core_type {
                CoreType::Xray => {
                    settings.custom_xray_path = Some(binary.to_string_lossy().into_owned())
                }
                CoreType::PattCore => {
                    settings.custom_pattcore_path = Some(binary.to_string_lossy().into_owned())
                }
                _ => unreachable!(),
            }
        }
        *rt.graph.lock().await = RoutingGraph::default();
        let sockets: Vec<_> = (0..3)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        let ports: Vec<_> = sockets
            .iter()
            .map(|s| s.local_addr().unwrap().port())
            .collect();
        drop(sockets);
        let setup = Setup {
            id: "fixture".into(),
            name: "Fixture".into(),
            default: false,
            group_id: Some(group.group.id.clone()),
            mixed_port: ports[0],
            http_port: ports[1],
            clash_api_port: ports[2],
            region_preset: RegionPreset::Global,
            ..Setup::default()
        };
        *rt.setups.lock().await = vec![setup.clone()];
        rt.connect_setup(&setup.id).await.unwrap();
        let core = rt.core_for(&setup.id).await;
        let pid = core
            .lock()
            .await
            .child
            .as_ref()
            .and_then(tokio::process::Child::id)
            .unwrap();
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::http(format!("http://127.0.0.1:{}", ports[1])).unwrap())
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        assert_eq!(
            client
                .get("http://fixture.invalid/")
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "exit"
        );
        assert_eq!(first_count.load(Ordering::Relaxed), 1);
        assert_eq!(second_count.load(Ordering::Relaxed), 0);
        rt.select_group_member(group.group.id.clone(), node_fingerprint(&second))
            .await
            .unwrap();
        assert_eq!(
            client
                .get("http://fixture.invalid/")
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "exit"
        );
        assert_eq!(second_count.load(Ordering::Relaxed), 1);
        assert_eq!(
            core.lock()
                .await
                .child
                .as_ref()
                .and_then(tokio::process::Child::id),
            Some(pid)
        );
        rt.connect_setup(&setup.id).await.unwrap();
        assert_eq!(
            core.lock()
                .await
                .child
                .as_ref()
                .and_then(tokio::process::Child::id),
            Some(pid)
        );
        rt.disconnect_setup(&setup.id).await.unwrap();
        first_server.abort();
        second_server.abort();
        exit_server.abort();
        drop(rt);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn fixed_legacy_chain_switches_live_on_xray() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") {
            fixed_legacy_chain_switches_live(binary, CoreType::Xray).await;
        }
    }

    #[tokio::test]
    async fn fixed_legacy_chain_switches_live_on_pattcore() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_PATTCORE") {
            fixed_legacy_chain_switches_live(binary, CoreType::PattCore).await;
        }
    }

    async fn intermediate_group_recovers(binary: std::ffi::OsString, core_type: CoreType) {
        let dir = temp_dir("intermediate-group-recovery");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let failure = Arc::new(AtomicBool::new(false));
        let (first_port, first_count, first_server) =
            fixed_group_vless_forwarder(failure.clone()).await;
        let (second_port, second_count, second_server) =
            fixed_group_vless_forwarder(Arc::new(AtomicBool::new(false))).await;
        let (exit_port, exit_server) = fixed_group_vless_fixture("exit").await;
        let mut first = node("first", "First");
        first.server = "127.0.0.1".into();
        first.port = first_port;
        first.uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        let mut second = first.clone();
        second.id = "second".into();
        second.name = "Second".into();
        second.port = second_port;
        let mut exit_node = first.clone();
        exit_node.id = "exit".into();
        exit_node.port = exit_port;
        let exit_fingerprint = node_fingerprint(&exit_node);
        let mut exit_profile = profile(vec![exit_node]);
        exit_profile.id = "exit-profile".into();
        *rt.profiles.lock().await = vec![profile(vec![first, second]), exit_profile];
        let group = rt
            .create_group("Recovery".into(), GroupKind::UrlTest, vec!["p1".into()])
            .await
            .unwrap();
        {
            let mut settings = rt.settings.lock().await;
            settings.core_type = core_type.clone();
            settings.proxy_mode = ProxyMode::ProxyOnly;
            settings.connection_test_url = "http://fixture.invalid/generate_204".into();
            settings.url_test_interval_secs = 15;
            match core_type {
                CoreType::Xray => {
                    settings.custom_xray_path = Some(binary.to_string_lossy().into_owned())
                }
                CoreType::PattCore => {
                    settings.custom_pattcore_path = Some(binary.to_string_lossy().into_owned())
                }
                _ => unreachable!(),
            }
        }
        let sockets: Vec<_> = (0..3)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        let ports: Vec<_> = sockets
            .iter()
            .map(|s| s.local_addr().unwrap().port())
            .collect();
        drop(sockets);
        let setup = Setup {
            id: "fixture".into(),
            name: "Fixture".into(),
            default: false,
            group_id: Some(group.group.id.clone()),
            mixed_port: ports[0],
            http_port: ports[1],
            clash_api_port: ports[2],
            region_preset: RegionPreset::Global,
            ..Setup::default()
        };
        *rt.setups.lock().await = vec![setup.clone()];
        let graph: RoutingGraph = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "input", "x": 0, "y": 0, "data": { "kind": "setup", "setupId": setup.id } },
                { "id": "recovery", "x": 1, "y": 0, "data": { "kind": "group", "groupId": group.group.id, "name": "Recovery", "groupKind": "urlTest" } },
                { "id": "profile", "x": 0, "y": 1, "data": { "kind": "subscription", "profileId": "p1" } },
                { "id": "exit", "x": 2, "y": 0, "data": { "kind": "server", "profileId": "exit-profile", "fingerprint": exit_fingerprint } }
            ],
            "edges": [
                { "id": "traffic", "source": "input", "sourceHandle": "out", "target": "recovery", "targetHandle": "in", "kind": "traffic" },
                { "id": "member", "source": "profile", "sourceHandle": "pool", "target": "recovery", "targetHandle": "members", "kind": "member" },
                { "id": "next", "source": "recovery", "sourceHandle": "next", "target": "exit", "targetHandle": "in", "kind": "traffic" }
            ]
        })).unwrap();
        *rt.graph.lock().await = graph;
        rt.connect_setup(&setup.id).await.unwrap();
        let core = rt.core_for(&setup.id).await;
        let pid = core
            .lock()
            .await
            .child
            .as_ref()
            .and_then(tokio::process::Child::id)
            .unwrap();
        let controller = crate::health::Control::new_xray(ports[2]);
        assert!(
            controller
                .change("xgroup-recovery", "xgroup-recovery-member-first")
                .await
        );
        tokio::time::timeout(Duration::from_secs(10), async {
            while first_count.load(Ordering::Relaxed) == 0
                || second_count.load(Ordering::Relaxed) == 0
            {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("both complete paths must be probed before failure");
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::http(format!("http://127.0.0.1:{}", ports[1])).unwrap())
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        assert_eq!(
            client
                .get("http://fixture.invalid/")
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "exit"
        );
        let started = std::time::Instant::now();
        failure.store(true, Ordering::Relaxed);
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if controller.current("xgroup-recovery").await.as_deref()
                    == Some("xgroup-recovery-member-second")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("healthy complete standby path should replace the failed entry");
        assert_eq!(
            client
                .get("http://fixture.invalid/")
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "exit"
        );
        assert_eq!(
            core.lock()
                .await
                .child
                .as_ref()
                .and_then(tokio::process::Child::id),
            Some(pid)
        );
        eprintln!(
            "complete-path recovery took {} ms",
            started.elapsed().as_millis()
        );
        // Losing the shared exit must not send traffic around the chain.
        exit_server.abort();
        let direct_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let direct_port = direct_listener.local_addr().unwrap().port();
        let mut direct_accept = tokio::spawn(async move { direct_listener.accept().await });
        let response = client
            .get(format!("http://127.0.0.1:{direct_port}/"))
            .send()
            .await;
        assert!(response.is_err() || !response.unwrap().status().is_success());
        assert!(
            tokio::time::timeout(Duration::from_millis(200), &mut direct_accept)
                .await
                .is_err(),
            "failed chain bypassed to direct"
        );
        direct_accept.abort();
        rt.disconnect_setup(&setup.id).await.unwrap();
        first_server.abort();
        second_server.abort();
        exit_server.abort();
        drop(rt);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn intermediate_group_recovers_on_xray() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") {
            intermediate_group_recovers(binary, CoreType::Xray).await;
        }
    }

    #[tokio::test]
    async fn intermediate_group_recovers_on_pattcore() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_PATTCORE") {
            intermediate_group_recovers(binary, CoreType::PattCore).await;
        }
    }

    async fn fixed_group_switches_live(
        binary: std::ffi::OsString,
        core_type: CoreType,
        legacy: bool,
    ) {
        let dir = temp_dir("fixed-graph-live-switch");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let (first_port, first_server) = fixed_group_vless_fixture("first").await;
        let (second_port, second_server) = fixed_group_vless_fixture("second").await;
        let mut first = node("first", "First");
        first.server = "127.0.0.1".into();
        first.port = first_port;
        first.uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        let mut second = first.clone();
        second.id = "second".into();
        second.name = "Second".into();
        second.port = second_port;
        rt.profiles
            .lock()
            .await
            .push(profile(vec![first, second.clone()]));
        let group = rt
            .create_group("Fixed".into(), GroupKind::Select, vec!["p1".into()])
            .await
            .unwrap();
        {
            let mut settings = rt.settings.lock().await;
            settings.core_type = core_type.clone();
            match core_type {
                CoreType::Xray => {
                    settings.custom_xray_path = Some(binary.to_string_lossy().into_owned())
                }
                CoreType::PattCore => {
                    settings.custom_pattcore_path = Some(binary.to_string_lossy().into_owned())
                }
                _ => unreachable!(),
            }
            settings.proxy_mode = ProxyMode::ProxyOnly;
        }
        let sockets: Vec<_> = (0..3)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        let ports: Vec<_> = sockets
            .iter()
            .map(|s| s.local_addr().unwrap().port())
            .collect();
        drop(sockets);
        let setup = Setup {
            id: "fixture".into(),
            name: "Fixture".into(),
            default: false,
            group_id: Some(group.group.id.clone()),
            mixed_port: ports[0],
            http_port: ports[1],
            clash_api_port: ports[2],
            region_preset: RegionPreset::Global,
            ..Setup::default()
        };
        *rt.setups.lock().await = vec![setup.clone()];
        let graph: RoutingGraph = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "input", "x": 0, "y": 0, "data": { "kind": "setup", "setupId": setup.id } },
                { "id": "fixed", "x": 1, "y": 0, "data": { "kind": "group", "groupId": group.group.id, "name": "Fixed", "groupKind": "select" } },
                { "id": "profile", "x": 0, "y": 1, "data": { "kind": "subscription", "profileId": "p1" } }
            ],
            "edges": [
                { "id": "traffic", "source": "input", "sourceHandle": "out", "target": "fixed", "targetHandle": "in", "kind": "traffic" },
                { "id": "member", "source": "profile", "sourceHandle": "pool", "target": "fixed", "targetHandle": "members", "kind": "member" }
            ]
        })).unwrap();
        if !legacy {
            *rt.graph.lock().await = graph;
        } else {
            *rt.graph.lock().await = RoutingGraph::default();
        }
        let balancer_tag = if legacy {
            format!("bal-{}", group.group.id)
        } else {
            "xgroup-fixed".to_string()
        };
        let selected_tag = if legacy {
            format!("g-{}-00000006-second", group.group.id)
        } else {
            "xgroup-fixed-member-00000006-second".to_string()
        };
        rt.connect_setup(&setup.id).await.unwrap();
        let core = rt.core_for(&setup.id).await;
        let original_pid = core
            .lock()
            .await
            .child
            .as_ref()
            .and_then(tokio::process::Child::id)
            .unwrap();
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::http(format!("http://127.0.0.1:{}", ports[1])).unwrap())
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        assert_eq!(
            client
                .get("http://fixture.invalid/")
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "first"
        );
        // Keep an HTTP response in flight while changing the selected member.
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut existing = tokio::net::TcpStream::connect(("127.0.0.1", ports[1]))
            .await
            .unwrap();
        existing.write_all(b"GET http://fixture.invalid/hold HTTP/1.1\r\nHost: fixture.invalid\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") {
            header.push(
                tokio::time::timeout(Duration::from_secs(3), existing.read_u8())
                    .await
                    .unwrap()
                    .unwrap(),
            );
            assert!(header.len() < 8192);
        }
        let mut first_half = [0u8; 5];
        existing.read_exact(&mut first_half).await.unwrap();
        assert_eq!(&first_half, b"first");
        rt.select_group_member(group.group.id.clone(), node_fingerprint(&second))
            .await
            .unwrap();
        let mut second_half = [0u8; 5];
        tokio::time::timeout(
            Duration::from_secs(3),
            existing.read_exact(&mut second_half),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            &second_half, b"later",
            "an established response was interrupted by the switch"
        );
        assert_eq!(
            client
                .get("http://fixture.invalid/")
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "second"
        );
        let state = core.lock().await;
        assert_eq!(state.connection.status, ConnectionStatus::Connected);
        assert_eq!(
            state.child.as_ref().and_then(tokio::process::Child::id),
            Some(original_pid)
        );
        drop(state);
        let controller = crate::health::Control::new_xray(ports[2]);
        assert_eq!(
            controller.current(&balancer_tag).await.as_deref(),
            Some(selected_tag.as_str())
        );
        // Reapplying the unchanged graph must retain the same process and choice.
        rt.connect_setup(&setup.id).await.unwrap();
        assert_eq!(
            core.lock()
                .await
                .child
                .as_ref()
                .and_then(tokio::process::Child::id),
            Some(original_pid)
        );
        assert_eq!(
            controller.current(&balancer_tag).await.as_deref(),
            Some(selected_tag.as_str())
        );
        // A broken override must never send the request directly to its target.
        let direct_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let direct_port = direct_listener.local_addr().unwrap().port();
        assert!(controller.change(&balancer_tag, "missing-outbound").await);
        let mut direct_accept = tokio::spawn(async move { direct_listener.accept().await });
        let result = client
            .get(format!("http://127.0.0.1:{direct_port}/"))
            .send()
            .await;
        assert!(result.is_err() || !result.unwrap().status().is_success());
        assert!(
            tokio::time::timeout(Duration::from_millis(200), &mut direct_accept)
                .await
                .is_err(),
            "failed Group bypassed to direct"
        );
        direct_accept.abort();
        rt.disconnect_setup(&setup.id).await.unwrap();
        first_server.abort();
        second_server.abort();
        drop(rt);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn fixed_graph_group_switches_live_on_xray() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") {
            fixed_group_switches_live(binary, CoreType::Xray, false).await;
        }
    }

    #[tokio::test]
    async fn fixed_graph_group_switches_live_on_pattcore() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_PATTCORE") {
            fixed_group_switches_live(binary, CoreType::PattCore, false).await;
        }
    }

    #[tokio::test]
    async fn fixed_legacy_group_switches_live_on_xray() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") {
            fixed_group_switches_live(binary, CoreType::Xray, true).await;
        }
    }

    #[tokio::test]
    async fn fixed_legacy_group_switches_live_on_pattcore() {
        if let Some(binary) = std::env::var_os("LUMINA_TEST_PATTCORE") {
            fixed_group_switches_live(binary, CoreType::PattCore, true).await;
        }
    }

    #[tokio::test]
    async fn manual_sing_box_switch_can_return_to_auto() {
        let Some(binary) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let dir = temp_dir("sing-box-auto-manual-auto");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let mut setup = rt.default_setup().await.unwrap();
        setup.mixed_port = free_port(&[]).unwrap();
        setup.http_port = setup.mixed_port;
        setup.clash_api_port = free_port(&[setup.mixed_port]).unwrap();
        setup.profile_id = Some("p1".into());
        *rt.setups.lock().await = vec![setup.clone()];
        let mut test_profile = profile(vec![node("n1", "First"), node("n2", "Second")]);
        for node in &mut test_profile.nodes {
            node.uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
            node.server = "127.0.0.1".into();
            node.port = 1;
        }
        test_profile.active_node_id = Some("n1".into());
        rt.profiles.lock().await.push(test_profile);
        {
            let mut settings = rt.settings.lock().await;
            settings.core_type = CoreType::SingBox;
            settings.custom_core_path = Some(binary.to_string_lossy().into_owned());
            settings.proxy_mode = ProxyMode::ProxyOnly;
            settings.connection_test_url = "http://127.0.0.1:1/".into();
            settings.auto_select = true;
        }
        rt.connect_setup(&setup.id).await.unwrap();
        let core = rt.default_core().await;
        let controller = || async {
            let state = core.lock().await;
            crate::health::Control::new(state.clash_api_port, state.clash_secret.clone().unwrap())
        };
        let control = controller().await;
        let pid = core.lock().await.child.as_ref().unwrap().id();
        assert_eq!(control.current("proxy").await.as_deref(), Some("auto"));
        rt.select_proxy_node("p1".into(), "n2".into())
            .await
            .unwrap();
        assert_eq!(core.lock().await.child.as_ref().unwrap().id(), pid);
        assert_eq!(control.current("proxy").await.as_deref(), Some("node-n2"));
        rt.select_proxy_node("p1".into(), "auto".into())
            .await
            .unwrap();
        assert_eq!(
            controller().await.current("proxy").await.as_deref(),
            Some("auto")
        );
        let mut moved = rt.default_setup().await.unwrap();
        let next_port = free_port(&[setup.clash_api_port, setup.mixed_port]).unwrap();
        moved.mixed_port = next_port;
        rt.update_setup(moved).await.unwrap();
        assert_eq!(
            core.lock().await.active_http_listener().unwrap().port(),
            next_port
        );
        assert_eq!(rt.storage.load_setups()[0].http_port, next_port);
        rt.disconnect_setup(&setup.id).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn subscription_changes_resync_dashboards_and_reject_stale_choices() {
        let dir = temp_dir("refresh-choices");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let url = "https://example.com/sub".to_string();
        let mut saved = profile(vec![node("old", "First")]);
        saved.url = Some(url.clone());
        saved.active_node_id = Some("old".into());
        rt.profiles.lock().await.push(saved);
        let mut events = rt.events.subscribe();

        let unchanged = rt
            .apply_subscription(
                "p1".into(),
                url.clone(),
                vec![node("same", "First")],
                None,
                0,
            )
            .await
            .unwrap();
        assert_eq!(unchanged.nodes[0].id, "old");
        assert!(events.try_recv().is_err());

        let mut replacement = node("new", "First");
        replacement.port = 8443;
        rt.apply_subscription("p1".into(), url, vec![replacement], None, 0)
            .await
            .unwrap();
        assert!(matches!(events.try_recv(), Ok(LuminaEvent::Resync)));
        let error = rt
            .select_proxy_node("p1".into(), "old".into())
            .await
            .unwrap_err();
        assert_eq!(error, "Node not found");
        assert_eq!(
            rt.storage.load_profiles()[0].active_node_id.as_deref(),
            Some("new")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn incompatible_manual_servers_never_replace_a_saved_choice() {
        let dir = temp_dir("reject-unsupported-manual-server");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let mut hy = node("hy", "QUIC 1");
        hy.protocol = ProxyProtocol::Hysteria2;
        let mut tuic = node("tuic", "QUIC 2");
        tuic.protocol = ProxyProtocol::Tuic;
        rt.profiles
            .lock()
            .await
            .push(profile(vec![hy, tuic, node("ok", "Working")]));
        for engine in [CoreType::Xray, CoreType::PattCore] {
            rt.settings.lock().await.core_type = engine;
            rt.select_proxy_node("p1".into(), "ok".into())
                .await
                .unwrap();
            for id in ["hy", "tuic"] {
                let error = rt
                    .select_proxy_node("p1".into(), id.into())
                    .await
                    .unwrap_err();
                assert!(error.contains("sing-box"));
                assert_eq!(
                    rt.storage.load_profiles()[0].active_node_id.as_deref(),
                    Some("ok")
                );
                assert!(!rt.settings.lock().await.auto_select);
            }
        }
        rt.settings.lock().await.core_type = CoreType::SingBox;
        rt.select_proxy_node("p1".into(), "hy".into())
            .await
            .unwrap();
        assert_eq!(
            rt.storage.load_profiles()[0].active_node_id.as_deref(),
            Some("hy")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn rejected_route_changes_leave_the_live_and_saved_source_alone() {
        let dir = temp_dir("failed-source-change");
        let (rt, group) = runtime_with_group(dir.clone()).await;
        rt.set_active_group(Some(group.clone())).await.unwrap();
        let before = rt.settings.lock().await.auto_select;
        assert!(rt
            .select_proxy_node("p1".into(), "missing".into())
            .await
            .is_err());
        assert!(rt
            .select_proxy_node("gone".into(), "auto".into())
            .await
            .is_err());
        let core = rt.default_core().await;
        {
            let mut state = core.lock().await;
            state.connection.status = ConnectionStatus::Connected;
            state.connection.active_group_id = Some(group.clone());
        }
        // The fixture has no installed core so preflight must fail.
        assert!(rt
            .select_proxy_node("p1".into(), "n1".into())
            .await
            .is_err());
        assert_eq!(rt.settings.lock().await.auto_select, before);
        assert_eq!(
            rt.default_setup().await.unwrap().group_id,
            Some(group.clone())
        );
        assert_eq!(rt.storage.load_setups()[0].group_id, Some(group.clone()));
        assert_eq!(core.lock().await.connection.active_group_id, Some(group));
        assert_eq!(rt.profiles.lock().await[0].active_node_id, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn failed_listener_and_mode_changes_do_not_replace_saved_settings() {
        let dir = temp_dir("failed-endpoint");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let saved = rt.default_setup().await.unwrap();
        let mut setup = saved.clone();
        setup.mixed_port = 29999;
        rt.default_core().await.lock().await.connection.status = ConnectionStatus::Connected;
        assert!(rt.update_setup(setup).await.is_err());
        assert_eq!(rt.storage.load_setups()[0].mixed_port, saved.mixed_port);
        assert_eq!(
            rt.default_setup().await.unwrap().mixed_port,
            saved.mixed_port
        );

        let mut settings = rt.settings.lock().await.clone();
        let previous = settings.proxy_mode.clone();
        settings.proxy_mode = ProxyMode::Tun;
        assert!(rt.save_settings(settings).await.is_err());
        assert_eq!(rt.settings.lock().await.proxy_mode, previous);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn failed_group_switch_restores_the_saved_selection() {
        let dir = temp_dir("failed-group-switch");
        let (rt, group_id) = runtime_with_group(dir.clone()).await;
        rt.set_active_group(Some(group_id.clone())).await.unwrap();
        let setup = rt.default_setup().await.unwrap();
        let core = rt.core_for(&setup.id).await;
        core.lock().await.connection.status = ConnectionStatus::Connected;
        let fingerprint = node_fingerprint(&rt.profiles.lock().await[0].nodes[0]);
        assert!(rt
            .select_group_member(group_id.clone(), fingerprint)
            .await
            .is_err());
        let group = rt
            .groups
            .lock()
            .await
            .iter()
            .find(|group| group.id == group_id)
            .unwrap()
            .clone();
        assert!(group.active_fingerprint.is_none());
        assert!(!group.manual_override);
        let persisted = rt.storage.load_groups();
        assert!(persisted
            .iter()
            .find(|group| group.id == group_id)
            .unwrap()
            .active_fingerprint
            .is_none());
        drop(core);
        drop(rt);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_tunnel_closed_on_purpose_stays_closed() {
        let dir = temp_dir("disconnect");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let setup = rt.setup_list().await.first().cloned().unwrap();

        rt.set_setup_connected(&setup.id, true).await;
        rt.disconnect().await.unwrap();

        assert!(rt.connected_setups.lock().await.is_empty());
        assert!(rt.storage.load_state().connected_setups.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_state_survives_the_shutdown_of_the_app() {
        let dir = temp_dir("shutdown");
        let (rt, group_id) = runtime_with_group(dir.clone()).await;
        let setup = rt.setup_list().await.first().cloned().unwrap();

        // The tunnel runs through the group.
        rt.set_active_group(Some(group_id.clone())).await.unwrap();
        rt.set_setup_connected(&setup.id, true).await;

        // The app goes away.
        rt.shutdown().await.unwrap();

        // The groups and the setups are on disk.
        let groups = rt.storage.load_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "AUTO");
        let setups = rt.storage.load_setups();
        assert_eq!(setups[0].group_id.as_deref(), Some(group_id.as_str()));

        // The setup that was up is remembered, so it comes back up.
        let state = rt.storage.load_state();
        assert_eq!(state.connected_setups, vec![setup.id.clone()]);
        assert!(state.was_connected);
        assert_eq!(state.active_group_id.as_deref(), Some(group_id.as_str()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_setups_that_were_up_come_back_after_a_restart() {
        let dir = temp_dir("restart");
        let (rt, group_id) = runtime_with_group(dir.clone()).await;
        let setup = rt.setup_list().await.first().cloned().unwrap();

        rt.set_active_group(Some(group_id.clone())).await.unwrap();
        rt.set_setup_connected(&setup.id, true).await;
        rt.shutdown().await.unwrap();
        drop(rt);

        // The service starts again.
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let connected = rt.connected_setups.lock().await.clone();
        assert!(connected.contains(&setup.id));
        // The group the tunnel ran through is still bound to the setup.
        let setups = rt.setup_list().await;
        assert_eq!(setups[0].group_id.as_deref(), Some(group_id.as_str()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn due_group_runs_tracks_subscription_refresh_separately_and_includes_hop_groups() {
        let dir = temp_dir("due-groups");
        let (rt, main_gid) = runtime_with_group(dir.clone()).await;
        let hop = rt
            .create_group("HOP".into(), GroupKind::UrlTest, vec!["p1".into()])
            .await
            .unwrap();
        let hop_gid = hop.group.id;

        // Bind main group to default setup, and have main group use hop_gid as unblocker.
        rt.set_active_group(Some(main_gid.clone())).await.unwrap();
        rt.save_group_chain(
            main_gid.clone(),
            ChainConfig {
                status: ChainStatus::Unblocker,
                extra_security_mode: ChainMode::Warp,
                extra_security_profile_id: None,
                unblocker_mode: ChainMode::Profile,
                unblocker_profile_id: Some(format!("group:{hop_gid}")),
            },
        )
        .await
        .unwrap();
        let _ = rt.reset_graph().await;

        // When no setup is connected, neither group is due to auto-update.
        {
            let mut groups = rt.groups.lock().await;
            let g = groups.iter_mut().find(|g| g.id == hop_gid).unwrap();
            g.auto.enabled = true;
            g.auto.test_minutes = 60;
            g.auto.update_hours = 6;
        }
        assert!(rt.due_group_runs().await.is_empty());

        // Mark default setup as connected: now the groups on its path are active.
        let default_sid = rt.default_setup().await.unwrap().id;
        rt.set_setup_connected(&default_sid, true).await;

        let hop_setups = rt.setups_using_group_as_hop(&hop_gid).await;
        assert_eq!(hop_setups.len(), 1);

        // Enable auto-management on hop_gid with test_minutes=60 and update_hours=6.
        // Simulate last_run_at 65m ago, last_update_at 7h ago -> both test and refresh are due.
        let now = Utc::now();
        {
            let mut groups = rt.groups.lock().await;
            let g = groups.iter_mut().find(|g| g.id == hop_gid).unwrap();
            g.auto.enabled = true;
            g.auto.test_minutes = 60;
            g.auto.update_hours = 6;
            g.last_run_at = Some((now - chrono::Duration::minutes(65)).to_rfc3339());
            g.last_update_at = Some((now - chrono::Duration::hours(7)).to_rfc3339());
        }
        let due = rt.due_group_runs().await;
        assert!(due.contains(&(hop_gid.clone(), true)));

        // If last_update_at was 2h ago, test is due but refresh is false.
        {
            let mut groups = rt.groups.lock().await;
            let g = groups.iter_mut().find(|g| g.id == hop_gid).unwrap();
            g.last_update_at = Some((now - chrono::Duration::hours(2)).to_rfc3339());
        }
        let due = rt.due_group_runs().await;
        assert!(due.contains(&(hop_gid, false)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn invalid_graph_apply_preserves_the_saved_graph_and_setup() {
        let dir = temp_dir("invalid-graph-keeps-live");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let setup = rt.create_setup("Live".into(), None, None).await.unwrap();
        let graph = rt.get_graph().await;
        let mut draft = graph.clone();
        draft.edges.push(crate::graph::GraphEdge {
            id: "broken".into(),
            source: "missing".into(),
            target: "absent".into(),
            source_handle: "out".into(),
            target_handle: "in".into(),
            kind: GraphEdgeKind::Traffic,
        });
        let result = rt.save_graph(draft, true).await.unwrap();
        assert!(result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == "error"));
        assert_eq!(rt.get_graph().await.edges.len(), graph.edges.len());
        assert_eq!(
            rt.get_editor_graph().await.edges.last().unwrap().id,
            "broken"
        );
        assert!(rt.setup_by_id(&setup.setup.id).await.is_some());
        let reopened = LuminaRuntime::init(dir.clone()).unwrap();
        assert_eq!(
            reopened.get_editor_graph().await.edges.len(),
            graph.edges.len() + 1
        );
        let result = reopened.save_graph(graph.clone(), true).await.unwrap();
        assert!(!result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == "error"));
        assert!(reopened.storage.load_graph_draft().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn save_graph_deletes_orphaned_setups_not_on_canvas() {
        let dir = temp_dir("orphan-setups");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let extra1 = rt.create_setup("Extra 1".into(), None, None).await.unwrap();
        let extra2 = rt.create_setup("Extra 2".into(), None, None).await.unwrap();
        assert_eq!(rt.setup_list().await.len(), 3);

        let default_setup = rt.default_setup().await.unwrap();
        let graph = RoutingGraph {
            version: 1,
            nodes: vec![crate::graph::GraphNode {
                id: format!("setup-{}", extra1.setup.id),
                x: 60.0,
                y: 60.0,
                width: None,
                height: None,
                parent_id: None,
                data: GraphNodeData::Setup {
                    setup_id: extra1.setup.id.clone(),
                    label: Some(extra1.setup.name.clone()),
                    listen_host: Some(extra1.setup.listen_host.clone()),
                    mixed_port: Some(extra1.setup.mixed_port),
                    http_port: Some(extra1.setup.http_port),
                },
            }],
            edges: vec![],
        };

        let res = rt.save_graph(graph, false).await.unwrap();
        assert!(res.diagnostics.is_empty());
        let remaining = rt.setup_list().await;
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().any(|s| s.id == default_setup.id));
        assert!(remaining.iter().any(|s| s.id == extra1.setup.id));
        assert!(!remaining.iter().any(|s| s.id == extra2.setup.id));

        // Saving an empty canvas removes all non-default setups while preserving default_setup.
        let empty_graph = RoutingGraph {
            version: 1,
            nodes: vec![],
            edges: vec![],
        };
        rt.save_graph(empty_graph, false).await.unwrap();
        let remaining_after_clear = rt.setup_list().await;
        assert_eq!(remaining_after_clear.len(), 1);
        assert!(remaining_after_clear
            .iter()
            .any(|s| s.id == default_setup.id));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn failed_live_graph_apply_restores_the_previous_graph_and_listener() {
        let Some(binary) = std::env::var_os("LUMINA_TEST_SING_BOX") else {
            return;
        };
        let dir = temp_dir("failed-graph-apply-rolls-back");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let setup = rt
            .create_setup("Live setup".into(), None, None)
            .await
            .unwrap();
        let proxy = node("proxy-1", "Proxy");
        rt.profiles.lock().await.push(profile(vec![proxy.clone()]));
        {
            let mut settings = rt.settings.lock().await;
            settings.core_type = CoreType::SingBox;
            settings.custom_core_path = Some(binary.to_string_lossy().into_owned());
            settings.proxy_mode = ProxyMode::ProxyOnly;
        }

        let input = GraphNode {
            id: "input-live".into(),
            x: 0.0,
            y: 0.0,
            width: None,
            height: None,
            parent_id: None,
            data: GraphNodeData::Setup {
                setup_id: setup.setup.id.clone(),
                label: None,
                listen_host: Some("127.0.0.1".into()),
                mixed_port: Some(setup.setup.mixed_port),
                http_port: Some(setup.setup.http_port),
            },
        };
        let server = GraphNode {
            id: "server-live".into(),
            x: 200.0,
            y: 0.0,
            width: None,
            height: None,
            parent_id: None,
            data: GraphNodeData::Server {
                profile_id: "p1".into(),
                fingerprint: node_fingerprint(&proxy),
                label: None,
            },
        };
        let mut graph = RoutingGraph {
            version: 1,
            nodes: vec![input, server],
            edges: vec![crate::graph::GraphEdge {
                id: "traffic-live".into(),
                source: "input-live".into(),
                target: "server-live".into(),
                source_handle: "out".into(),
                target_handle: "in".into(),
                kind: GraphEdgeKind::Traffic,
            }],
        };
        rt.save_graph(graph.clone(), false).await.unwrap();
        rt.connect_setup(&setup.setup.id).await.unwrap();
        let previous = rt.get_graph().await;
        let core = rt.core_for(&setup.setup.id).await;
        let blocked_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let blocked_port = blocked_listener.local_addr().unwrap().port();
        let Some(input) = graph.nodes.iter_mut().find(|node| node.id == "input-live") else {
            unreachable!();
        };
        if let GraphNodeData::Setup { mixed_port, .. } = &mut input.data {
            *mixed_port = Some(blocked_port);
        }

        let result = rt.save_graph(graph, true).await.unwrap();
        assert_eq!(
            serde_json::to_value(&result.graph).unwrap(),
            serde_json::to_value(&previous).unwrap(),
            "a failed apply must return the graph that is still serving traffic"
        );
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == "error"
                && diagnostic
                    .message
                    .contains("could not apply the saved graph")
        }));
        assert_eq!(
            serde_json::to_value(rt.storage.load_graph().unwrap()).unwrap(),
            serde_json::to_value(&previous).unwrap(),
            "the rejected graph must not become the graph loaded after restart"
        );
        assert_eq!(
            rt.setup_by_id(&setup.setup.id).await.unwrap().mixed_port,
            setup.setup.mixed_port
        );
        let mut state = core.lock().await;
        assert_eq!(state.connection.status, ConnectionStatus::Connected);
        assert!(state
            .child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None))));
        drop(state);
        assert!(
            tokio::net::TcpStream::connect(("127.0.0.1", setup.setup.mixed_port))
                .await
                .is_ok()
        );
        drop(blocked_listener);
        rt.disconnect_setup(&setup.setup.id).await.unwrap();
        drop(rt);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn save_graph_deletes_orphaned_groups_not_on_canvas() {
        let dir = temp_dir("orphan-groups");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let g1 = rt
            .create_group("Group 1".into(), GroupKind::UrlTest, vec![])
            .await
            .unwrap();
        let g2 = rt
            .create_group("Group 2".into(), GroupKind::UrlTest, vec![])
            .await
            .unwrap();
        assert_eq!(rt.groups.lock().await.len(), 2);

        let graph = RoutingGraph {
            version: 1,
            nodes: vec![crate::graph::GraphNode {
                id: "group-1".into(),
                x: 60.0,
                y: 60.0,
                width: None,
                height: None,
                parent_id: None,
                data: GraphNodeData::Group {
                    group_id: Some(g1.group.id.clone()),
                    name: g1.group.name.clone(),
                    group_kind: GroupKind::UrlTest,
                    active_fingerprint: None,
                },
            }],
            edges: vec![],
        };

        rt.save_graph(graph, false).await.unwrap();
        let remaining = rt.groups.lock().await.clone();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, g1.group.id);
        assert!(!remaining.iter().any(|g| g.id == g2.group.id));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_proxy_of_lumina_is_recognised_even_after_the_ports_changed() {
        // The port of the setup comes first: it is the one that is live.
        let owners = LuminaRuntime::proxy_owner_candidates(10709, None);
        assert_eq!(owners, vec![("127.0.0.1".to_string(), 10709)]);

        // The address Lumina wrote down comes second. The ports of a setup can
        // change while the proxy is set, and the address that was taken is
        // the one that has to be given back.
        let applied = AppliedProxy {
            host: "127.0.0.1".into(),
            http_port: 12335,
            socks_port: 12334,
        };
        let owners = LuminaRuntime::proxy_owner_candidates(10709, Some(&applied));
        assert_eq!(
            owners,
            vec![
                ("127.0.0.1".to_string(), 10709),
                ("127.0.0.1".to_string(), 12335),
            ]
        );

        // The same address is not written down twice.
        let owners = LuminaRuntime::proxy_owner_candidates(12335, Some(&applied));
        assert_eq!(owners, vec![("127.0.0.1".to_string(), 12335)]);
    }

    #[tokio::test]
    async fn the_address_lumina_took_is_remembered() {
        let dir = temp_dir("applied-proxy");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        assert!(rt.applied_proxy.lock().await.is_none());

        // The address Lumina writes down is the proof that the proxy of the
        // machine belongs to it, so it has to survive a restart.
        let applied = AppliedProxy {
            host: "127.0.0.1".into(),
            http_port: 12335,
            socks_port: 12334,
        };
        *rt.applied_proxy.lock().await = Some(applied.clone());
        rt.storage.save_applied_proxy(Some(&applied)).unwrap();
        drop(rt);

        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        assert_eq!(rt.applied_proxy.lock().await.as_ref(), Some(&applied));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_setup_uses_one_shared_port_for_socks_and_http() {
        let dir = temp_dir("shared-port");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let setup = rt.default_setup().await.unwrap();
        assert_eq!(setup.mixed_port, setup.http_port);
        for reserved in [setup.mixed_port, setup.clash_api_port] {
            assert!(rt
                .create_setup("Collision".into(), Some(reserved), None)
                .await
                .is_err());
        }

        let other = rt
            .create_setup("Other".into(), None, None)
            .await
            .unwrap()
            .setup;
        assert_eq!(other.mixed_port, other.http_port);
        assert_ne!(other.mixed_port, setup.mixed_port);

        for reserved in [setup.mixed_port, setup.clash_api_port, other.mixed_port] {
            let mut colliding = other.clone();
            colliding.clash_api_port = reserved;
            assert!(rt.update_setup(colliding).await.is_err());
        }
        let mut colliding = other.clone();
        colliding.mixed_port = setup.mixed_port;
        colliding.http_port = setup.mixed_port;
        let err = rt.update_setup(colliding).await.unwrap_err();
        assert!(err.contains(&setup.mixed_port.to_string()));
        assert!(err.contains("already used"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_lan_report_says_where_the_proxy_really_listens() {
        let dir = temp_dir("lan-share");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();

        // A setup that asks for the network, while the sharing with the
        // network is off: the core keeps the loopback, and the report has to
        // say so, or the code that is handed out points at a port nobody
        // listens on.
        let setup = rt.setup_list().await.first().cloned().unwrap();
        let mut wanted = setup.clone();
        wanted.listen_host = "0.0.0.0".to_string();
        rt.update_setup(wanted).await.unwrap();

        let info = rt.get_lan_share_info(None).await.unwrap();
        assert!(
            !info.allow_lan,
            "the proxy is not open to the network while the sharing is off"
        );
        assert_eq!(info.listen_host, "127.0.0.1");
        assert!(info.socks_uri.starts_with("socks5://127.0.0.1:"));

        // With the sharing on, the setup listens where it asks to.
        let mut settings = rt.settings.lock().await.clone();
        settings.allow_lan = true;
        rt.save_settings(settings).await.unwrap();

        let info = rt.get_lan_share_info(None).await.unwrap();
        assert!(info.allow_lan, "the proxy is open to the network");
        assert_eq!(info.listen_host, "0.0.0.0");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn automatic_recovery_group_views_reflect_live_core_selection() {
        let dir = temp_dir("auto-group-live-view");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();
        let first = node("first", "First");
        let mut second = node("second", "Second");
        second.port = 8443;
        *rt.profiles.lock().await = vec![profile(vec![first.clone(), second.clone()])];

        let group = rt
            .create_group("Group 6".into(), GroupKind::UrlTest, vec!["p1".into()])
            .await
            .unwrap();
        let gid = group.group.id.clone();

        // While disconnected with no manual preference, no server is active yet.
        assert!(group.servers.iter().all(|server| !server.active));

        let setup = rt.setup_list().await.first().cloned().unwrap();
        let core = rt.core_for(&setup.id).await;
        {
            let mut state = core.lock().await;
            state.connection.status = ConnectionStatus::Connected;
            state.configured_nodes.insert("first".into());
            state.configured_nodes.insert("second".into());
            state.set_applied_config_for_test(serde_json::json!({
                "outbounds": [{
                    "type": "selector",
                    "tag": group_tag(&gid),
                    "default": "node-first",
                    "outbounds": ["node-first", "node-second"]
                }]
            }));
        }

        let view = rt.group_view(&gid).await.unwrap();
        let active: Vec<&str> = view
            .servers
            .iter()
            .filter(|server| server.active)
            .map(|server| server.node_id.as_str())
            .collect();
        assert_eq!(active, vec!["first"]);
        assert!(!view.needs_reconnect);

        // Once the health supervisor fails over to another member, group_views reflects it.
        core.lock()
            .await
            .live_choices
            .insert(group_tag(&gid), "node-second".into());
        let view = rt.group_view(&gid).await.unwrap();
        let active: Vec<&str> = view
            .servers
            .iter()
            .filter(|server| server.active)
            .map(|server| server.node_id.as_str())
            .collect();
        assert_eq!(active, vec!["second"]);
        assert!(!view.needs_reconnect);

        // Chained canvas nodes (`group-node-<id>`) also resolve back to the Group.
        *rt.graph.lock().await = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "grp-node", "x": 0, "y": 0, "data": { "kind": "group", "groupId": gid, "name": "Group 6", "groupKind": "urlTest" } }
            ],
            "edges": []
        })).unwrap();
        {
            let mut state = core.lock().await;
            state.live_choices.clear();
            state.set_applied_config_for_test(serde_json::json!({
                "outbounds": [{
                    "type": "selector",
                    "tag": "group-node-grp-node",
                    "default": "gm-grp-node-first",
                    "outbounds": ["gm-grp-node-first", "gm-grp-node-second"]
                }]
            }));
            state
                .live_choices
                .insert("group-node-grp-node".into(), "gm-grp-node-second".into());
        }
        let view = rt.group_view(&gid).await.unwrap();
        let active: Vec<&str> = view
            .servers
            .iter()
            .filter(|server| server.active)
            .map(|server| server.node_id.as_str())
            .collect();
        assert_eq!(active, vec!["second"]);

        drop(rt);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn chained_groups_use_upstream_group_to_test_and_connect_on_xray() {
        let Some(binary) = std::env::var_os("LUMINA_TEST_XRAY") else {
            return;
        };
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = temp_dir("xray-chained-groups");
        let rt = LuminaRuntime::init(dir.clone()).unwrap();

        // Direct HTTP 204 server so upstream Group 6 can pass connectivity probes through up2.
        let probe_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let probe_port = probe_listener.local_addr().unwrap().port();
        let probe_server = tokio::spawn(async move {
            while let Ok((mut sock, _)) = probe_listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock
                        .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                        .await;
                });
            }
        });

        let (up1_port, _up1_count, up1_server) =
            fixed_group_vless_forwarder(Arc::new(AtomicBool::new(true))).await;
        let (up2_port, up2_count, up2_server) =
            fixed_group_vless_forwarder(Arc::new(AtomicBool::new(false))).await;
        let dead_down_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_down_port = dead_down_listener.local_addr().unwrap().port();
        drop(dead_down_listener);
        let (down2_port, down2_server) = fixed_group_vless_fixture("chained-ok").await;

        let mut up1 = node("up1", "Up Dead");
        up1.server = "127.0.0.1".into();
        up1.port = up1_port;
        up1.uuid_or_password = "37ec4a68-c6fa-4a16-8dad-6e1033d2bb80".into();
        let mut up2 = up1.clone();
        up2.id = "up2".into();
        up2.name = "Up Alive".into();
        up2.port = up2_port;

        let mut down1 = up1.clone();
        down1.id = "down1".into();
        down1.name = "Down Dead".into();
        down1.port = dead_down_port;
        let mut down2 = up1.clone();
        down2.id = "down2".into();
        down2.name = "Down Alive".into();
        down2.port = down2_port;

        let mut p_up = profile(vec![up1, up2]);
        p_up.id = "p-up".into();
        let mut p_down = profile(vec![down1, down2]);
        p_down.id = "p-down".into();
        *rt.profiles.lock().await = vec![p_up, p_down];

        let g_up = rt
            .create_group("Group 6".into(), GroupKind::UrlTest, vec!["p-up".into()])
            .await
            .unwrap();
        let g_down = rt
            .create_group("Group 7".into(), GroupKind::UrlTest, vec!["p-down".into()])
            .await
            .unwrap();

        {
            let mut settings = rt.settings.lock().await;
            settings.core_type = CoreType::Xray;
            settings.proxy_mode = ProxyMode::ProxyOnly;
            settings.connection_test_url = format!("http://127.0.0.1:{probe_port}/generate_204");
            settings.custom_xray_path = Some(binary.to_string_lossy().into_owned());
        }

        let sockets: Vec<_> = (0..3)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        let ports: Vec<_> = sockets
            .iter()
            .map(|s| s.local_addr().unwrap().port())
            .collect();
        drop(sockets);
        let setup = Setup {
            id: "chained-setup".into(),
            name: "Chained".into(),
            default: false,
            group_id: None,
            mixed_port: ports[0],
            http_port: ports[1],
            clash_api_port: ports[2],
            region_preset: RegionPreset::Global,
            ..Setup::default()
        };
        *rt.setups.lock().await = vec![setup.clone()];

        let graph: RoutingGraph = serde_json::from_value(serde_json::json!({
            "version": 1,
            "nodes": [
                { "id": "input", "x": 0, "y": 0, "data": { "kind": "setup", "setupId": setup.id } },
                { "id": "g6", "x": 1, "y": 0, "data": { "kind": "group", "groupId": g_up.group.id, "name": "Group 6", "groupKind": "urlTest" } },
                { "id": "g7", "x": 2, "y": 0, "data": { "kind": "group", "groupId": g_down.group.id, "name": "Group 7", "groupKind": "urlTest" } },
                { "id": "s-up", "x": 1, "y": 1, "data": { "kind": "subscription", "profileId": "p-up" } },
                { "id": "s-down", "x": 2, "y": 1, "data": { "kind": "subscription", "profileId": "p-down" } }
            ],
            "edges": [
                { "id": "e1", "source": "input", "sourceHandle": "out", "target": "g6", "targetHandle": "in", "kind": "traffic" },
                { "id": "e2", "source": "g6", "sourceHandle": "next", "target": "g7", "targetHandle": "in", "kind": "traffic" },
                { "id": "e3", "source": "s-up", "sourceHandle": "pool", "target": "g6", "targetHandle": "members", "kind": "member" },
                { "id": "e4", "source": "s-down", "sourceHandle": "pool", "target": "g7", "targetHandle": "members", "kind": "member" }
            ]
        }))
        .unwrap();
        *rt.graph.lock().await = graph;

        rt.connect_setup(&setup.id).await.unwrap();

        tokio::time::timeout(Duration::from_secs(12), async {
            loop {
                let v_up = rt.group_view(&g_up.group.id).await.unwrap();
                let v_down = rt.group_view(&g_down.group.id).await.unwrap();
                let up_ok = v_up.servers.iter().any(|s| s.active && s.node_id == "up2");
                let down_ok = v_down.servers.iter().any(|s| s.active && s.node_id == "down2");
                if up_ok && down_ok {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        })
        .await
        .expect("both upstream and downstream groups should select working members");

        let hits_before = up2_count.load(Ordering::Relaxed);
        assert!(hits_before > 0, "downstream probes must traverse upstream up2");

        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::http(format!("http://127.0.0.1:{}", ports[1])).unwrap())
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        let body = client
            .get(format!("http://127.0.0.1:{probe_port}/"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(body, "chained-ok");
        assert!(
            up2_count.load(Ordering::Relaxed) > hits_before,
            "live traffic must pass through upstream up2"
        );

        rt.disconnect_setup(&setup.id).await.unwrap();
        probe_server.abort();
        up1_server.abort();
        up2_server.abort();
        down2_server.abort();
        drop(rt);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
