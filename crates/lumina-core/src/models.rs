use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProxyProtocol {
    Vless,
    Vmess,
    Trojan,
    Shadowsocks,
    Hysteria2,
    Tuic,
    Wireguard,
}

impl ProxyProtocol {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProxyProtocol::Vless => "vless",
            ProxyProtocol::Vmess => "vmess",
            ProxyProtocol::Trojan => "trojan",
            ProxyProtocol::Shadowsocks => "shadowsocks",
            ProxyProtocol::Hysteria2 => "hysteria2",
            ProxyProtocol::Tuic => "tuic",
            ProxyProtocol::Wireguard => "wireguard",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransportSettings {
    pub network: String,
    pub path: Option<String>,
    pub host: Option<String>,
    pub service_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TlsSettings {
    pub enabled: bool,
    pub server_name: Option<String>,
    pub insecure: bool,
    pub alpn: Vec<String>,
    pub fingerprint: Option<String>,
    pub reality_public_key: Option<String>,
    pub reality_short_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyNode {
    pub id: String,
    pub name: String,
    pub protocol: ProxyProtocol,
    pub server: String,
    pub port: u16,
    pub uuid_or_password: String,
    pub method: Option<String>,
    pub flow: Option<String>,
    pub obfs: Option<String>,
    pub obfs_password: Option<String>,
    pub congestion_control: Option<String>,
    pub transport: TransportSettings,
    pub tls: TlsSettings,
    pub raw_uri: String,
    pub latency_ms: Option<u32>,
    #[serde(default)]
    pub speed_mbps: Option<f64>,
    #[serde(default)]
    pub upload_mbps: Option<f64>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub country_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionInfo {
    pub upload: Option<u64>,
    pub download: Option<u64>,
    pub total: Option<u64>,
    pub expire: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
    pub nodes: Vec<ProxyNode>,
    pub active_node_id: Option<String>,
    pub subscription_info: Option<SubscriptionInfo>,
    pub last_updated: String,
    pub auto_update_hours: u32,
}

/// How a group picks the server that carries the traffic.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    /// The user picks the active server by hand.
    Select,
    /// The fastest healthy server wins.
    #[default]
    UrlTest,
    /// The first healthy server in the list wins.
    Fallback,
}

impl GroupKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            GroupKind::Select => "select",
            GroupKind::UrlTest => "urlTest",
            GroupKind::Fallback => "fallback",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> GroupKind {
        match value.trim().to_ascii_lowercase().as_str() {
            "select" => GroupKind::Select,
            "fallback" => GroupKind::Fallback,
            _ => GroupKind::UrlTest,
        }
    }
}

/// A server of a group, addressed by the subscription it belongs to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerRef {
    pub profile_id: String,
    pub fingerprint: String,
}

/// How the group picks the server that carries the traffic.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum GroupPick {
    /// The server that answers the fastest.
    #[default]
    Latency,
    /// The server that downloads the fastest.
    Speed,
    /// The server that uploads the fastest.
    UploadSpeed,
}

impl GroupPick {
    pub fn as_str(&self) -> &'static str {
        match self {
            GroupPick::Latency => "latency",
            GroupPick::Speed => "speed",
            GroupPick::UploadSpeed => "uploadSpeed",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> GroupPick {
        match value.trim().to_ascii_lowercase().as_str() {
            "speed" => GroupPick::Speed,
            "uploadspeed" | "upload_speed" | "upload" => GroupPick::UploadSpeed,
            _ => GroupPick::Latency,
        }
    }
}

/// The rules that keep a group healthy on its own.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupAutoPolicy {
    /// Keep this group automatically managed.
    pub enabled: bool,
    /// How often the followed subscriptions are refreshed (hours, 0 = never).
    pub update_hours: u32,
    /// How often the servers are tested (minutes).
    pub test_minutes: u32,
    /// Servers slower than this never stay in the group (0 = no cap).
    pub max_latency_ms: u32,
    /// Only the fastest N servers stay in the group (0 = keep all).
    pub max_members: u32,
    /// How many servers are measured per run (0 = all of them).
    pub test_limit: u32,
    /// Measure the servers in a random order, so the same ones are not
    /// always the ones that get measured.
    pub test_random: bool,
    /// What decides the server that carries the traffic.
    pub pick: GroupPick,
    /// Measure the speed of the servers on its own schedule.
    pub speed_test_enabled: bool,
    /// How often the speed test runs (hours).
    pub speed_test_interval_hours: u32,
    /// Data measured per server (MB).
    pub speed_test_size_mb: u32,
    /// How many servers the speed test measures.
    pub speed_test_limit: u32,
    /// Measure speed test servers in a random order.
    pub speed_test_random: bool,
    /// Only speed-test servers that are alive (have a passing ping).
    pub speed_test_alive_only: bool,
    /// What the speed test measures.
    pub speed_test_direction: SpeedTestDirection,
}

impl Default for GroupAutoPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            update_hours: 0,
            test_minutes: 60,
            max_latency_ms: 800,
            max_members: 0,
            test_limit: 0,
            test_random: false,
            pick: GroupPick::Latency,
            speed_test_enabled: false,
            speed_test_interval_hours: 6,
            speed_test_size_mb: 5,
            speed_test_limit: 10,
            speed_test_random: false,
            speed_test_alive_only: false,
            speed_test_direction: SpeedTestDirection::Download,
        }
    }
}

/// A group takes its servers from the subscriptions it follows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProxyGroup {
    pub id: String,
    pub name: String,
    pub kind: GroupKind,
    /// The subscriptions that feed the group.
    pub profile_ids: Vec<String>,
    /// Fingerprint of the server a Select group points at.
    pub active_fingerprint: Option<String>,
    /// True when the user manually selected a server; cleared on the next update.
    #[serde(default)]
    pub manual_override: bool,
    pub auto: GroupAutoPolicy,
    pub chain: ChainConfig,
    pub enabled: bool,
    pub last_test_at: Option<String>,
    pub last_run_at: Option<String>,
    pub last_update_at: Option<String>,
    pub last_speed_test_at: Option<String>,
    pub last_summary: Option<String>,
}

impl Default for ProxyGroup {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "New group".to_string(),
            kind: GroupKind::UrlTest,
            profile_ids: Vec::new(),
            active_fingerprint: None,
            manual_override: false,
            auto: GroupAutoPolicy::default(),
            chain: ChainConfig::default(),
            enabled: true,
            last_test_at: None,
            last_run_at: None,
            last_update_at: None,
            last_speed_test_at: None,
            last_summary: None,
        }
    }
}

/// The server the automatic selection is using right now.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAutoNode {
    pub name: String,
    pub node_id: String,
    /// The subscription the server comes from.
    pub profile_id: Option<String>,
    pub latency_ms: Option<u32>,
}

/// A server of a group, as the interface sees it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupServerView {
    pub profile_id: String,
    pub profile_name: String,
    pub node_id: String,
    pub fingerprint: String,
    pub name: String,
    pub server: String,
    pub port: u16,
    pub protocol: ProxyProtocol,
    pub latency_ms: Option<u32>,
    pub speed_mbps: Option<f64>,
    pub upload_mbps: Option<f64>,
    pub country_code: Option<String>,
    pub last_error: Option<String>,
    /// The server carries the traffic: healthy and under the latency cap.
    pub in_group: bool,
    /// The group points at this server right now.
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupView {
    pub group: ProxyGroup,
    pub servers: Vec<GroupServerView>,
    /// A policy run is in progress.
    pub running: bool,
    /// The tunnel uses this group.
    pub is_active: bool,
    /// The server the group points at is not in the running configuration:
    /// the tunnel has to be reconnected to use it.
    pub needs_reconnect: bool,
}

/// A group as the Xray core sees it: its servers, and the server a group of
/// the Select kind points at.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XrayGroupPlan {
    pub id: String,
    pub kind: GroupKind,
    pub members: Vec<ProxyNode>,
    /// The server a Select group points at.
    pub active_node: Option<ProxyNode>,
}

/// A server that can be added to a group.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupCandidate {
    pub profile_id: String,
    pub profile_name: String,
    pub fingerprint: String,
    pub node_id: String,
    pub name: String,
    pub server: String,
    pub port: u16,
    pub protocol: ProxyProtocol,
    pub country_code: Option<String>,
    pub latency_ms: Option<u32>,
}
/// A group with the servers it points at, ready for the core configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupPlan {
    pub id: String,
    pub name: String,
    pub kind: GroupKind,
    pub members: Vec<ProxyNode>,
    /// Tag of the server the group starts on.
    pub default_tag: Option<String>,
    /// Lumina keeps the group healthy: it points the group at a server while
    /// the tunnel runs.
    pub managed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum ProxyMode {
    #[default]
    SystemProxy,
    ProxyOnly,
    Tun,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum RegionPreset {
    Global,
    #[default]
    BypassLan,
    Iran,
    China,
    Russia,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RuleMatchType {
    Domain,
    DomainSuffix,
    DomainKeyword,
    IpCidr,
    Port,
    ProcessName,
    ProcessPath,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsRule {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub domain_suffix: String,
    pub server: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSetSubscription {
    pub id: String,
    pub tag: String,
    pub name: String,
    pub url: String,
    pub format: String,
    pub action: RuleAction,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_rule_set_interval_hours")]
    pub update_interval_hours: u32,
    #[serde(default)]
    pub last_updated: Option<String>,
}

fn default_rule_set_interval_hours() -> u32 {
    24
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RuleAction {
    Proxy,
    Direct,
    Block,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteRule {
    pub id: String,
    pub enabled: bool,
    pub match_type: RuleMatchType,
    pub value: String,
    pub action: RuleAction,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum ThemeMode {
    System,
    #[default]
    Dark,
    Light,
    Black,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum ChainStatus {
    #[default]
    None,
    ExtraSecurity,
    Unblocker,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum ChainMode {
    #[default]
    Warp,
    Profile,
}

fn default_warp_host() -> String {
    "162.159.192.1".to_string()
}

fn default_warp_port() -> u16 {
    2408
}

fn default_warp_mtu() -> u16 {
    1280
}

fn default_true() -> bool {
    true
}

fn default_speed_test_size() -> u32 {
    5
}

fn default_speed_test_limit() -> u32 {
    10
}

fn default_listen_host() -> String {
    "0.0.0.0".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum SpeedTestDirection {
    #[default]
    Download,
    Upload,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedTestProgress {
    pub running: bool,
    pub profile_id: String,
    /// Set when the speed test runs over the servers of a group.
    #[serde(default)]
    pub group_id: Option<String>,
    pub completed: usize,
    pub total: usize,
    pub current_node_id: Option<String>,
    pub last_node_id: Option<String>,
    pub download_mbps: Option<f64>,
    pub upload_mbps: Option<f64>,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatencyTestResult {
    pub latency_ms: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedTestNodeResult {
    pub download_mbps: Option<f64>,
    pub upload_mbps: Option<f64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarpConfig {
    pub private_key: String,
    pub public_key: String,
    pub peer_public_key: String,
    pub address_v4: String,
    pub address_v6: String,
    #[serde(default = "default_warp_host")]
    pub endpoint_host: String,
    #[serde(default = "default_warp_port")]
    pub endpoint_port: u16,
    #[serde(default)]
    pub reserved: Vec<u8>,
    #[serde(default = "default_warp_mtu")]
    pub mtu: u16,
}

fn default_filter_all() -> String {
    "all".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProxySortBy {
    #[default]
    Default,
    Latency,
    Speed,
    Name,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum CoreType {
    #[default]
    SingBox,
    Xray,
    PattCore,
    Leaf,
    Mihomo,
    Concord,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Ipv6Mode {
    Disable,
    #[default]
    PreferIpv4,
    PreferIpv6,
    Ipv6Only,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum TunStack {
    #[default]
    System,
    Gvisor,
    Mixed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum MuxProtocol {
    #[default]
    H2mux,
    Smux,
    Yamux,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum CoreLogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
}

fn default_connection_test_url() -> String {
    "http://www.gstatic.com/generate_204".to_string()
}

fn default_url_test_interval_secs() -> u32 {
    300
}

fn default_url_test_tolerance_ms() -> u32 {
    50
}

fn default_latency_timeout_ms() -> u32 {
    3500
}

fn default_tun_mtu() -> u32 {
    9000
}

fn default_tls_fragment_packets() -> String {
    "tlshello".to_string()
}

fn default_tls_padding_size() -> String {
    "100-200".to_string()
}

fn default_mux_max_connections() -> u32 {
    4
}

fn default_latency_concurrency() -> u32 {
    8
}

fn default_latency_retries() -> u32 {
    1
}

fn default_speed_test_timeout_secs() -> u32 {
    30
}

fn default_speed_download_url() -> String {
    "https://speed.cloudflare.com/__down?bytes={bytes}".to_string()
}

fn default_speed_upload_url() -> String {
    "https://speed.cloudflare.com/__up".to_string()
}

fn default_subscription_ua() -> String {
    "Lumina/0.1.0".to_string()
}

fn default_stats_poll_interval_ms() -> u32 {
    1000
}

fn default_log_buffer_size() -> u32 {
    600
}

fn default_core_gc_percent() -> u32 {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub core_type: CoreType,
    pub proxy_mode: ProxyMode,
    pub mixed_port: u16,
    pub http_port: u16,
    pub clash_api_port: u16,
    pub allow_lan: bool,
    #[serde(default = "default_listen_host")]
    pub proxy_listen_host: String,
    pub remote_dns: String,
    pub direct_dns: String,
    pub fake_ip: bool,
    pub region_preset: RegionPreset,
    pub tls_fragment: bool,
    pub tls_fragment_length: String,
    pub tls_fragment_interval: String,
    pub enable_mux: bool,
    pub auto_connect: bool,
    pub minimize_to_tray: bool,
    pub custom_core_path: Option<String>,
    #[serde(default)]
    pub custom_xray_path: Option<String>,
    #[serde(default)]
    pub custom_pattcore_path: Option<String>,
    #[serde(default)]
    pub custom_leaf_path: Option<String>,
    #[serde(default)]
    pub custom_mihomo_path: Option<String>,
    #[serde(default)]
    pub custom_concord_path: Option<String>,
    #[serde(default)]
    pub allow_insecure: bool,
    #[serde(default = "default_true")]
    pub auto_select: bool,
    #[serde(default)]
    pub max_active_servers: u32,
    #[serde(default)]
    pub preferred_country: Option<String>,
    #[serde(default)]
    pub speed_test_direction: SpeedTestDirection,
    #[serde(default = "default_speed_test_size")]
    pub speed_test_size_mb: u32,
    #[serde(default = "default_speed_test_limit")]
    pub speed_test_limit: u32,
    #[serde(default)]
    pub chain_status: ChainStatus,
    #[serde(default)]
    pub extra_security_mode: ChainMode,
    #[serde(default)]
    pub extra_security_profile_id: Option<String>,
    #[serde(default)]
    pub unblocker_mode: ChainMode,
    #[serde(default)]
    pub unblocker_profile_id: Option<String>,
    #[serde(default)]
    pub warp_config: Option<WarpConfig>,
    #[serde(default)]
    pub proxy_sort_by: ProxySortBy,
    #[serde(default = "default_filter_all")]
    pub proxy_protocol_filter: String,
    #[serde(default)]
    pub show_resting_proxies: bool,
    #[serde(default = "default_filter_all")]
    pub log_level_filter: String,
    // Hiddify-style advanced customizations
    #[serde(default = "default_connection_test_url")]
    pub connection_test_url: String,
    #[serde(default = "default_url_test_interval_secs")]
    pub url_test_interval_secs: u32,
    #[serde(default = "default_url_test_tolerance_ms")]
    pub url_test_tolerance_ms: u32,
    #[serde(default = "default_latency_timeout_ms")]
    pub latency_test_timeout_ms: u32,
    #[serde(default)]
    pub ipv6_mode: Ipv6Mode,
    #[serde(default = "default_true")]
    pub bypass_lan: bool,
    #[serde(default)]
    pub resolve_destination: bool,
    #[serde(default)]
    pub tun_stack: TunStack,
    #[serde(default = "default_tun_mtu")]
    pub tun_mtu: u32,
    #[serde(default = "default_true")]
    pub strict_route: bool,
    #[serde(default)]
    pub remote_dns_domain_strategy: Ipv6Mode,
    #[serde(default)]
    pub direct_dns_domain_strategy: Ipv6Mode,
    #[serde(default = "default_true")]
    pub independent_dns_cache: bool,
    #[serde(default = "default_true")]
    pub enable_dns_routing: bool,
    #[serde(default = "default_tls_fragment_packets")]
    pub tls_fragment_packets: String,
    #[serde(default)]
    pub tls_mixed_sni_case: bool,
    #[serde(default)]
    pub tls_padding: bool,
    #[serde(default = "default_tls_padding_size")]
    pub tls_padding_size: String,
    #[serde(default)]
    pub mux_protocol: MuxProtocol,
    #[serde(default = "default_mux_max_connections")]
    pub mux_max_connections: u32,
    #[serde(default)]
    pub mux_padding: bool,
    #[serde(default)]
    pub core_log_level: CoreLogLevel,
    #[serde(default = "default_latency_concurrency")]
    pub latency_test_concurrency: u32,
    #[serde(default = "default_latency_retries")]
    pub latency_test_retries: u32,
    #[serde(default)]
    pub prefer_tcp_ping: bool,
    #[serde(default = "default_speed_test_timeout_secs")]
    pub speed_test_timeout_secs: u32,
    #[serde(default = "default_speed_download_url")]
    pub speed_test_download_url: String,
    #[serde(default = "default_speed_upload_url")]
    pub speed_test_upload_url: String,
    #[serde(default = "default_subscription_ua")]
    pub subscription_user_agent: String,
    #[serde(default)]
    pub dns_rules: Vec<DnsRule>,
    #[serde(default)]
    pub rule_sets: Vec<RuleSetSubscription>,
    #[serde(default)]
    pub kill_switch_enabled: bool,
    #[serde(default)]
    pub network_rules: Vec<NetworkRule>,
    // Performance & hardware options
    #[serde(default)]
    pub disable_hardware_acceleration: bool,
    #[serde(default)]
    pub disable_animations: bool,
    #[serde(default)]
    pub reduce_transparency: bool,
    #[serde(default = "default_true")]
    pub enable_throughput_chart: bool,
    #[serde(default)]
    pub low_power_mode: bool,
    #[serde(default = "default_stats_poll_interval_ms")]
    pub stats_poll_interval_ms: u32,
    #[serde(default = "default_log_buffer_size")]
    pub log_buffer_size: u32,
    #[serde(default)]
    pub minimal_tray_updates: bool,
    #[serde(default)]
    pub core_memory_limit_mb: u32,
    #[serde(default)]
    pub core_max_threads: u32,
    #[serde(default = "default_core_gc_percent")]
    pub core_gc_percent: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            core_type: CoreType::SingBox,
            proxy_mode: ProxyMode::SystemProxy,
            mixed_port: 12334,
            http_port: 12334,
            clash_api_port: 16756,
            allow_lan: false,
            proxy_listen_host: "0.0.0.0".to_string(),
            remote_dns: "https://1.1.1.1/dns-query".to_string(),
            direct_dns: "1.1.1.1".to_string(),
            fake_ip: false,
            region_preset: RegionPreset::BypassLan,
            tls_fragment: false,
            tls_fragment_length: "10-30".to_string(),
            tls_fragment_interval: "10-20ms".to_string(),
            enable_mux: false,
            auto_connect: false,
            minimize_to_tray: true,
            custom_core_path: None,
            custom_xray_path: None,
            custom_pattcore_path: None,
            custom_leaf_path: None,
            custom_mihomo_path: None,
            custom_concord_path: None,
            allow_insecure: false,
            auto_select: true,
            max_active_servers: 0,
            preferred_country: None,
            speed_test_direction: SpeedTestDirection::Download,
            speed_test_size_mb: 5,
            speed_test_limit: 10,
            chain_status: ChainStatus::None,
            extra_security_mode: ChainMode::Warp,
            extra_security_profile_id: None,
            unblocker_mode: ChainMode::Warp,
            unblocker_profile_id: None,
            warp_config: None,
            proxy_sort_by: ProxySortBy::Default,
            proxy_protocol_filter: "all".to_string(),
            show_resting_proxies: false,
            log_level_filter: "all".to_string(),
            connection_test_url: default_connection_test_url(),
            url_test_interval_secs: default_url_test_interval_secs(),
            url_test_tolerance_ms: default_url_test_tolerance_ms(),
            latency_test_timeout_ms: default_latency_timeout_ms(),
            ipv6_mode: Ipv6Mode::PreferIpv4,
            bypass_lan: true,
            resolve_destination: false,
            tun_stack: TunStack::System,
            tun_mtu: default_tun_mtu(),
            strict_route: true,
            remote_dns_domain_strategy: Ipv6Mode::PreferIpv4,
            direct_dns_domain_strategy: Ipv6Mode::PreferIpv4,
            independent_dns_cache: true,
            enable_dns_routing: true,
            tls_fragment_packets: default_tls_fragment_packets(),
            tls_mixed_sni_case: false,
            tls_padding: false,
            tls_padding_size: default_tls_padding_size(),
            mux_protocol: MuxProtocol::H2mux,
            mux_max_connections: default_mux_max_connections(),
            mux_padding: false,
            core_log_level: CoreLogLevel::Info,
            latency_test_concurrency: default_latency_concurrency(),
            latency_test_retries: default_latency_retries(),
            prefer_tcp_ping: false,
            speed_test_timeout_secs: default_speed_test_timeout_secs(),
            speed_test_download_url: default_speed_download_url(),
            speed_test_upload_url: default_speed_upload_url(),
            subscription_user_agent: default_subscription_ua(),
            dns_rules: Vec::new(),
            rule_sets: Vec::new(),
            kill_switch_enabled: false,
            network_rules: Vec::new(),
            disable_hardware_acceleration: false,
            disable_animations: false,
            reduce_transparency: false,
            enable_throughput_chart: true,
            low_power_mode: false,
            stats_poll_interval_ms: default_stats_poll_interval_ms(),
            log_buffer_size: default_log_buffer_size(),
            minimal_tray_updates: false,
            core_memory_limit_mb: 0,
            core_max_threads: 0,
            core_gc_percent: default_core_gc_percent(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum ConnectionStatus {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
    Error,
}

/// The chain of one group: the hops its traffic goes through.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChainConfig {
    pub status: ChainStatus,
    pub extra_security_mode: ChainMode,
    pub extra_security_profile_id: Option<String>,
    pub unblocker_mode: ChainMode,
    pub unblocker_profile_id: Option<String>,
}

impl Default for ChainConfig {
    fn default() -> Self {
        Self {
            status: ChainStatus::None,
            extra_security_mode: ChainMode::Warp,
            extra_security_profile_id: None,
            unblocker_mode: ChainMode::Warp,
            unblocker_profile_id: None,
        }
    }
}

/// One independent proxy endpoint: its own port, its own subscription or
/// group, and its own routing rules.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Setup {
    pub id: String,
    pub name: String,
    /// SOCKS5 and HTTP on one port.
    pub mixed_port: u16,
    /// Plain HTTP, for the applications that ask for it.
    pub http_port: u16,
    /// The port of the core's own control API. It is not a proxy port.
    pub clash_api_port: u16,
    pub listen_host: String,
    /// The subscription this setup runs, when it does not run through a group.
    pub profile_id: Option<String>,
    /// The group this setup runs through. A group wins over a subscription.
    pub group_id: Option<String>,
    /// The routing rules of this setup.
    pub rules: Vec<RouteRule>,
    pub region_preset: RegionPreset,
    pub enabled: bool,
    /// Bring this setup up when the service starts.
    pub autostart: bool,
    /// The setup the operating system proxy points at.
    pub default: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Default".to_string(),
            mixed_port: 12334,
            http_port: 12334,
            clash_api_port: 16756,
            listen_host: "127.0.0.1".to_string(),
            profile_id: None,
            group_id: None,
            rules: Vec::new(),
            region_preset: RegionPreset::BypassLan,
            enabled: true,
            autostart: true,
            default: true,
        }
    }
}

/// A setup as the interface sees it: the settings plus what the core is
/// doing right now.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupView {
    #[serde(flatten)]
    pub setup: Setup,
    pub status: ConnectionStatus,
    pub active_node_name: Option<String>,
    pub active_group_name: Option<String>,
    pub core_type: CoreType,
}

impl SetupView {
    pub fn new(setup: Setup, status: ConnectionStatus, core_type: CoreType) -> Self {
        Self {
            setup,
            status,
            active_node_name: None,
            active_group_name: None,
            core_type,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSnapshot {
    pub status: ConnectionStatus,
    pub error: Option<String>,
    pub active_profile_id: Option<String>,
    pub active_node_id: Option<String>,
    pub active_node_name: Option<String>,
    pub connected_since: Option<i64>,
    /// The group the tunnel runs through, when one is active.
    pub active_group_id: Option<String>,
    pub active_group_name: Option<String>,
    /// The setup this connection belongs to.
    #[serde(default)]
    pub setup_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrafficStats {
    pub up_speed: u64,
    pub down_speed: u64,
    pub total_up: u64,
    pub total_down: u64,
    pub uptime_secs: u64,
    /// The setup this traffic belongs to.
    #[serde(default)]
    pub setup_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
    /// The setup the line came from.
    #[serde(default)]
    pub setup_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CoreBinaryInfo {
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreInfo {
    pub active_core: CoreType,
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub singbox: CoreBinaryInfo,
    pub xray: CoreBinaryInfo,
    #[serde(default)]
    pub pattcore: CoreBinaryInfo,
    #[serde(default)]
    pub leaf: CoreBinaryInfo,
    #[serde(default)]
    pub mihomo: CoreBinaryInfo,
    #[serde(default)]
    pub concord: CoreBinaryInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapState {
    pub profiles: Vec<Profile>,
    pub active_profile_id: Option<String>,
    pub settings: AppSettings,
    pub rules: Vec<RouteRule>,
    pub connection: ConnectionSnapshot,
    pub core_info: CoreInfo,
    pub logs: Vec<LogEntry>,
    #[serde(default)]
    pub groups: Vec<GroupView>,
    #[serde(default)]
    pub active_group_id: Option<String>,
    /// Every setup of the machine, with what its core is doing.
    #[serde(default)]
    pub setups: Vec<SetupView>,
    #[serde(default)]
    pub graph: crate::graph::RoutingGraph,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PersistedState {
    pub active_profile_id: Option<String>,
    pub was_connected: bool,
    /// The group the tunnel should come back up with.
    pub active_group_id: Option<String>,
    /// The setups that were up when the session ended.
    #[serde(default)]
    pub connected_setups: Vec<String>,
}

/// The address Lumina wrote into the system proxy of the operating
/// system. It is the proof that the proxy belongs to Lumina: the ports of a
/// setup can change while the proxy is set, and the address that was taken is
/// the one that has to be given back to the system.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppliedProxy {
    pub host: String,
    pub http_port: u16,
    pub socks_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "payload", rename_all = "camelCase")]
pub enum LuminaEvent {
    Status(ConnectionSnapshot),
    Stats(TrafficStats),
    Log(LogEntry),
    SpeedProgress(SpeedTestProgress),
    /// Ask dashboards to reload after a change to the available servers.
    Resync,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub auth_required: bool,
    pub authenticated: bool,
    pub enabled: bool,
    pub username: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    pub installed: bool,
    pub active: bool,
    pub enabled: bool,
    pub unit_path: Option<String>,
    pub binary_path: Option<String>,
    pub control_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAutostartStatus {
    pub installed: bool,
    pub enabled: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveConnection {
    pub id: String,
    pub setup_id: String,
    pub setup_name: String,
    pub host: String,
    pub destination_ip: String,
    pub destination_port: String,
    pub source_ip: String,
    pub source_port: String,
    pub network: String,
    pub inbound_type: String,
    pub process_path: String,
    pub rule: String,
    pub rule_payload: String,
    pub chains: Vec<String>,
    pub upload: u64,
    pub download: u64,
    pub start: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveConnectionsSnapshot {
    pub setup_id: String,
    pub core_type: CoreType,
    pub supported: bool,
    pub upload_total: u64,
    pub download_total: u64,
    pub memory: Option<u64>,
    pub connections: Vec<ActiveConnection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteTestStep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    pub kind: String,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteTestResult {
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    pub action: String,
    pub matched_rule: String,
    pub matched_source: String,
    pub outbound_label: String,
    pub path: Vec<RouteTestStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeakTestEndpoint {
    pub ip: Option<String>,
    pub country: Option<String>,
    pub org: Option<String>,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeakTestResult {
    pub proxied: LeakTestEndpoint,
    pub direct: LeakTestEndpoint,
    pub ip_changed: bool,
    pub dns_servers: Vec<String>,
    pub remote_dns: String,
    pub direct_dns: String,
    pub fake_ip: bool,
    pub tun_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KillSwitchStatus {
    pub enabled: bool,
    pub active: bool,
    pub supported: bool,
    pub backend: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanShareInfo {
    pub setup_id: String,
    pub setup_name: String,
    pub allow_lan: bool,
    pub listen_host: String,
    pub lan_ips: Vec<String>,
    pub mixed_port: u16,
    pub http_port: u16,
    pub socks_uri: String,
    pub http_uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkRule {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub ssid_pattern: String,
    pub action: String,
    #[serde(default)]
    pub setup_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInfo {
    pub ssid: Option<String>,
    pub supported: bool,
    pub backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupBundle {
    pub version: u32,
    pub exported_at: String,
    pub profiles: Vec<Profile>,
    pub settings: AppSettings,
    pub rules: Vec<RouteRule>,
    pub setups: Vec<Setup>,
    pub groups: Vec<ProxyGroup>,
    pub graph: crate::graph::RoutingGraph,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeReliability {
    pub fingerprint: String,
    pub checks: u32,
    pub successes: u32,
    pub avg_latency_ms: Option<u32>,
    #[serde(default)]
    pub recent_latencies: Vec<Option<u32>>,
    pub reliability_score: f64,
    pub last_checked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreUpdateInfo {
    pub core_type: CoreType,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
}
