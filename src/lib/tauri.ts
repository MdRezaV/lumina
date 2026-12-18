import type {
  ActiveAutoNode,
  ActiveConnectionsSnapshot,
  AppAutostartStatus,
  AppSettings,
  AuthStatus,
  BackupBundle,
  BootstrapState,
  ChainConfig,
  ConnectionSnapshot,
  CoreInfo,
  CoreType,
  CoreUpdateInfo,
  GroupAutoPolicy,
  GroupKind,
  GroupView,
  GraphSaveResult,
  KillSwitchStatus,
  LanShareInfo,
  LatencyTestResult,
  MonitorConfig,
  MonitorHistory,
  MonitorSnapshot,
  LeakTestResult,
  LogEntry,
  NetworkInfo,
  NodeReliability,
  Profile,
  RouteRule,
  RouteTestResult,
  RoutingGraph,
  SavedDaemonHost,
  ServiceStatus,
  Setup,
  SetupView,
  SpeedTestDirection,
  SpeedTestNodeResult,
  SpeedTestProgress,
  TrafficStats,
  TrayActionEvent,
  TraySnapshot,
  WarpConfig,
} from "../types/lumina";

const SERVER_URL_KEY = "lumina.serverUrl";
const TOKEN_LOCAL_KEY = "lumina.authToken";
const TOKEN_SESSION_KEY = "lumina.authToken.session";

export const DEFAULT_SERVER_URL = "http://127.0.0.1:17420";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function readServerUrl(): string {
  if (typeof window === "undefined") return DEFAULT_SERVER_URL;
  const saved = window.localStorage.getItem(SERVER_URL_KEY);
  if (saved && saved.trim()) return saved.replace(/\/+$/, "");
  if (!isTauriRuntime() && window.location?.origin?.startsWith("http")) {
    return window.location.origin.replace(/\/+$/, "");
  }
  return DEFAULT_SERVER_URL;
}

/**
 * The address of the service. Every request asks for it, so the value is
 * kept in memory instead of reading the storage again and again.
 */
let cachedServerUrl: string | null = null;

export function getServerUrl(): string {
  if (cachedServerUrl === null) {
    cachedServerUrl = readServerUrl();
  }
  return cachedServerUrl;
}

// Scope bearer tokens to the service that issued them. Migrate the legacy
// single-host keys before switching, while the original host is still known.
function tokenKey(storage: Storage, key: string) {
  const scoped = `${key}:${getServerUrl()}`;
  const legacy = storage.getItem(key);
  if (legacy) {
    if (!storage.getItem(scoped)) storage.setItem(scoped, legacy);
    storage.removeItem(key);
  }
  return scoped;
}

let session = 0;
let authUnavailable = true;

export function normalizeServerUrl(url: string): string {
  const normalized = (url.trim() || DEFAULT_SERVER_URL).replace(/\/+$/, "");
  const parsed = new URL(normalized);
  if (!["http:", "https:"].includes(parsed.protocol) || parsed.username ||
      parsed.password || parsed.search || parsed.hash) {
    throw new Error("Enter an HTTP or HTTPS service URL without credentials or a query.");
  }
  return normalized;
}

export function setServerUrl(url: string): string {
  const normalized = normalizeServerUrl(url);
  getAuthToken();
  window.localStorage.setItem(SERVER_URL_KEY, normalized);
  closeEventStream();
  session++;
  authUnavailable = true;
  reconnectAttempts = 0;
  cachedServerUrl = normalized;
  return normalized;
}

export function getAuthToken(): string | null {
  if (typeof window === "undefined") return null;
  const local = tokenKey(window.localStorage, TOKEN_LOCAL_KEY);
  const temporary = tokenKey(window.sessionStorage, TOKEN_SESSION_KEY);
  return window.localStorage.getItem(local) || window.sessionStorage.getItem(temporary);
}

export function setAuthToken(token: string | null, remember: boolean): void {
  if (typeof window === "undefined") return;
  const local = tokenKey(window.localStorage, TOKEN_LOCAL_KEY);
  const temporary = tokenKey(window.sessionStorage, TOKEN_SESSION_KEY);
  window.localStorage.removeItem(local);
  window.sessionStorage.removeItem(temporary);
  if (token) {
    if (remember) window.localStorage.setItem(local, token);
    else window.sessionStorage.setItem(temporary, token);
  }
  session++;
  authUnavailable = !token;
  closeEventStream();
  if (token && hasAnyEventListeners()) ensureEventStream();
}

type UnauthorizedListener = () => void;
const unauthorizedListeners = new Set<UnauthorizedListener>();

export function onUnauthorized(cb: UnauthorizedListener): () => void {
  unauthorizedListeners.add(cb);
  return () => unauthorizedListeners.delete(cb);
}

function notifyUnauthorized() {
  for (const cb of unauthorizedListeners) {
    try {
      cb();
    } catch {
      // ignore listener errors
    }
  }
}

export class ApiError extends Error {
  status: number;
  constructor(message: string, status = 500) {
    super(message);
    this.name = "ApiError";
    this.status = status;
  }
}

interface ApiEnvelope<T> {
  ok: boolean;
  data?: T;
  error?: string;
}

async function requestJson<T>(
  path: string,
  init: RequestInit = {}
): Promise<T> {
  const baseUrl = getServerUrl();
  const started = session;
  const headers = new Headers(init.headers);
  if (!headers.has("Content-Type") && init.body) {
    headers.set("Content-Type", "application/json");
  }
  const token = getAuthToken();
  if (token && !headers.has("Authorization")) {
    headers.set("Authorization", `Bearer ${token}`);
  }

  let res: Response;
  try {
    res = await fetch(`${baseUrl}${path}`, {
      ...init,
      headers,
      credentials: "include",
    });
  } catch (err) {
    throw new ApiError(
      err instanceof Error ? err.message : "Failed to reach luminad service",
      0
    );
  }

  let payload: ApiEnvelope<T> | null = null;
  try {
    payload = (await res.json()) as ApiEnvelope<T>;
  } catch {
    payload = null;
  }

  if (started !== session) throw new ApiError("Service changed during the request.", 0);
  if (res.status === 401 && !path.startsWith("/api/auth/")) {
    setAuthToken(null, false);
    notifyUnauthorized();
  }

  if (!res.ok || !payload?.ok) {
    throw new ApiError(
      payload?.error || `Request failed (${res.status})`,
      res.status
    );
  }

  return payload.data as T;
}

function callCommand<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return requestJson<T>("/api/command", {
    method: "POST",
    // Only bound reads. A long-running command (e.g. a speed test) must
    // never be automatically repeated or reported as a failed mutation.
    signal: cmd.startsWith("get_") ? AbortSignal.timeout(20_000) : undefined,
    body: JSON.stringify({ cmd, args }),
  });
}

export const authApi = {
  status: async () => {
    const st = await requestJson<AuthStatus>("/api/auth/status", {
      signal: AbortSignal.timeout(8_000),
    });
    authUnavailable = st.authRequired && !st.authenticated;
    if (authUnavailable) closeEventStream();
    else if (hasAnyEventListeners()) ensureEventStream();
    return st;
  },
  login: async (username: string, password: string, remember: boolean) => {
    const data = await requestJson<{
      token: string;
      username: string;
      expiresAt: number;
      maxAgeSecs: number;
    }>("/api/auth/login", {
      method: "POST",
      body: JSON.stringify({ username, password, remember }),
    });
    setAuthToken(data.token, remember);
    return data;
  },
  logout: async () => {
    const started = session;
    try {
      await requestJson<{ loggedOut: boolean }>("/api/auth/logout", {
        method: "POST",
        body: "{}",
      });
    } finally {
      if (started === session) setAuthToken(null, false);
    }
  },
  setPassword: (username: string, password: string) =>
    requestJson<{ enabled: boolean }>("/api/auth/set-password", {
      method: "POST",
      body: JSON.stringify({ username, password }),
    }),
  changePassword: (currentPassword: string, newPassword: string) =>
    requestJson<{ changed: boolean }>("/api/auth/change-password", {
      method: "POST",
      body: JSON.stringify({ currentPassword, newPassword }),
    }),
  disable: (currentPassword: string) =>
    requestJson<{ enabled: boolean }>("/api/auth/disable", {
      method: "POST",
      body: JSON.stringify({ currentPassword }),
    }),
};

export const localService = {
  isAvailable: isTauriRuntime,
  getStatus: async (): Promise<ServiceStatus | null> => {
    if (!isTauriRuntime()) return null;
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ServiceStatus>("get_local_service_status");
  },
  start: async (): Promise<ServiceStatus> => {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ServiceStatus>("start_local_service");
  },
  stop: async (): Promise<ServiceStatus> => {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ServiceStatus>("stop_local_service");
  },
  restart: async (): Promise<ServiceStatus> => {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ServiceStatus>("restart_local_service");
  },
  setBootEnabled: async (enabled: boolean): Promise<ServiceStatus> => {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<ServiceStatus>("set_local_boot_enabled", { enabled });
  },
  getAutostartStatus: async (): Promise<AppAutostartStatus | null> => {
    if (!isTauriRuntime()) return null;
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<AppAutostartStatus>("get_app_autostart_status");
  },
  setAutostartEnabled: async (enabled: boolean): Promise<AppAutostartStatus> => {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<AppAutostartStatus>("set_app_autostart_enabled", { enabled });
  },
  restartApp: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("restart_app");
  },
};

export const tray = {
  isAvailable: isTauriRuntime,
  /** Puts the tray icon in the state of the tunnel. */
  setStatus: async (
    status: string,
    reachable: boolean,
  ): Promise<void> => {
    if (!isTauriRuntime()) return;
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("set_tray_state", { status, reachable });
  },
  updateMenu: async (snapshot: TraySnapshot): Promise<void> => {
    if (!isTauriRuntime()) return;
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("update_tray_menu", { snapshot });
  },
  onAction: (cb: (event: TrayActionEvent) => void): (() => void) => {
    if (!isTauriRuntime()) return () => {};
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    void import("@tauri-apps/api/event").then(({ listen }) =>
      listen<TrayActionEvent>("lumina-tray-action", (ev) => {
        cb(ev.payload);
      }).then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
    );
    return () => {
      cancelled = true;
      unlisten?.();
    };
  },
};

export const api = {
  getBootstrapState: () => callCommand<BootstrapState>("get_bootstrap_state"),
  addProfileFromContent: (name: string, content: string) =>
    callCommand<Profile>("add_profile_from_content", { name, content }),
  addProfileFromUrl: (name: string, url: string) =>
    callCommand<Profile>("add_profile_from_url", { name, url }),
  updateProfileSubscription: (profileId: string) =>
    callCommand<Profile>("update_profile_subscription", { profileId }),
  updateProfileMeta: (
    profileId: string,
    name: string,
    url: string | null,
    autoUpdateHours?: number
  ) =>
    callCommand<Profile>("update_profile_meta", {
      profileId,
      name,
      url,
      autoUpdateHours,
    }),
  deleteProfile: (profileId: string) =>
    callCommand<void>("delete_profile", { profileId }),
  setActiveProfile: (profileId: string) =>
    callCommand<void>("set_active_profile", { profileId }),
  selectProxyNode: (profileId: string, nodeId: string) =>
    callCommand<void>("select_proxy_node", { profileId, nodeId }),
  testNodeLatency: (profileId: string, nodeId: string) =>
    callCommand<LatencyTestResult>("test_node_latency", { profileId, nodeId }),
  testSetupLatency: (setupId: string) =>
    callCommand<LatencyTestResult>("test_setup_latency", { setupId }),
  websiteMonitor: (
    action: "get" | "configure" | "start" | "check" | "stop",
    config?: MonitorConfig,
    signal?: AbortSignal,
  ) => requestJson<MonitorSnapshot>("/api/command", {
    method: "POST",
    body: JSON.stringify({ cmd: "website_monitor", args: { action, config } }),
    signal,
  }),
  websiteMonitorHistory: (website: string, edges: number[], afterId: number | undefined, signal: AbortSignal) =>
    requestJson<MonitorHistory>("/api/command", {
      method: "POST",
      body: JSON.stringify({ cmd: "website_monitor", args: { action: "history", history: { website, edges, afterId } } }),
      signal,
    }),
  testAllLatencies: (profileId: string) =>
    callCommand<Record<string, LatencyTestResult>>("test_all_latencies", {
      profileId,
    }),
  testNodeSpeed: (profileId: string, nodeId: string) =>
    callCommand<SpeedTestNodeResult>("test_node_speed", {
      profileId,
      nodeId,
    }),
  startSpeedTest: (
    profileId: string,
    nodeIds: string[],
    direction: SpeedTestDirection,
    sizeMb: number,
    limit: number
  ) =>
    callCommand<void>("start_speed_test", {
      profileId,
      nodeIds,
      direction,
      sizeMb,
      limit,
    }),
  cancelSpeedTest: () => callCommand<void>("cancel_speed_test"),
  getActiveAutoNode: () => callCommand<ActiveAutoNode | null>("get_active_auto_node"),
  connect: () => callCommand<void>("connect"),
  disconnect: () => callCommand<void>("disconnect"),
  saveSettings: (settings: AppSettings) =>
    callCommand<AppSettings>("save_settings", { settings }),
  saveRouteRules: (rules: RouteRule[], setupId?: string) =>
    callCommand<RouteRule[]>("save_route_rules", {
      rules,
      ...(setupId ? { setupId } : {}),
    }),
  getSetups: () => callCommand<SetupView[]>("get_setups"),
  createSetup: (name: string, port?: number) =>
    callCommand<SetupView>("create_setup", {
      name,
      ...(port ? { mixedPort: port } : {}),
    }),
  updateSetup: (setup: Setup) => callCommand<SetupView>("update_setup", { setup }),
  setDefaultSetup: (setupId: string) =>
    callCommand<SetupView>("set_default_setup", { setupId }),
  deleteSetup: (setupId: string) =>
    callCommand<void>("delete_setup", { setupId }),
  connectSetup: (setupId: string) =>
    callCommand<void>("connect_setup", { setupId }),
  disconnectSetup: (setupId: string) =>
    callCommand<void>("disconnect_setup", { setupId }),
  exportSetupConfig: (setupId: string) =>
    callCommand<string>("export_setup_config", { setupId }),
  clearLogs: () => callCommand<void>("clear_logs"),
  getCoreInfo: () => callCommand<CoreInfo>("get_core_info"),
  downloadCore: (coreType?: CoreType, tag?: string) =>
    callCommand<CoreInfo>("download_core", {
      ...(coreType ? { coreType } : {}),
      ...(tag ? { tag } : {}),
    }),
  exportActiveSingboxConfig: () =>
    callCommand<string>("export_active_singbox_config"),
  registerWarpAccount: () => callCommand<WarpConfig>("register_warp_account"),
  getServiceStatus: () => callCommand<ServiceStatus>("get_service_status"),
  setStartOnBoot: (enabled: boolean) =>
    callCommand<ServiceStatus>("set_start_on_boot", { enabled }),
  getGroups: () => callCommand<GroupView[]>("get_groups"),
  createGroup: (name: string, kind: GroupKind, profileIds: string[] = []) =>
    callCommand<GroupView>("create_group", { name, kind, profileIds }),
  updateGroup: (
    groupId: string,
    patch: { name?: string; kind?: GroupKind; enabled?: boolean }
  ) =>
    callCommand<GroupView>("update_group", {
      groupId,
      ...patch,
    }),
  deleteGroup: (groupId: string) => callCommand<void>("delete_group", { groupId }),
  setGroupProfiles: (groupId: string, profileIds: string[]) =>
    callCommand<GroupView>("set_group_profiles", { groupId, profileIds }),
  selectGroupMember: (groupId: string, fingerprint: string) =>
    callCommand<GroupView>("select_group_member", { groupId, fingerprint }),
  setActiveGroup: (groupId: string | null) =>
    callCommand<void>("set_active_group", { groupId }),
  saveGroupPolicy: (groupId: string, policy: GroupAutoPolicy) =>
    callCommand<GroupView>("save_group_policy", { groupId, policy }),
  saveGroupChain: (groupId: string, chain: ChainConfig) =>
    callCommand<GroupView>("save_group_chain", { groupId, chain }),
  startGroupSpeedTest: (
    groupId: string,
    direction: SpeedTestDirection,
    sizeMb: number,
    limit: number
  ) =>
    callCommand<void>("start_group_speed_test", {
      groupId,
      direction,
      sizeMb,
      limit,
    }),
  runGroupPolicy: (groupId: string, refresh = false) =>
    callCommand<string>("run_group_policy", { groupId, refresh }),
  cancelGroupPolicy: (groupId: string) =>
    callCommand<void>("cancel_group_policy", { groupId }),
  getGraph: () => callCommand<RoutingGraph>("get_graph"),
  saveGraph: (graph: RoutingGraph, apply = false) =>
    callCommand<GraphSaveResult>("save_graph", { graph, apply }),
  resetGraph: () => callCommand<GraphSaveResult>("reset_graph"),
  getConnections: (setupId?: string) =>
    callCommand<ActiveConnectionsSnapshot>("get_connections", { setupId }),
  closeConnection: (connectionId: string, setupId?: string) =>
    callCommand<void>("close_connection", { connectionId, setupId }),
  closeAllConnections: (setupId?: string) =>
    callCommand<void>("close_all_connections", { setupId }),
  testRoute: (query: string, setupId?: string, port?: number) =>
    callCommand<RouteTestResult>("test_route", { query, setupId, port }),
  runLeakTest: (setupId?: string) =>
    callCommand<LeakTestResult>("run_leak_test", { setupId }),
  getLanShareInfo: (setupId?: string) =>
    callCommand<LanShareInfo>("get_lan_share_info", { setupId }),
  getKillSwitchStatus: () =>
    callCommand<KillSwitchStatus>("get_kill_switch_status"),
  setKillSwitch: (enabled: boolean) =>
    callCommand<KillSwitchStatus>("set_kill_switch", { enabled }),
  exportBackup: () => callCommand<BackupBundle>("export_backup"),
  importBackup: (bundle: BackupBundle) =>
    callCommand<BootstrapState>("import_backup", { bundle }),
  getCurrentNetwork: () => callCommand<NetworkInfo>("get_current_network"),
  getNodeReliability: () =>
    callCommand<Record<string, NodeReliability>>("get_node_reliability"),
  checkCoreUpdate: (coreType?: CoreType) =>
    callCommand<CoreUpdateInfo>("check_core_update", { coreType }),
  upgradeCore: (coreType?: CoreType) =>
    callCommand<CoreInfo>("upgrade_core", { coreType }),
};

const SAVED_HOSTS_KEY = "lumina.savedHosts";

export function loadSavedHosts(): SavedDaemonHost[] {
  const fallback: SavedDaemonHost[] = [
    { id: "local", name: "Local", url: DEFAULT_SERVER_URL },
  ];
  if (typeof window === "undefined") return fallback;
  try {
    const raw = window.localStorage.getItem(SAVED_HOSTS_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as SavedDaemonHost[];
    if (!Array.isArray(parsed) || parsed.length === 0) return fallback;
    return parsed;
  } catch {
    return fallback;
  }
}

export function saveSavedHosts(hosts: SavedDaemonHost[]): void {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(SAVED_HOSTS_KEY, JSON.stringify(hosts));
}

export const deepLinks = {
  onUri: (cb: (uri: string) => void): (() => void) => {
    if (!isTauriRuntime()) return () => {};
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    void import("@tauri-apps/api/event").then(({ listen }) =>
      listen<{ uri?: string }>("lumina-deep-link", (ev) => {
        if (ev.payload?.uri) cb(ev.payload.uri);
      }).then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
    );
    return () => {
      cancelled = true;
      unlisten?.();
    };
  },
};

// Shared SSE client for /api/events
type EventName = "status" | "stats" | "log" | "speed-progress" | "resync";
const eventListeners: Record<EventName, Set<(payload: unknown) => void>> = {
  status: new Set(),
  stats: new Set(),
  log: new Set(),
  "speed-progress": new Set(),
  resync: new Set(),
};

const interruptionListeners = new Set<() => void>();
export function onStreamInterrupted(cb: () => void) {
  interruptionListeners.add(cb);
  return () => { interruptionListeners.delete(cb); };
}

let eventSource: EventSource | null = null;
let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
let reconnectAttempts = 0;

/** The first wait after a broken connection. */
const RECONNECT_BASE_MS = 1000;
/** The longest wait between two tries. */
const RECONNECT_MAX_MS = 30000;

function hasAnyEventListeners(): boolean {
  return (
    eventListeners.status.size > 0 ||
    eventListeners.stats.size > 0 ||
    eventListeners.log.size > 0 ||
    eventListeners["speed-progress"].size > 0 ||
    eventListeners.resync.size > 0
  );
}

function closeEventStream() {
  if (reconnectTimer) {
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }
  if (eventSource) {
    eventSource.close();
    eventSource = null;
  }
}

/**
 * The wait before the next try. It grows with every failed attempt and
 * carries a bit of noise, so many windows do not come back at the same
 * moment.
 */
function reconnectDelay(): number {
  const base = Math.min(
    RECONNECT_MAX_MS,
    RECONNECT_BASE_MS * 2 ** reconnectAttempts,
  );
  reconnectAttempts += 1;
  const jittered = base * (0.75 + Math.random() * 0.5);
  return Math.round(Math.min(RECONNECT_MAX_MS, jittered));
}

export function retryEventStream() {
  if (authUnavailable || !hasAnyEventListeners()) return;
  // Cancel the pending backoff. Only a successful open triggers resync.
  closeEventStream();
  reconnectAttempts = Math.max(1, reconnectAttempts);
  ensureEventStream();
}

export function isStreamReconnecting() {
  return reconnectAttempts > 0;
}

function ensureEventStream() {
  if (typeof window === "undefined" || eventSource || reconnectTimer) return;
  if (authUnavailable) return;
  const token = getAuthToken();
  const baseUrl = getServerUrl();
  const started = session;
  const url = token
    ? `${baseUrl}/api/events?token=${encodeURIComponent(token)}`
    : `${baseUrl}/api/events`;

  const es = new EventSource(url, { withCredentials: true });
  eventSource = es;

  const attach = (name: EventName) => {
    es.addEventListener(name, (e: MessageEvent) => {
      if (eventSource !== es) return;
      try {
        const parsed = JSON.parse(e.data) as { event: string; payload: unknown };
        for (const cb of eventListeners[name]) {
          cb(name === "resync" ? parsed.payload ?? parsed : parsed.payload);
        }
      } catch {
        // ignore malformed event payload
      }
    });
  };

  attach("status");
  attach("stats");
  attach("log");
  attach("speed-progress");
  attach("resync");

  es.onopen = () => {
    if (eventSource !== es) return;
    const recovered = reconnectAttempts > 0;
    reconnectAttempts = 0;
    // The daemon does not replay events missed while the feed was down.
    if (recovered) for (const cb of eventListeners.resync) cb({});
  };

  es.onerror = () => {
    if (eventSource !== es) return;
    es.close();
    eventSource = null;
    if (!hasAnyEventListeners() || authUnavailable) return;
    for (const cb of interruptionListeners) cb();
    reconnectTimer = setTimeout(async () => {
      if (reconnectAttempts >= 2) {
        try {
          // Like all API replies, auth/status wraps its result in data.
          const status = await requestJson<AuthStatus>("/api/auth/status", {
            signal: AbortSignal.timeout(5000),
          });
          if (started !== session || !hasAnyEventListeners() || eventSource) return;
          if (status.authRequired && !status.authenticated) {
            setAuthToken(null, false);
            notifyUnauthorized();
            return;
          }
        } catch {
          // The daemon may still be restarting.
        }
      }
      if (started !== session || !hasAnyEventListeners() || eventSource) return;
      reconnectTimer = null;
      ensureEventStream();
    }, reconnectDelay());
  };
}

function subscribeEvent<T>(name: EventName, cb: (payload: T) => void): () => void {
  const fn = cb as (payload: unknown) => void;
  eventListeners[name].add(fn);
  ensureEventStream();
  return () => {
    eventListeners[name].delete(fn);
    if (!hasAnyEventListeners()) {
      closeEventStream();
      reconnectAttempts = 0;
    }
  };
}

export function onStatusEvent(cb: (status: ConnectionSnapshot) => void) {
  return subscribeEvent<ConnectionSnapshot>("status", cb);
}

export function onResyncEvent(cb: (payload: { skipped?: number }) => void) {
  return subscribeEvent<{ skipped?: number }>("resync", cb);
}

export function onStatsEvent(cb: (stats: TrafficStats) => void) {
  return subscribeEvent<TrafficStats>("stats", cb);
}

export function onLogEvent(cb: (entry: LogEntry) => void) {
  return subscribeEvent<LogEntry>("log", cb);
}

export function onSpeedProgressEvent(cb: (progress: SpeedTestProgress) => void) {
  return subscribeEvent<SpeedTestProgress>("speed-progress", cb);
}
