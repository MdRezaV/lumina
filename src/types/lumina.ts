export type ProxyProtocol =
  | "vless"
  | "vmess"
  | "trojan"
  | "shadowsocks"
  | "hysteria2"
  | "tuic"
  | "wireguard";

export interface TransportSettings {
  network: string;
  path?: string | null;
  host?: string | null;
  serviceName?: string | null;
}

export interface TlsSettings {
  enabled: boolean;
  serverName?: string | null;
  insecure: boolean;
  alpn: string[];
  fingerprint?: string | null;
  realityPublicKey?: string | null;
  realityShortId?: string | null;
}

export interface ProxyNode {
  id: string;
  name: string;
  protocol: ProxyProtocol;
  server: string;
  port: number;
  uuidOrPassword: string;
  method?: string | null;
  flow?: string | null;
  obfs?: string | null;
  obfsPassword?: string | null;
  congestionControl?: string | null;
  transport: TransportSettings;
  tls: TlsSettings;
  rawUri: string;
  latencyMs?: number | null;
  speedMbps?: number | null;
  uploadMbps?: number | null;
  lastError?: string | null;
  countryCode?: string | null;
}

export interface SubscriptionInfo {
  upload?: number | null;
  download?: number | null;
  total?: number | null;
  expire?: number | null;
}

export interface Profile {
  id: string;
  name: string;
  url?: string | null;
  nodes: ProxyNode[];
  activeNodeId?: string | null;
  subscriptionInfo?: SubscriptionInfo | null;
  lastUpdated: string;
  autoUpdateHours: number;
}

export type ProxyMode = "systemProxy" | "proxyOnly" | "tun";
export type RegionPreset = "global" | "bypassLan" | "iran" | "china" | "russia";
export type RuleMatchType =
  | "domain"
  | "domainSuffix"
  | "domainKeyword"
  | "ipCidr"
  | "port"
  | "processName"
  | "processPath";

export interface DnsRule {
  id: string;
  enabled: boolean;
  domainSuffix: string;
  server: string;
}

export interface RuleSetSubscription {
  id: string;
  tag: string;
  name: string;
  url: string;
  format: "binary" | "source" | string;
  action: RuleAction;
  enabled: boolean;
  updateIntervalHours: number;
  lastUpdated?: string | null;
}
export type RuleAction = "proxy" | "direct" | "block";
export type ThemeMode = "system" | "dark" | "light" | "black";

export interface RouteRule {
  id: string;
  enabled: boolean;
  matchType: RuleMatchType;
  value: string;
  action: RuleAction;
  note?: string | null;
}

export type ChainStatus = "none" | "extraSecurity" | "unblocker";
export type ChainMode = "warp" | "profile";
export type SpeedTestDirection = "download" | "upload" | "both";
export type ProxySortBy = "default" | "latency" | "speed" | "name";

/** The chain of one group: the hops its traffic goes through. */
export interface ChainConfig {
  status: ChainStatus;
  extraSecurityMode: ChainMode;
  extraSecurityProfileId?: string | null;
  unblockerMode: ChainMode;
  unblockerProfileId?: string | null;
}

/**
 * One independent proxy endpoint: its own ports, its own subscription or
 * group, and its own routing rules.
 */
export interface Setup {
  id: string;
  name: string;
  /** SOCKS5 and HTTP on one port. */
  mixedPort: number;
  /** Plain HTTP, for the applications that ask for it. */
  httpPort: number;
  /** The port of the core's own control API. */
  clashApiPort: number;
  listenHost: string;
  profileId?: string | null;
  groupId?: string | null;
  rules: RouteRule[];
  regionPreset: RegionPreset;
  enabled: boolean;
  autostart: boolean;
  /** The setup the operating system proxy points at. */
  default: boolean;
}

export interface SetupView extends Setup {
  status: ConnectionStatus;
  activeNodeName?: string | null;
  activeGroupName?: string | null;
  coreType: CoreType;
}

export interface SpeedTestProgress {
  running: boolean;
  profileId: string;
  groupId?: string | null;
  completed: number;
  total: number;
  currentNodeId?: string | null;
  lastNodeId?: string | null;
  downloadMbps?: number | null;
  uploadMbps?: number | null;
  lastError?: string | null;
}

export interface MonitorConfig {
  url: string;
  interval: number;
  setupIds: string[];
}

export interface MonitorBucket {
  success: number;
  httpErrors: number;
  unreachable: number;
  offline: number;
  skipped: number;
  checkErrors: number;
  latencyCount: number;
  latencyTotalMs: number;
  minLatencyMs: number | null;
  maxLatencyMs: number | null;
  unobservedMs: number;
  lastError: string | null;
}

export interface MonitorHistory {
  historyId: number;
  series: Record<string, Record<number, MonitorBucket>>;
}

export interface MonitorSnapshot {
  config: MonitorConfig;
  mode: "idle" | "once" | "repeat";
  checking: boolean;
  nextAt: number | null;
  error: string | null;
  historyId: number;
  lastAt: number | null;
}

export interface LatencyTestResult {
  latencyMs?: number | null;
  error?: string | null;
}

export interface SpeedTestNodeResult {
  downloadMbps?: number | null;
  uploadMbps?: number | null;
  error?: string | null;
}

export interface WarpConfig {
  privateKey: string;
  publicKey: string;
  peerPublicKey: string;
  addressV4: string;
  addressV6: string;
  endpointHost: string;
  endpointPort: number;
  reserved: number[];
  mtu: number;
}

export type CoreType = "singBox" | "xray" | "pattCore" | "leaf" | "mihomo" | "concord";

export type Ipv6Mode = "disable" | "preferIpv4" | "preferIpv6" | "ipv6Only";

export type TunStack = "system" | "gvisor" | "mixed";

export type MuxProtocol = "h2mux" | "smux" | "yamux";

export type CoreLogLevel = "trace" | "debug" | "info" | "warn" | "error";

export interface AppSettings {
  theme: ThemeMode;
  coreType: CoreType;
  proxyMode: ProxyMode;
  mixedPort: number;
  httpPort: number;
  clashApiPort: number;
  allowLan: boolean;
  proxyListenHost: string;
  remoteDns: string;
  directDns: string;
  fakeIp: boolean;
  regionPreset: RegionPreset;
  tlsFragment: boolean;
  tlsFragmentLength: string;
  tlsFragmentInterval: string;
  enableMux: boolean;
  autoConnect: boolean;
  minimizeToTray: boolean;
  customCorePath?: string | null;
  customXrayPath?: string | null;
  customPattcorePath?: string | null;
  customLeafPath?: string | null;
  customMihomoPath?: string | null;
  customConcordPath?: string | null;
  allowInsecure: boolean;
  autoSelect: boolean;
  maxActiveServers: number;
  preferredCountry?: string | null;
  speedTestDirection: SpeedTestDirection;
  speedTestSizeMb: number;
  speedTestLimit: number;
  chainStatus: ChainStatus;
  extraSecurityMode: ChainMode;
  extraSecurityProfileId?: string | null;
  unblockerMode: ChainMode;
  unblockerProfileId?: string | null;
  warpConfig?: WarpConfig | null;
  proxySortBy: ProxySortBy;
  proxyProtocolFilter: string;
  showRestingProxies: boolean;
  logLevelFilter: string;
  connectionTestUrl: string;
  urlTestIntervalSecs: number;
  urlTestToleranceMs: number;
  latencyTestTimeoutMs: number;
  ipv6Mode: Ipv6Mode;
  bypassLan: boolean;
  resolveDestination: boolean;
  tunStack: TunStack;
  tunMtu: number;
  strictRoute: boolean;
  remoteDnsDomainStrategy: Ipv6Mode;
  directDnsDomainStrategy: Ipv6Mode;
  independentDnsCache: boolean;
  enableDnsRouting: boolean;
  tlsFragmentPackets: string;
  tlsMixedSniCase: boolean;
  tlsPadding: boolean;
  tlsPaddingSize: string;
  muxProtocol: MuxProtocol;
  muxMaxConnections: number;
  muxPadding: boolean;
  coreLogLevel: CoreLogLevel;
  latencyTestConcurrency: number;
  latencyTestRetries: number;
  preferTcpPing: boolean;
  speedTestTimeoutSecs: number;
  speedTestDownloadUrl: string;
  speedTestUploadUrl: string;
  subscriptionUserAgent: string;
  dnsRules?: DnsRule[];
  ruleSets?: RuleSetSubscription[];
  killSwitchEnabled?: boolean;
  networkRules?: NetworkRule[];
  disableHardwareAcceleration: boolean;
  disableAnimations: boolean;
  reduceTransparency: boolean;
  enableThroughputChart: boolean;
  lowPowerMode: boolean;
  statsPollIntervalMs: number;
  logBufferSize: number;
  minimalTrayUpdates: boolean;
  coreMemoryLimitMb: number;
  coreMaxThreads: number;
  coreGcPercent: number;
}

export type ConnectionStatus =
  | "disconnected"
  | "connecting"
  | "connected"
  | "disconnecting"
  | "error";

export interface ConnectionSnapshot {
  status: ConnectionStatus;
  error?: string | null;
  activeProfileId?: string | null;
  activeNodeId?: string | null;
  activeNodeName?: string | null;
  connectedSince?: number | null;
  activeGroupId?: string | null;
  activeGroupName?: string | null;
  /** The setup this connection belongs to. */
  setupId?: string | null;
}

export interface TrafficStats {
  upSpeed: number;
  downSpeed: number;
  totalUp: number;
  totalDown: number;
  uptimeSecs: number;
  /** The setup this traffic belongs to. */
  setupId?: string | null;
}

export type LogLevel = "debug" | "info" | "warn" | "error";

export interface LogEntry {
  timestamp: string;
  level: LogLevel;
  source: string;
  message: string;
  /** The setup the line came from. */
  setupId?: string | null;
}

export interface CoreBinaryInfo {
  installed: boolean;
  path?: string | null;
  version?: string | null;
}

export interface CoreInfo {
  activeCore: CoreType;
  installed: boolean;
  path?: string | null;
  version?: string | null;
  singbox: CoreBinaryInfo;
  xray: CoreBinaryInfo;
  pattcore: CoreBinaryInfo;
  leaf: CoreBinaryInfo;
  mihomo: CoreBinaryInfo;
  concord: CoreBinaryInfo;
}

export interface AuthStatus {
  authRequired: boolean;
  authenticated: boolean;
  enabled: boolean;
  username?: string | null;
}

export interface ServiceStatus {
  installed: boolean;
  active: boolean;
  enabled: boolean;
  unitPath?: string | null;
  binaryPath?: string | null;
  controlUrl: string;
}

export interface AppAutostartStatus {
  installed: boolean;
  enabled: boolean;
  path?: string | null;
}

export interface BootstrapState {
  profiles: Profile[];
  activeProfileId?: string | null;
  settings: AppSettings;
  rules: RouteRule[];
  connection: ConnectionSnapshot;
  coreInfo: CoreInfo;
  logs: LogEntry[];
  groups?: GroupView[];
  activeGroupId?: string | null;
  /** Every setup of the machine. */
  setups?: SetupView[];
  graph?: RoutingGraph;
}

export type NavTab =
  | "home"
  | "proxies"
  | "setups"
  | "monitoring"
  | "profiles"
  | "connections"
  | "routing"
  | "logs"
  | "settings";

export type GroupKind = "select" | "urlTest" | "fallback";

export type GroupPick = "latency" | "speed" | "uploadSpeed";

export interface GroupAutoPolicy {
  enabled: boolean;
  updateHours: number;
  testMinutes: number;
  maxLatencyMs: number;
  maxMembers: number;
  /** How many servers are measured per run (0 = all of them). */
  testLimit: number;
  /** Measure the servers in a random order. */
  testRandom: boolean;
  /** What decides the server that carries the traffic. */
  pick: GroupPick;
  /** Measure the speed of the servers on its own schedule. */
  speedTestEnabled: boolean;
  speedTestIntervalHours: number;
  speedTestSizeMb: number;
  speedTestLimit: number;
  speedTestRandom: boolean;
  speedTestAliveOnly: boolean;
  speedTestDirection: SpeedTestDirection;
}

export interface ProxyGroup {
  id: string;
  name: string;
  kind: GroupKind;
  /** The subscriptions that feed the group. */
  profileIds: string[];
  activeFingerprint?: string | null;
  auto: GroupAutoPolicy;
  chain: ChainConfig;
  enabled: boolean;
  lastTestAt?: string | null;
  lastRunAt?: string | null;
  lastUpdateAt?: string | null;
  lastSpeedTestAt?: string | null;
  lastSummary?: string | null;
}

/** The server the automatic selection is carrying the traffic with. */
export interface ActiveAutoNode {
  name: string;
  nodeId: string;
  /** The subscription the server comes from. */
  profileId?: string | null;
  latencyMs?: number | null;
}

export interface GroupServer {
  profileId: string;
  profileName: string;
  nodeId: string;
  fingerprint: string;
  name: string;
  server: string;
  port: number;
  protocol: ProxyProtocol;
  latencyMs?: number | null;
  speedMbps?: number | null;
  uploadMbps?: number | null;
  countryCode?: string | null;
  lastError?: string | null;
  /** The server carries the traffic: healthy and under the latency cap. */
  inGroup: boolean;
  /** The group points at this server right now. */
  active: boolean;
}

export interface GroupView {
  group: ProxyGroup;
  servers: GroupServer[];
  running: boolean;
  isActive: boolean;
  /** The server the group points at is not in the running configuration. */
  needsReconnect: boolean;
}

export type SubscriptionSelectionMode = "auto" | "active";

export interface GraphBranch {
  id: string;
  label: string;
}

export interface GraphRouteRule {
  id: string;
  enabled: boolean;
  matchType: RuleMatchType;
  value: string;
  target: string;
  note?: string | null;
}

export type BalancerStrategy =
  | "roundRobin"
  | "fallback"
  | "leastPing"
  | "leastLoad"
  | "random";

export type GraphNodeData =
  | {
      kind: "setup";
      setupId: string;
      label?: string | null;
      listenHost?: string | null;
      mixedPort?: number | null;
      httpPort?: number | null;
    }
  | {
      kind: "group";
      groupId?: string | null;
      name: string;
      groupKind: GroupKind;
      activeFingerprint?: string | null;
    }
  | {
      kind: "subscription";
      profileId: string;
      selectionMode: SubscriptionSelectionMode;
      activeNodeId?: string | null;
    }
  | {
      kind: "server";
      profileId: string;
      fingerprint: string;
      label?: string | null;
    }
  | {
      kind: "warp";
      label?: string | null;
      endpointHost?: string | null;
      endpointPort?: number | null;
      mtu?: number | null;
    }
  | {
      kind: "router";
      label?: string | null;
      regionPreset: RegionPreset;
      bypassLan: boolean;
      rules: GraphRouteRule[];
      branches: GraphBranch[];
    }
  | {
      kind: "balancer";
      label?: string | null;
      strategy: BalancerStrategy;
      intervalSecs?: number | null;
      toleranceMs?: number | null;
    }
  | {
      kind: "frame";
      label: string;
      note?: string | null;
      tone?: string | null;
      collapsed?: boolean;
    }
  | {
      kind: "block";
      label?: string | null;
      response?: "drop" | "reject" | null;
    }
  | {
      kind: "dns";
      label?: string | null;
      remoteDns?: string | null;
      directDns?: string | null;
      fakeIp?: boolean;
    };

export interface GraphNode {
  id: string;
  x: number;
  y: number;
  width?: number | null;
  height?: number | null;
  parentId?: string | null;
  data: GraphNodeData;
}

export type GraphEdgeKind = "traffic" | "member";

export interface GraphEdge {
  id: string;
  source: string;
  sourceHandle: string;
  target: string;
  targetHandle: string;
  kind: GraphEdgeKind;
}

export interface RoutingGraph {
  version: number;
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export interface GraphDiagnostic {
  severity: "error" | "warning" | string;
  nodeId?: string | null;
  edgeId?: string | null;
  message: string;
}

export interface GraphSaveResult {
  graph: RoutingGraph;
  diagnostics: GraphDiagnostic[];
}

export interface ActiveConnection {
  id: string;
  setupId: string;
  setupName: string;
  host: string;
  destinationIp: string;
  destinationPort: string;
  sourceIp: string;
  sourcePort: string;
  network: string;
  inboundType: string;
  processPath: string;
  rule: string;
  rulePayload: string;
  chains: string[];
  upload: number;
  download: number;
  start: string;
}

export interface ActiveConnectionsSnapshot {
  setupId: string;
  coreType: CoreType;
  supported: boolean;
  uploadTotal: number;
  downloadTotal: number;
  memory?: number | null;
  connections: ActiveConnection[];
}

export interface RouteTestStep {
  nodeId?: string | null;
  kind: string;
  label: string;
  detail: string;
}

export interface RouteTestResult {
  query: string;
  host?: string | null;
  ip?: string | null;
  port?: number | null;
  action: "proxy" | "direct" | "block" | string;
  matchedRule: string;
  matchedSource: string;
  outboundLabel: string;
  path: RouteTestStep[];
}

export interface TraySetupEntry {
  id: string;
  name: string;
  connected: boolean;
  isDefault: boolean;
}

export interface TraySnapshot {
  connected: boolean;
  reachable: boolean;
  activeLabel: string;
  setups: TraySetupEntry[];
}

export interface TrayActionEvent {
  action: "toggleConnect" | "toggleSetup";
  setupId?: string;
}

export interface LeakTestEndpoint {
  ip?: string | null;
  country?: string | null;
  org?: string | null;
  latencyMs?: number | null;
  error?: string | null;
}

export interface LeakTestResult {
  proxied: LeakTestEndpoint;
  direct: LeakTestEndpoint;
  ipChanged: boolean;
  dnsServers: string[];
  remoteDns: string;
  directDns: string;
  fakeIp: boolean;
  tunMode: boolean;
}

export interface KillSwitchStatus {
  enabled: boolean;
  active: boolean;
  supported: boolean;
  backend: string;
  detail: string;
}

export interface LanShareInfo {
  setupId: string;
  setupName: string;
  allowLan: boolean;
  listenHost: string;
  lanIps: string[];
  mixedPort: number;
  httpPort: number;
  socksUri: string;
  httpUri: string;
}

export interface NetworkRule {
  id: string;
  enabled: boolean;
  ssidPattern: string;
  action: "connect" | "disconnect" | "switchSetup" | string;
  setupId?: string | null;
}

export interface NetworkInfo {
  ssid?: string | null;
  supported: boolean;
  backend: string;
}

export interface BackupBundle {
  version: number;
  exportedAt: string;
  profiles: Profile[];
  settings: AppSettings;
  rules: RouteRule[];
  setups: Setup[];
  groups: ProxyGroup[];
  graph: RoutingGraph;
}

export interface SavedDaemonHost {
  id: string;
  name: string;
  url: string;
}

export interface NodeReliability {
  fingerprint: string;
  checks: number;
  successes: number;
  avgLatencyMs?: number | null;
  recentLatencies: (number | null)[];
  reliabilityScore: number;
  lastChecked: string;
}

export interface CoreUpdateInfo {
  coreType: CoreType;
  installedVersion?: string | null;
  latestVersion?: string | null;
  updateAvailable: boolean;
  releaseUrl?: string | null;
}

