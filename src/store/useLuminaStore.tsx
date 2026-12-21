import { selectionFailure } from "../lib/proxyList";
import { visiblePoll } from "../lib/visiblePoll";
import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  api,
  authApi,
  deepLinks,
  getServerUrl,
  isStreamReconnecting,
  retryEventStream,
  localService,
  onLogEvent,
  onResyncEvent,
  onSpeedProgressEvent,
  onStatsEvent,
  onStatusEvent,
  onStreamInterrupted,
  onUnauthorized,
  ApiError,
  setServerUrl as persistServerUrl,
  tray,
} from "../lib/tauri";
import type {
  ActiveAutoNode,
  AppAutostartStatus,
  AppSettings,
  AuthStatus,
  ChainConfig,
  ConnectionSnapshot,
  CoreInfo,
  CoreType,
  GroupAutoPolicy,
  GroupKind,
  GroupView,
  GraphDiagnostic,
  GraphSaveResult,
  LatencyTestResult,
  NavTab,
  Profile,
  ProxyNode,
  RouteRule,
  RoutingGraph,
  ServiceStatus,
  Setup,
  SetupView,
  SpeedTestDirection,
  SpeedTestNodeResult,
  ThemeMode,
  WarpConfig,
} from "../types/lumina";
import {
  clearLogBuffer,
  pushLog,
  replaceLogs,
  resetLiveStore,
  resetTraffic,
  setLiveStats,
  setLogBufferSize,
  setSpeedTestProgress,
} from "./liveStore";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  coreType: "singBox",
  proxyMode: "systemProxy",
  mixedPort: 12334,
  httpPort: 12334,
  clashApiPort: 16756,
  allowLan: false,
  proxyListenHost: "0.0.0.0",
  remoteDns: "https://1.1.1.1/dns-query",
  directDns: "1.1.1.1",
  fakeIp: false,
  regionPreset: "bypassLan",
  tlsFragment: false,
  tlsFragmentLength: "10-30",
  tlsFragmentInterval: "10-20ms",
  enableMux: false,
  autoConnect: false,
  minimizeToTray: true,
  customCorePath: null,
  customXrayPath: null,
  customPattcorePath: null,
  customLeafPath: null,
  customMihomoPath: null,
  customConcordPath: null,
  allowInsecure: false,
  autoSelect: true,
  maxActiveServers: 0,
  preferredCountry: null,
  speedTestDirection: "download",
  speedTestSizeMb: 5,
  speedTestLimit: 10,
  chainStatus: "none",
  extraSecurityMode: "warp",
  extraSecurityProfileId: null,
  unblockerMode: "warp",
  unblockerProfileId: null,
  warpConfig: null,
  proxySortBy: "default",
  proxyProtocolFilter: "all",
  showRestingProxies: false,
  logLevelFilter: "all",
  connectionTestUrl: "http://www.gstatic.com/generate_204",
  urlTestIntervalSecs: 300,
  urlTestToleranceMs: 50,
  latencyTestTimeoutMs: 3500,
  ipv6Mode: "preferIpv4",
  bypassLan: true,
  resolveDestination: false,
  tunStack: "system",
  tunMtu: 9000,
  strictRoute: true,
  remoteDnsDomainStrategy: "preferIpv4",
  directDnsDomainStrategy: "preferIpv4",
  independentDnsCache: true,
  enableDnsRouting: true,
  tlsFragmentPackets: "tlshello",
  tlsMixedSniCase: false,
  tlsPadding: false,
  tlsPaddingSize: "100-200",
  muxProtocol: "h2mux",
  muxMaxConnections: 4,
  muxPadding: false,
  coreLogLevel: "info",
  latencyTestConcurrency: 8,
  latencyTestRetries: 1,
  preferTcpPing: false,
  speedTestTimeoutSecs: 30,
  speedTestDownloadUrl: "https://speed.cloudflare.com/__down?bytes={bytes}",
  speedTestUploadUrl: "https://speed.cloudflare.com/__up",
  subscriptionUserAgent: "Lumina/0.1.0",
  dnsRules: [],
  ruleSets: [],
  killSwitchEnabled: false,
  networkRules: [],
  disableHardwareAcceleration: false,
  disableAnimations: false,
  reduceTransparency: false,
  enableThroughputChart: true,
  lowPowerMode: false,
  statsPollIntervalMs: 1000,
  logBufferSize: 600,
  minimalTrayUpdates: false,
  coreMemoryLimitMb: 0,
  coreMaxThreads: 0,
  coreGcPercent: 100,
};

/** The server a group points at right now. */
function activeMemberId(view: GroupView): string | null {
  return view.servers.find((server) => server.active)?.nodeId ?? null;
}

/**
 * Whether two group views hold the same information. Only the fields the UI
 * actually shows are compared, so the poll does not serialise every server of
 * every group just to decide whether to re-render.
 */
function groupsEqual(a: GroupView[], b: GroupView[]): boolean {
  if (a.length !== b.length) return false;
  return a.every((left, index) => {
    const right = b[index];
    if (!right) return false;
    if (left.group.id !== right.group.id) return false;
    if (left.group.activeFingerprint !== right.group.activeFingerprint) return false;
    if (left.running !== right.running || left.isActive !== right.isActive ||
        left.needsReconnect !== right.needsReconnect || left.group.name !== right.group.name ||
        left.group.enabled !== right.group.enabled || left.group.kind !== right.group.kind ||
        left.group.lastSummary !== right.group.lastSummary) return false;
    if (activeMemberId(left) !== activeMemberId(right)) return false;
    if (left.servers.length !== right.servers.length) return false;
    return left.servers.every((server, i) => {
      const other = right.servers[i];
      return (
        other !== undefined &&
        server.nodeId === other.nodeId &&
        server.latencyMs === other.latencyMs &&
        server.name === other.name && server.inGroup === other.inGroup &&
        server.speedMbps === other.speedMbps && server.uploadMbps === other.uploadMbps &&
        server.lastError === other.lastError
      );
    });
  });
}

const VALID_TABS: NavTab[] = [
  "home",
  "proxies",
  "setups",
  "monitoring",
  "profiles",
  "connections",
  "routing",
  "logs",
  "settings",
];

/** How many one-second samples the displayed speed averages over. */
const SPEED_SAMPLES = 4;

const UI_PREFS_KEY = "lumina.uiPrefs";
type UiPrefs = Pick<
  AppSettings,
  "proxySortBy" | "proxyProtocolFilter" | "showRestingProxies" | "logLevelFilter"
>;

function loadLocalUiPrefs(): Partial<UiPrefs> {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(UI_PREFS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Partial<UiPrefs>;
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function saveLocalUiPrefs(s: AppSettings): void {
  if (typeof window === "undefined") return;
  try {
    const prefs: UiPrefs = {
      proxySortBy: s.proxySortBy,
      proxyProtocolFilter: s.proxyProtocolFilter,
      showRestingProxies: s.showRestingProxies,
      logLevelFilter: s.logLevelFilter,
    };
    window.localStorage.setItem(UI_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}

function stripUndefined<T extends object>(obj: T): Partial<T> {
  const out: Partial<T> = {};
  for (const [k, v] of Object.entries(obj)) {
    if (v !== undefined) {
      (out as Record<string, unknown>)[k] = v;
    }
  }
  return out;
}

interface LuminaContextValue {
  loading: boolean;
  activeTab: NavTab;
  setActiveTab: (tab: NavTab) => void;
  profiles: Profile[];
  activeProfileId: string | null;
  activeProfile: Profile | null;
  activeNode: ProxyNode | null;
  settings: AppSettings;
  rules: RouteRule[];
  setups: SetupView[];
  defaultSetup: SetupView | null;
  groups: GroupView[];
  activeGroupId: string | null;
  activeGroup: GroupView | null;
  connection: ConnectionSnapshot;
  resolvedAutoNode: ActiveAutoNode | null;
  resolvedAutoNodeName: string | null;
  pingingAll: boolean;
  coreInfo: CoreInfo;
  toast: { message: string; kind: "info" | "error" | "success" } | null;
  showToast: (message: string, kind?: "info" | "error" | "success") => void;
  dismissToast: () => void;
  previewTheme: (theme: ThemeMode) => void;
  previewPerformance: (prefs: {
    disableAnimations: boolean;
    reduceTransparency: boolean;
  }) => void;
  refreshBootstrap: () => Promise<void>;
  toggleConnect: () => Promise<void>;
  addProfileFromContent: (name: string, content: string) => Promise<void>;
  addProfileFromUrl: (name: string, url: string) => Promise<void>;
  updateProfileSubscription: (profileId: string) => Promise<Profile>;
  updateProfileMeta: (
    profileId: string,
    name: string,
    url: string | null,
    autoUpdateHours?: number
  ) => Promise<void>;
  deleteProfile: (profileId: string) => Promise<void>;
  setActiveProfile: (profileId: string) => Promise<void>;
  selectingNodeId: string | null;
  selectProxyNode: (profileId: string, nodeId: string) => Promise<void>;
  testNodeLatency: (profileId: string, nodeId: string) => Promise<LatencyTestResult>;
  testSetupLatency: (setupId: string) => Promise<LatencyTestResult>;
  getNodeReliability: typeof api.getNodeReliability;
  runLeakTest: typeof api.runLeakTest;
  getLanShareInfo: typeof api.getLanShareInfo;
  getConnections: typeof api.getConnections;
  closeConnection: typeof api.closeConnection;
  closeAllConnections: typeof api.closeAllConnections;
  testAllLatencies: (profileId: string) => Promise<Record<string, LatencyTestResult> | undefined>;
  testNodeSpeed: (
    profileId: string,
    nodeId: string
  ) => Promise<SpeedTestNodeResult>;
  startSpeedTest: (
    profileId: string,
    nodeIds: string[],
    direction: SpeedTestDirection,
    sizeMb: number,
    limit: number
  ) => Promise<void>;
  cancelSpeedTest: () => Promise<void>;
  saveSettings: (next: Partial<AppSettings>) => Promise<void>;
  saveRouteRules: (next: RouteRule[], setupId?: string) => Promise<void>;
  refreshSetups: () => Promise<void>;
  createSetup: (name: string, port?: number) => Promise<void>;
  updateSetup: (setup: Setup) => Promise<void>;
  deleteSetup: (setupId: string) => Promise<void>;
  setDefaultSetup: (setupId: string) => Promise<void>;
  connectSetup: (setupId: string) => Promise<void>;
  disconnectSetup: (setupId: string) => Promise<void>;
  createGroup: (
    name: string,
    kind: GroupKind,
    profileIds?: string[]
  ) => Promise<GroupView>;
  updateGroup: (
    groupId: string,
    patch: { name?: string; kind?: GroupKind; enabled?: boolean }
  ) => Promise<void>;
  deleteGroup: (groupId: string) => Promise<void>;
  setGroupProfiles: (
    groupId: string,
    profileIds: string[]
  ) => Promise<void>;
  selectGroupMember: (groupId: string, fingerprint: string) => Promise<void>;
  setActiveGroup: (groupId: string | null) => Promise<void>;
  saveGroupPolicy: (groupId: string, policy: GroupAutoPolicy) => Promise<void>;
  saveGroupChain: (groupId: string, chain: ChainConfig) => Promise<void>;
  runGroupPolicy: (groupId: string, refresh?: boolean) => Promise<string>;
  cancelGroupPolicy: (groupId: string) => Promise<void>;
  startGroupSpeedTest: (
    groupId: string,
    direction: SpeedTestDirection,
    sizeMb: number,
    limit: number
  ) => Promise<void>;
  clearLogs: () => Promise<void>;
  downloadCore: (coreType?: CoreType, tag?: string) => Promise<void>;
  registerWarpAccount: () => Promise<WarpConfig>;
  graph: RoutingGraph;
  graphDiagnostics: GraphDiagnostic[];
  saveGraph: (graph: RoutingGraph, apply?: boolean) => Promise<GraphSaveResult>;
  resetGraph: () => Promise<GraphSaveResult>;
  addModalOpen: boolean;
  setAddModalOpen: (open: boolean) => void;
  serverUrl: string;
  serviceReachable: boolean;
  feedInterrupted: boolean;
  retryEventStream: () => void;
  toggling: boolean;
  authStatus: AuthStatus | null;
  serviceStatus: ServiceStatus | null;
  appAutostart: AppAutostartStatus | null;
  updateServerUrl: (url: string) => Promise<void>;
  checkConnectionAndAuth: () => Promise<void>;
  login: (username: string, password: string, remember: boolean) => Promise<void>;
  logout: () => Promise<void>;
  setAuthPassword: (username: string, password: string) => Promise<void>;
  changeAuthPassword: (currentPassword: string, newPassword: string) => Promise<void>;
  disableAuth: (currentPassword: string) => Promise<void>;
  refreshServiceStatus: () => Promise<void>;
  toggleStartOnBoot: (enabled: boolean) => Promise<void>;
  toggleAppAutostart: (enabled: boolean) => Promise<void>;
  startLocalService: () => Promise<void>;
  stopLocalService: () => Promise<void>;
  restartLocalService: () => Promise<void>;
}

const LuminaContext = createContext<LuminaContextValue | null>(null);

export function applyThemeClass(theme: ThemeMode) {
  const root = document.documentElement;
  root.classList.remove("dark", "light", "black");
  if (theme === "system") {
    const prefersDark = window.matchMedia(
      "(prefers-color-scheme: dark)"
    ).matches;
    root.classList.add(prefersDark ? "dark" : "light");
  } else {
    root.classList.add(theme);
  }
}

export function applyPerformanceClasses(prefs: {
  disableAnimations: boolean;
  reduceTransparency: boolean;
}) {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.classList.toggle("no-animations", Boolean(prefs.disableAnimations));
  root.classList.toggle("reduce-transparency", Boolean(prefs.reduceTransparency));
}

export function LuminaProvider({ children }: { children: React.ReactNode }) {
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTabState] = useState<NavTab>(() => {
    if (typeof window === "undefined") return "home";
    const raw = window.localStorage.getItem("lumina.activeTab");
    if (raw === "groups" || raw === "chain" || raw === "canvas") return "setups";
    const saved = raw as NavTab | null;
    return saved && VALID_TABS.includes(saved) ? saved : "home";
  });
  const setActiveTab = useCallback((tab: NavTab) => {
    setActiveTabState(tab);
    if (typeof window !== "undefined") {
      window.localStorage.setItem("lumina.activeTab", tab);
    }
  }, []);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [activeProfileId, setActiveProfileId] = useState<string | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const settingsRef = useRef<AppSettings>(settings);
  settingsRef.current = settings;
  const [rules, setRules] = useState<RouteRule[]>([]);
  const [setups, setSetups] = useState<SetupView[]>([]);
  // Read inside the event handlers, which are set up once.
  const defaultSetupIdRef = useRef<string | null>(null);
  const [groups, setGroups] = useState<GroupView[]>([]);
  const [activeGroupId, setActiveGroupId] = useState<string | null>(null);
  const [graph, setGraph] = useState<RoutingGraph>({ version: 1, nodes: [], edges: [] });
  const [graphDiagnostics, setGraphDiagnostics] = useState<GraphDiagnostic[]>([]);
  const [connection, setConnection] = useState<ConnectionSnapshot>({
    status: "disconnected",
  });
  const [coreInfo, setCoreInfo] = useState<CoreInfo>({
    activeCore: "singBox",
    installed: false,
    singbox: { installed: false },
    xray: { installed: false },
    pattcore: { installed: false },
    leaf: { installed: false },
    mihomo: { installed: false },
    concord: { installed: false },
  });
  const [resolvedAutoNode, setResolvedAutoNode] = useState<ActiveAutoNode | null>(null);
  const [pingingAll, setPingingAll] = useState(false);
  const [addModalOpen, setAddModalOpen] = useState(false);
  const [serverUrl, setServerUrlState] = useState<string>(() => getServerUrl());
  const [feedInterrupted, setFeedInterrupted] = useState(false);
  const [toggling, setToggling] = useState(false);
  const togglePending = useRef(false);
  const checkId = useRef(0);
  const snapshotId = useRef(0);
  const statusDuringRefresh = useRef<Map<string, ConnectionSnapshot> | null>(null);
  const speedWindow = useRef<{ up: number; down: number }[]>([]);
  const [serviceReachable, setServiceReachable] = useState(true);
  const [authStatus, setAuthStatus] = useState<AuthStatus | null>(null);
  const [serviceStatus, setServiceStatus] = useState<ServiceStatus | null>(null);
  const [appAutostart, setAppAutostart] = useState<AppAutostartStatus | null>(null);
  const [toast, setToast] = useState<{
    message: string;
    kind: "info" | "error" | "success";
  } | null>(null);

  const dismissToast = useCallback(() => setToast(null), []);

  // The toast hides itself. The timer is kept so a second toast does not
  // leave the first one running, and so nothing fires after unmount.
  const toastTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const showToast = useCallback(
    (message: string, kind: "info" | "error" | "success" = "info") => {
      setToast({ message, kind });
      if (toastTimerRef.current !== null) {
        clearTimeout(toastTimerRef.current);
      }
      toastTimerRef.current = setTimeout(() => {
        toastTimerRef.current = null;
        setToast((cur) => (cur?.message === message ? null : cur));
      }, 3800);
    },
    []
  );

  useEffect(
    () => () => {
      if (toastTimerRef.current !== null) {
        clearTimeout(toastTimerRef.current);
        toastTimerRef.current = null;
      }
    },
    []
  );

  const refreshAutostartStatus = useCallback(async () => {
    const local = await localService.getAutostartStatus().catch(() => null);
    setAppAutostart(local);
  }, []);

  const refreshServiceStatus = useCallback(async () => {
    try {
      const local = await localService.getStatus();
      if (local) {
        setServiceStatus(local);
        await refreshAutostartStatus();
        return;
      }
      const remote = await api.getServiceStatus();
      setServiceStatus(remote);
    } catch {
      // ignore if unreachable or unauthenticated
    }
  }, [refreshAutostartStatus]);

  const refreshBootstrap = useCallback(async () => {
    const id = ++snapshotId.current;
    const updates = new Map<string, ConnectionSnapshot>();
    statusDuringRefresh.current = updates;
    try {
      const data = await api.getBootstrapState();
      if (id !== snapshotId.current) return;
      setProfiles(data.profiles);
      setActiveProfileId(data.activeProfileId ?? null);
      const mergedSettings: AppSettings = {
        ...DEFAULT_SETTINGS,
        ...loadLocalUiPrefs(),
        ...stripUndefined(data.settings),
      };
      settingsRef.current = mergedSettings;
      setSettings(mergedSettings);
      setRules(data.rules);
      const nextSetups = data.setups ?? [];
      const nextDefault = nextSetups.find((s) => s.default) ?? nextSetups[0];
      const changed = defaultSetupIdRef.current !== nextDefault?.id;
      // A second setup can change while the default is being read. Merge
      // only the newer events for each setup into the returned snapshot.
      const connection = updates.get(nextDefault?.id ?? "") ?? data.connection;
      if (changed || connection.status !== "connected") {
        speedWindow.current = [];
        resetTraffic();
      }
      defaultSetupIdRef.current = nextDefault?.id ?? null;
      setConnection(connection);
      setSetups(nextSetups.map((setup) => {
        const update = updates.get(setup.id);
        return update ? {
          ...setup,
          status: update.status,
          activeNodeName: update.activeNodeName,
          activeGroupName: update.activeGroupName,
        } : setup;
      }));
      setGroups(data.groups ?? []);
      setActiveGroupId(data.activeGroupId ?? null);
      if (data.graph) {
        setGraph(data.graph);
      }
      setCoreInfo(data.coreInfo);
      setLogBufferSize(mergedSettings.logBufferSize);
      replaceLogs(data.logs);
      applyThemeClass(mergedSettings.theme);
      applyPerformanceClasses(mergedSettings);
      setServiceReachable(true);
      setFeedInterrupted(isStreamReconnecting());
    } catch (err) {
      if (id !== snapshotId.current || (err instanceof ApiError && err.status === 401)) return;
      setServiceReachable(false);
      showToast(String(err), "error");
    } finally {
      if (statusDuringRefresh.current === updates) statusDuringRefresh.current = null;
    }
  }, [showToast]);

  // --- setups ---------------------------------------------------------------

  const refreshSetups = useCallback(async () => {
    const views = await api.getSetups();
    setSetups(views);
  }, []);

  const checkConnectionAndAuth = useCallback(async () => {
    const id = ++checkId.current;
    snapshotId.current++;
    setLoading(true);
    try {
      const st = await authApi.status();
      if (id !== checkId.current) return;
      setServiceReachable(true);
      setAuthStatus(st);
      if (!st.authRequired || st.authenticated) {
        void refreshServiceStatus();
        await refreshBootstrap();
      } else {
        const local = await localService.getStatus().catch(() => null);
        if (local) setServiceStatus(local);
        await refreshAutostartStatus();
      }
    } catch {
      if (id !== checkId.current) return;
      setServiceReachable(false);
      setAuthStatus(null);
      const local = await localService.getStatus().catch(() => null);
      if (local) setServiceStatus(local);
      await refreshAutostartStatus();
    } finally {
      if (id === checkId.current) setLoading(false);
    }
  }, [refreshBootstrap, refreshServiceStatus, refreshAutostartStatus]);

  const updateServerUrl = useCallback(
    async (url: string) => {
      try {
        setServerUrlState(persistServerUrl(url));
      } catch {
        showToast("Enter a valid HTTP or HTTPS service URL.", "error");
        return;
      }
      setAuthStatus(null);
      setConnection({ status: "disconnected" });
      setResolvedAutoNode(null);
      setFeedInterrupted(false);
      speedWindow.current = [];
      resetLiveStore();
      await checkConnectionAndAuth();
    },
    [checkConnectionAndAuth, showToast]
  );

  const login = useCallback(
    async (username: string, password: string, remember: boolean) => {
      await authApi.login(username, password, remember);
      await checkConnectionAndAuth();
    },
    [checkConnectionAndAuth]
  );

  const logout = useCallback(async () => {
    await authApi.logout();
    speedWindow.current = [];
    resetLiveStore();
    setAuthStatus((prev) =>
      prev
        ? { ...prev, authenticated: false }
        : { authRequired: true, authenticated: false, enabled: true }
    );
  }, []);

  const setAuthPassword = useCallback(
    async (username: string, password: string) => {
      await authApi.setPassword(username, password);
      const st = await authApi.status();
      setAuthStatus(st);
      showToast("Login protection enabled", "success");
    },
    [showToast]
  );

  const changeAuthPassword = useCallback(
    async (currentPassword: string, newPassword: string) => {
      await authApi.changePassword(currentPassword, newPassword);
      showToast("Password updated", "success");
    },
    [showToast]
  );

  const disableAuth = useCallback(
    async (currentPassword: string) => {
      await authApi.disable(currentPassword);
      const st = await authApi.status();
      setAuthStatus(st);
      showToast("Login protection disabled", "info");
    },
    [showToast]
  );

  const toggleStartOnBoot = useCallback(
    async (enabled: boolean) => {
      try {
        const st = localService.isAvailable()
          ? await localService.setBootEnabled(enabled)
          : await api.setStartOnBoot(enabled);
        setServiceStatus(st);
        showToast(
          enabled
            ? "luminad service will start on boot"
            : "Start on boot disabled",
          "success"
        );
      } catch (err) {
        showToast(String(err), "error");
      }
    },
    [showToast]
  );

  const toggleAppAutostart = useCallback(
    async (enabled: boolean) => {
      try {
        const st = await localService.setAutostartEnabled(enabled);
        setAppAutostart(st);
        showToast(
          enabled
            ? "Lumina will start with your session"
            : "Lumina will no longer start with your session",
          "success"
        );
      } catch (err) {
        showToast(String(err), "error");
      }
    },
    [showToast]
  );

  const startLocalService = useCallback(async () => {
    try {
      const st = await localService.start();
      setServiceStatus(st);
      await new Promise((r) => setTimeout(r, 400));
      await checkConnectionAndAuth();
      showToast("luminad service started", "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  }, [checkConnectionAndAuth, showToast]);

  const stopLocalService = useCallback(async () => {
    try {
      const st = await localService.stop();
      setServiceStatus(st);
      setServiceReachable(false);
      showToast("luminad service stopped", "info");
    } catch (err) {
      showToast(String(err), "error");
    }
  }, [showToast]);

  const restartLocalService = useCallback(async () => {
    try {
      const st = await localService.restart();
      setServiceStatus(st);
      await new Promise((r) => setTimeout(r, 500));
      await checkConnectionAndAuth();
      showToast("luminad service restarted", "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  }, [checkConnectionAndAuth, showToast]);

  useEffect(() => {
    void checkConnectionAndAuth();
    return onUnauthorized(() => {
      snapshotId.current++;
      speedWindow.current = [];
      resetLiveStore();
      setAuthStatus((prev) =>
        prev
          ? { ...prev, authRequired: true, authenticated: false }
          : { authRequired: true, authenticated: false, enabled: true }
      );
    });
  }, [checkConnectionAndAuth]);

  const isAuthorized =
    serviceReachable && !!authStatus && (!authStatus.authRequired || authStatus.authenticated);

  const live = isAuthorized && !feedInterrupted;
  useEffect(() => {
    if (serviceReachable || loading) return;
    // Probe without unmounting the offline screen or losing a typed URL.
    const poll = visiblePoll(async (current) => {
      await authApi.status();
      if (current()) await checkConnectionAndAuth();
    }, () => 10_000, false);
    return poll.stop;
  }, [serviceReachable, loading, checkConnectionAndAuth]);

  // The tray icon says whether Lumina is proxying: the mark in colour while
  // a setup is up, the grey one while nothing is. A service that cannot be
  // reached has no tunnel either.
  const tunnelStatus = connection.status;
  const someSetupUp = setups.some((s) => s.status === "connected");
  const defSetup = setups.find((s) => s.default) ?? setups[0];
  const activeTrayLabel =
    connection.activeNodeName ||
    defSetup?.activeNodeName ||
    defSetup?.name ||
    "";
  useEffect(() => {
    const up = live && (tunnelStatus === "connected" || someSetupUp);
    if (settings.minimalTrayUpdates) {
      void tray.setStatus(up ? "connected" : "disconnected", live);
      return;
    }
    void tray.updateMenu({
      connected: up,
      reachable: live,
      activeLabel: activeTrayLabel,
      setups: setups.map((s) => ({
        id: s.id,
        name: s.name,
        connected: s.status === "connected",
        isDefault: s.default,
      })),
    });
  }, [
    tunnelStatus,
    someSetupUp,
    live,
    activeTrayLabel,
    setups,
    settings.minimalTrayUpdates,
  ]);

  const profilesRef = useRef<Profile[]>(profiles);
  profilesRef.current = profiles;

  // All three operations update autoSelect. A filter save or subscription
  // resync must not restore an old value after a confirmed switch.
  const settingsQueue = useRef(Promise.resolve());
  const enqueueSettingsUpdate = useCallback((operation: () => Promise<void>) => {
    const write = settingsQueue.current.then(() => {
      if (serverUrl !== getServerUrl()) throw new Error("Service changed before settings could be saved.");
      return operation();
    });
    settingsQueue.current = write.catch(() => {});
    return write;
  }, [serverUrl]);

  const wakeGroups = useRef<(() => void) | undefined>(undefined);
  const wakeRoute = useRef<(() => void) | undefined>(undefined);
  useEffect(() => {
    if (!isAuthorized) return;
    let groupsRefreshTimer: ReturnType<typeof setTimeout> | null = null;
    const scheduleGroupsRefresh = () => {
      if (groupsRefreshTimer !== null) return;
      groupsRefreshTimer = setTimeout(() => {
        groupsRefreshTimer = null;
        wakeGroups.current?.();
        wakeRoute.current?.();
      }, 300);
    };
    const unlisteners: (() => void)[] = [
      onStreamInterrupted(() => {
        setFeedInterrupted(true);
        speedWindow.current = [];
        resetTraffic();
        setSpeedTestProgress(null);
      }),
      onResyncEvent(() => {
        void enqueueSettingsUpdate(refreshBootstrap).catch(() => {});
      }),
      onStatusEvent((snap) => {
        const setupId = snap.setupId ?? defaultSetupIdRef.current;
        statusDuringRefresh.current?.set(setupId ?? "", snap);
        if (setupId) {
          // Every setup has its own state. The one that is not the default
          // only shows up in its own card. The list keeps its identity when
          // the event changed nothing, so the pages that watch it do not
          // run again for an event that was about another setup.
          setSetups((prev) => {
            const index = prev.findIndex((s) => s.id === setupId);
            if (index === -1) return prev;
            const current = prev[index];
            const status = snap.status;
            const activeNodeName = snap.activeNodeName ?? null;
            const activeGroupName =
              snap.activeGroupName ?? null;
            if (
              current.status === status &&
              current.activeNodeName === activeNodeName &&
              current.activeGroupName === activeGroupName
            ) {
              return prev;
            }
            const next = [...prev];
            next[index] = { ...current, status, activeNodeName, activeGroupName };
            return next;
          });
        }
        if (!setupId || setupId === defaultSetupIdRef.current) {
          if (snap.status !== "connected") {
            speedWindow.current = [];
            resetTraffic();
            setResolvedAutoNode(null);
          }
          setConnection(snap);
        }
        if (
          snap.status === "connected" ||
          snap.status === "disconnected" ||
          snap.status === "error"
        ) {
          scheduleGroupsRefresh();
        }
      }),
      onStatsEvent((s) => {
        const setupId = s.setupId ?? null;
        if (setupId && setupId !== defaultSetupIdRef.current) return;
        if (!s.uptimeSecs && !s.totalDown && !s.totalUp) {
          speedWindow.current = [];
          resetTraffic();
          return;
        }
        speedWindow.current = [
          ...speedWindow.current,
          { up: s.upSpeed, down: s.downSpeed },
        ].slice(-SPEED_SAMPLES);
        const count = speedWindow.current.length;
        const upSpeed = Math.round(
          speedWindow.current.reduce((sum, sample) => sum + sample.up, 0) /
            count,
        );
        const downSpeed = Math.round(
          speedWindow.current.reduce((sum, sample) => sum + sample.down, 0) /
            count,
        );
        setLiveStats({ ...s, upSpeed, downSpeed });
      }),
      onLogEvent((entry) => {
        pushLog(entry);
        if (entry.source === "health") {
          scheduleGroupsRefresh();
        }
      }),
      onSpeedProgressEvent((prog) => {
        setSpeedTestProgress(prog.running ? prog : null);
        if (prog.lastNodeId) {
          const nodeId = prog.lastNodeId;
          setProfiles((prev) => {
            // The owner is the profile that holds the node. A group test
            // reports the group id, so the profile id never matches and
            // every profile used to be rebuilt on every progress event.
            const owner = prev.find((p) =>
              p.nodes.some((n) => n.id === nodeId)
            );
            if (!owner) return prev;
            return prev.map((p) =>
              p.id === owner.id
                ? {
                    ...p,
                    nodes: p.nodes.map((n) =>
                      n.id === nodeId
                        ? {
                            ...n,
                            speedMbps:
                              prog.downloadMbps !== undefined &&
                              prog.downloadMbps !== null
                                ? prog.downloadMbps
                                : n.speedMbps,
                            uploadMbps:
                              prog.uploadMbps !== undefined &&
                              prog.uploadMbps !== null
                                ? prog.uploadMbps
                                : n.uploadMbps,
                            lastError:
                              prog.lastError !== undefined
                                ? prog.lastError
                                : prog.downloadMbps != null || prog.uploadMbps != null
                                  ? null
                                  : n.lastError,
                          }
                        : n
                    ),
                  }
                : p
            );
          });
          if (prog.groupId) {
            setGroups((prev) =>
              prev.map((gv) =>
                gv.group.id === prog.groupId
                  ? {
                      ...gv,
                      servers: gv.servers.map((s) =>
                        s.nodeId === prog.lastNodeId
                          ? {
                              ...s,
                              speedMbps:
                                prog.downloadMbps !== undefined &&
                                prog.downloadMbps !== null
                                  ? prog.downloadMbps
                                  : s.speedMbps,
                              uploadMbps:
                                prog.uploadMbps !== undefined &&
                                prog.uploadMbps !== null
                                  ? prog.uploadMbps
                                  : s.uploadMbps,
                              lastError:
                                prog.lastError !== undefined
                                  ? prog.lastError
                                  : prog.downloadMbps != null || prog.uploadMbps != null
                                    ? null
                                    : s.lastError,
                            }
                          : s
                      ),
                    }
                  : gv
              )
            );
          }
        }
        if (!prog.running) {
          void api.getGroups().then(setGroups).catch(() => {});
          void api.getSetups().then(setSetups).catch(() => {});
          showToast(
            `Speed test finished (${prog.completed}/${prog.total})`,
            "success"
          );
        }
      }),
    ];
    return () => {
      if (groupsRefreshTimer !== null) {
        clearTimeout(groupsRefreshTimer);
      }
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [isAuthorized, serverUrl, showToast, refreshBootstrap, enqueueSettingsUpdate]);

  useEffect(() => {
    applyThemeClass(settings.theme);
    applyPerformanceClasses(settings);
    setLogBufferSize(settings.logBufferSize);
    if (settings.theme !== "system" || typeof window === "undefined" || !window.matchMedia) {
      return;
    }
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => applyThemeClass("system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [
    settings.theme,
    settings.disableAnimations,
    settings.reduceTransparency,
    settings.logBufferSize,
  ]);

  // A group with no active server may simply be unused. Only accelerate
  // polling for an active, unresolved group, never the entire library.
  const waitingForGroup = groups.some((g) => g.group.id === connection.activeGroupId &&
    connection.status === "connected" && g.group.kind !== "select" &&
    g.servers.length > 0 && !activeMemberId(g));

  useEffect(() => {
    if (!live) return;
    const poll = visiblePoll(async (current) => {
      const next = await api.getGroups();
      if (current()) setGroups((prev) => groupsEqual(prev, next) ? prev : next);
    }, () => waitingForGroup ? 3000 : settings.lowPowerMode ? 90_000 : 30_000, false);
    wakeGroups.current = poll.wake;
    return () => {
      wakeGroups.current = undefined;
      poll.stop();
    };
  }, [live, serverUrl, settings.lowPowerMode, waitingForGroup]);

  useEffect(() => {
    setResolvedAutoNode(null);
    if (!live || connection.status !== "connected" ||
        (!settings.autoSelect && !connection.activeGroupId)) return;
    let misses = 0;
    const poll = visiblePoll(async (current) => {
      const node = await api.getActiveAutoNode();
      misses = node ? 0 : misses + 1;
      if (current()) setResolvedAutoNode((prev) =>
        prev?.profileId === node?.profileId && prev?.nodeId === node?.nodeId &&
        prev?.name === node?.name && prev?.latencyMs === node?.latencyMs ? prev : node);
    }, () => misses > 0 && misses <= 4 ? 1000 : settings.lowPowerMode ? 12_000 : 4000);
    wakeRoute.current = poll.wake;
    return () => {
      wakeRoute.current = undefined;
      poll.stop();
    };
  }, [live, serverUrl, connection.status, connection.setupId, connection.activeProfileId,
    connection.activeGroupId, connection.connectedSince, settings.autoSelect, settings.lowPowerMode]);

  const activeProfile = useMemo(
    () => profiles.find((p) => p.id === activeProfileId) ?? null,
    [profiles, activeProfileId]
  );

  const activeNode = useMemo(() => {
    if (!activeProfile) return null;
    return (
      activeProfile.nodes.find((n) => n.id === activeProfile.activeNodeId) ??
      activeProfile.nodes[0] ??
      null
    );
  }, [activeProfile]);

  const activeGroup = useMemo(
    () => groups.find((g) => g.group.id === activeGroupId) ?? null,
    [groups, activeGroupId]
  );

  // The name of the server the automatic selection picked.
  const resolvedAutoNodeName = resolvedAutoNode?.name ?? null;

  // The setup that holds the system proxy. Everything the interface shows
  // as "the tunnel" follows it.
  const defaultSetup = useMemo(
    () => setups.find((s) => s.default) ?? setups[0] ?? null,
    [setups]
  );

  // Read inside the event handlers, which are set up once.
  defaultSetupIdRef.current = defaultSetup?.id ?? null;

  // The big switch on the home page belongs to the default setup. The other
  // setups keep whatever state they are in.
  const toggleConnect = useCallback(async () => {
    if (togglePending.current || connection.status === "connecting" || connection.status === "disconnecting") return;
    togglePending.current = true;
    setToggling(true);
    const setupId = defaultSetupIdRef.current;
    try {
      if (connection.status === "connected") {
        if (setupId) {
          await api.disconnectSetup(setupId);
        } else {
          await api.disconnect();
        }
      } else if (setupId) {
        await api.connectSetup(setupId);
      } else {
        await api.connect();
      }
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      togglePending.current = false;
      setToggling(false);
    }
  }, [connection.status, showToast]);

  const addProfileFromContent = useCallback(
    async (name: string, content: string) => {
      const created = await api.addProfileFromContent(name, content);
      setProfiles((prev) => [...prev, created]);
      setActiveProfileId((cur) => cur ?? created.id);
      setSetups((prev) => prev.map((s) => s.default && !s.profileId ? { ...s, profileId: created.id } : s));
      showToast(
        `Added "${created.name}" (${created.nodes.length} nodes)`,
        "success"
      );
    },
    [showToast]
  );

  const addProfileFromUrl = useCallback(
    async (name: string, url: string) => {
      const created = await api.addProfileFromUrl(name, url);
      setProfiles((prev) => [...prev, created]);
      setActiveProfileId((cur) => cur ?? created.id);
      setSetups((prev) => prev.map((s) => s.default && !s.profileId ? { ...s, profileId: created.id } : s));
      showToast(
        `Imported "${created.name}" (${created.nodes.length} nodes)`,
        "success"
      );
    },
    [showToast]
  );

  const updateProfileSubscription = useCallback(
    async (profileId: string) => {
      const updated = await api.updateProfileSubscription(profileId);
      setProfiles((prev) =>
        prev.map((p) => (p.id === profileId ? updated : p))
      );
      void api.getGroups().then(setGroups).catch(() => {});
      void api.getSetups().then(setSetups).catch(() => {});
      showToast(`Updated "${updated.name}"`, "success");
      return updated;
    },
    [showToast]
  );

  const updateProfileMeta = useCallback(
    async (
      profileId: string,
      name: string,
      url: string | null,
      autoUpdateHours?: number
    ) => {
      const updated = await api.updateProfileMeta(
        profileId,
        name,
        url,
        autoUpdateHours
      );
      setProfiles((prev) =>
        prev.map((p) => (p.id === profileId ? updated : p))
      );
    },
    [showToast]
  );

  const deleteProfile = useCallback(
    async (profileId: string) => {
      await api.deleteProfile(profileId);
      const next = profilesRef.current.filter((p) => p.id !== profileId);
      setProfiles(next);
      setActiveProfileId((cur) =>
        cur === profileId ? (next[0]?.id ?? null) : cur
      );
      await refreshSetups();
      showToast("Profile deleted", "info");
    },
    [showToast, refreshSetups]
  );

  const setActiveProfile = useCallback(
    async (profileId: string) => {
      await api.setActiveProfile(profileId);
      setActiveProfileId(profileId);
      setActiveGroupId(null);
      await refreshSetups();
    },
    [refreshSetups]
  );

  const selecting = useRef(false);
  const [selectingNodeId, setSelectingNodeId] = useState<string | null>(null);
  const selectProxyNode = useCallback(
    async (profileId: string, nodeId: string) => {
      if (selecting.current) return;
      selecting.current = true;
      setSelectingNodeId(nodeId);
      try {
        await enqueueSettingsUpdate(async () => {
          await api.selectProxyNode(profileId, nodeId);
          const isAuto = nodeId === "auto";
          settingsRef.current = { ...settingsRef.current, autoSelect: isAuto };
          setSettings(settingsRef.current);
          setActiveProfileId(profileId);
          setActiveGroupId(null);
          setConnection((prev) => ({ ...prev, activeGroupId: null, activeGroupName: null }));
          if (isAuto) {
            setResolvedAutoNode(null);
            wakeRoute.current?.();
          } else {
            setProfiles((prev) => prev.map((p) =>
              p.id === profileId ? { ...p, activeNodeId: nodeId } : p
            ));
          }
          void refreshSetups().catch(() => {});
        });
      } catch (error) {
        const status = error instanceof ApiError ? error.status : undefined;
        const message = selectionFailure(error, status);
        const stale = /^(node|profile) not found\.?$/i.test(message);
        if ((stale || status === 0) && getServerUrl() === serverUrl) {
          // A lost response may hide a successful switch. Read back the
          // authoritative state without ever replaying the mutation.
          await enqueueSettingsUpdate(refreshBootstrap);
          if (stale) throw new Error("The subscription changed. Choose a server from the updated list.");
        }
        throw new Error(message);
      } finally {
        selecting.current = false;
        setSelectingNodeId(null);
      }
    },
    [enqueueSettingsUpdate, refreshSetups, refreshBootstrap, serverUrl]
  );

  function normalizeLatencyResult(raw: unknown): LatencyTestResult {
    if (raw && typeof raw === "object") {
      const obj = raw as { latencyMs?: unknown; error?: unknown };
      return {
        latencyMs: typeof obj.latencyMs === "number" ? obj.latencyMs : null,
        error: typeof obj.error === "string" ? obj.error : null,
      };
    }
    if (typeof raw === "number") {
      return { latencyMs: raw, error: null };
    }
    return {
      latencyMs: null,
      error: "Test failed (restart luminad service for detailed errors)",
    };
  }

  function normalizeSpeedResult(raw: unknown): SpeedTestNodeResult {
    if (Array.isArray(raw)) {
      const down = typeof raw[0] === "number" ? raw[0] : null;
      const up = typeof raw[1] === "number" ? raw[1] : null;
      return {
        downloadMbps: down,
        uploadMbps: up,
        error:
          down == null && up == null
            ? "Speed test failed (restart luminad service for detailed errors)"
            : null,
      };
    }
    if (raw && typeof raw === "object") {
      const obj = raw as {
        downloadMbps?: unknown;
        uploadMbps?: unknown;
        error?: unknown;
      };
      return {
        downloadMbps:
          typeof obj.downloadMbps === "number" ? obj.downloadMbps : null,
        uploadMbps: typeof obj.uploadMbps === "number" ? obj.uploadMbps : null,
        error: typeof obj.error === "string" ? obj.error : null,
      };
    }
    return {
      downloadMbps: null,
      uploadMbps: null,
      error: "Speed test failed",
    };
  }

  const testSetupLatency = useCallback(
    async (setupId: string): Promise<LatencyTestResult> => {
      const res = normalizeLatencyResult(await api.testSetupLatency(setupId));
      return res;
    },
    []
  );

  const testNodeLatency = useCallback(
    async (profileId: string, nodeId: string): Promise<LatencyTestResult> => {
      try {
        const res = normalizeLatencyResult(
          await api.testNodeLatency(profileId, nodeId)
        );
        const nodeName =
          profilesRef.current
            .find((p) => p.id === profileId)
            ?.nodes.find((n) => n.id === nodeId)?.name ?? "";
        setProfiles((prev) =>
          prev.map((p) =>
            p.id === profileId
              ? {
                  ...p,
                  nodes: p.nodes.map((n) =>
                    n.id === nodeId
                      ? {
                          ...n,
                          latencyMs: res.latencyMs ?? null,
                          lastError: res.error ?? null,
                        }
                      : n
                  ),
                }
              : p
          )
        );
        // A group keeps its own copy of the servers it follows: the reading
        // has to land there too, or the group page shows the old number.
        setGroups((prev) =>
          prev.map((view) => {
            if (!view.servers.some((s) => s.nodeId === nodeId)) return view;
            return {
              ...view,
              servers: view.servers.map((s) =>
                s.nodeId === nodeId
                  ? {
                      ...s,
                      latencyMs: res.latencyMs ?? null,
                      lastError: res.error ?? null,
                    }
                  : s
              ),
            };
          })
        );
        // The automatic selection keeps its own copy of the reading too.
        setResolvedAutoNode((prev) =>
          prev && prev.nodeId === nodeId
            ? { ...prev, latencyMs: res.latencyMs ?? null }
            : prev
        );
        if (res.error) {
          showToast(
            nodeName ? `${nodeName}: ${res.error}` : res.error,
            "error"
          );
        }
        return res;
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        showToast(msg, "error");
        return { latencyMs: null, error: msg };
      }
    },
    [showToast]
  );

  const testAllLatencies = useCallback(
    async (profileId: string) => {
      if (pingingAll) return;
      setPingingAll(true);
      try {
        const rawResults = await api.testAllLatencies(profileId);
        const normalized: Record<string, LatencyTestResult> = {};
        let okCount = 0;
        let failCount = 0;
        let firstError: string | null = null;

        for (const [id, raw] of Object.entries(rawResults ?? {})) {
          const res = normalizeLatencyResult(raw);
          normalized[id] = res;
          if (res.latencyMs !== null && res.latencyMs !== undefined) {
            okCount += 1;
          } else {
            failCount += 1;
            if (!firstError && res.error) {
              firstError = res.error;
            }
          }
        }

        setProfiles((prev) =>
          prev.map((p) =>
            p.id === profileId
              ? {
                  ...p,
                  nodes: p.nodes.map((n) =>
                    n.id in normalized
                      ? {
                          ...n,
                          latencyMs: normalized[n.id].latencyMs ?? null,
                          lastError: normalized[n.id].error ?? null,
                        }
                      : n
                  ),
                }
              : p
          )
        );

        if (failCount === 0) {
          showToast(`Latency test complete (${okCount} ok)`, "success");
        } else if (okCount === 0) {
          showToast(
            `All ${failCount} servers failed: ${firstError ?? "Unknown error"}`,
            "error"
          );
        } else {
          showToast(
            `Latency test: ${okCount} ok, ${failCount} failed (${firstError ?? "check Logs"})`,
            "info"
          );
        }
        return normalized;
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "error");
      } finally {
        setPingingAll(false);
      }
    },
    [pingingAll, showToast]
  );

  const testNodeSpeed = useCallback(
    async (profileId: string, nodeId: string): Promise<SpeedTestNodeResult> => {
      try {
        const res = normalizeSpeedResult(
          await api.testNodeSpeed(profileId, nodeId)
        );
        if (nodeId !== "auto") {
          setProfiles((prev) =>
            prev.map((p) =>
              p.id === profileId
                ? {
                    ...p,
                    nodes: p.nodes.map((n) =>
                      n.id === nodeId
                        ? {
                            ...n,
                            speedMbps:
                              res.downloadMbps !== undefined &&
                              res.downloadMbps !== null
                                ? res.downloadMbps
                                : n.speedMbps,
                            uploadMbps:
                              res.uploadMbps !== undefined &&
                              res.uploadMbps !== null
                                ? res.uploadMbps
                                : n.uploadMbps,
                            lastError:
                              res.error !== undefined
                                ? res.error
                                : res.downloadMbps != null ||
                                    res.uploadMbps != null
                                  ? null
                                  : n.lastError,
                          }
                        : n
                    ),
                  }
                : p
            )
          );
        }
        if (res.error) {
          showToast(res.error, "error");
        }
        return res;
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        showToast(msg, "error");
        return { downloadMbps: null, uploadMbps: null, error: msg };
      }
    },
    [showToast]
  );

  const startSpeedTest = useCallback(
    async (
      profileId: string,
      nodeIds: string[],
      direction: SpeedTestDirection,
      sizeMb: number,
      limit: number
    ) => {
      setSettings((prev) => ({
        ...prev,
        speedTestDirection: direction,
        speedTestSizeMb: sizeMb,
        speedTestLimit: limit,
      }));
      try {
        await api.startSpeedTest(profileId, nodeIds, direction, sizeMb, limit);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "error");
        throw err;
      }
    },
    [showToast]
  );

  const cancelSpeedTest = useCallback(async () => {
    await api.cancelSpeedTest();
  }, []);

  const saveSettings = useCallback((patch: Partial<AppSettings>) => {
    return enqueueSettingsUpdate(async () => {
      const prev = settingsRef.current;
      const next = { ...prev, ...patch };
      const coreConfigChanged =
        prev.coreType !== next.coreType ||
        prev.customCorePath !== next.customCorePath ||
        prev.customXrayPath !== next.customXrayPath ||
        prev.customPattcorePath !== next.customPattcorePath ||
        prev.customLeafPath !== next.customLeafPath ||
        prev.customMihomoPath !== next.customMihomoPath ||
        prev.customConcordPath !== next.customConcordPath;
      const saved = await api.saveSettings(next);
      const merged = { ...DEFAULT_SETTINGS, ...next, ...stripUndefined(saved) };
      settingsRef.current = merged;
      saveLocalUiPrefs(merged);
      setSettings(merged);
      applyThemeClass(merged.theme);
      applyPerformanceClasses(merged);
      setLogBufferSize(merged.logBufferSize);
      if (coreConfigChanged) {
        void api.getCoreInfo().then(setCoreInfo).catch(() => {});
      }
    });
  }, [enqueueSettingsUpdate]);

  const saveRouteRules = useCallback(
    async (next: RouteRule[], setupId?: string) => {
      const target = setupId ?? null;
      const saved = await api.saveRouteRules(next, target ?? undefined);
      setSetups((prev) => {
        if (!target) return prev;
        return prev.map((s) => (s.id === target ? { ...s, rules: saved } : s));
      });
      if (!target || target === defaultSetupIdRef.current) {
        setRules(saved);
      }
    },
    []
  );

  const createSetup = useCallback(async (name: string, port?: number) => {
    const view = await api.createSetup(name, port);
    setSetups((prev) => [...prev, view]);
    showToast(`Created setup "${view.name}"`, "success");
  }, [showToast]);

  const updateSetup = useCallback(async (setup: Setup) => {
    const view = await api.updateSetup(setup);
    if (view.default) setSettings((prev) => ({ ...prev, mixedPort: view.mixedPort, httpPort: view.httpPort }));
    setSetups((prev) => prev.map((s) => (s.id === view.id ? view : s)));
  }, []);

  const deleteSetup = useCallback(
    async (setupId: string) => {
      await api.deleteSetup(setupId);
      setSetups((prev) => prev.filter((s) => s.id !== setupId));
      setGraph((prev) => {
        const removedNodeIds = new Set(
          prev.nodes
            .filter(
              (n) => n.data.kind === "setup" && n.data.setupId === setupId
            )
            .map((n) => n.id)
        );
        if (removedNodeIds.size === 0) return prev;
        return {
          ...prev,
          nodes: prev.nodes.filter((n) => !removedNodeIds.has(n.id)),
          edges: prev.edges.filter(
            (e) =>
              !removedNodeIds.has(e.source) && !removedNodeIds.has(e.target)
          ),
        };
      });
      showToast("Setup deleted", "info");
    },
    [showToast]
  );

  const setDefaultSetup = useCallback(
    async (setupId: string) => {
      await api.setDefaultSetup(setupId);
      await refreshBootstrap();
      showToast("The default setup changed", "success");
    },
    [refreshBootstrap, showToast]
  );

  const connectSetup = useCallback(
    async (setupId: string) => {
      try {
        await api.connectSetup(setupId);
        await refreshSetups();
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "error");
        throw err;
      }
    },
    [refreshSetups, showToast]
  );

  const disconnectSetup = useCallback(
    async (setupId: string) => {
      try {
        await api.disconnectSetup(setupId);
        await refreshSetups();
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "error");
        throw err;
      }
    },
    [refreshSetups, showToast]
  );

  const replaceGroup = useCallback((view: GroupView) => {
    setGroups((prev) =>
      prev.map((g) => (g.group.id === view.group.id ? view : g))
    );
  }, []);

  const refreshGroups = useCallback(async () => {
    const views = await api.getGroups();
    setGroups(views);
  }, []);

  const createGroup = useCallback(
    async (name: string, kind: GroupKind, profileIds: string[] = []) => {
      const view = await api.createGroup(name, kind, profileIds);
      setGroups((prev) => [...prev, view]);
      showToast(`Created group "${view.group.name}"`, "success");
      return view;
    },
    [showToast]
  );

  const updateGroup = useCallback(
    async (
      groupId: string,
      patch: { name?: string; kind?: GroupKind; enabled?: boolean }
    ) => {
      const view = await api.updateGroup(groupId, patch);
      replaceGroup(view);
    },
    [replaceGroup]
  );

  const deleteGroup = useCallback(
    async (groupId: string) => {
      await api.deleteGroup(groupId);
      setGroups((prev) => prev.filter((g) => g.group.id !== groupId));
      setActiveGroupId((cur) => (cur === groupId ? null : cur));
      showToast("Group deleted", "info");
    },
    [showToast]
  );

  const setGroupProfiles = useCallback(
    async (groupId: string, profileIds: string[]) => {
      const view = await api.setGroupProfiles(groupId, profileIds);
      replaceGroup(view);
    },
    [replaceGroup]
  );

  const selectGroupMember = useCallback(
    async (groupId: string, fingerprint: string) => {
      const view = await api.selectGroupMember(groupId, fingerprint);
      replaceGroup(view);
      const server = view.servers.find((s) => s.fingerprint === fingerprint);
      showToast(
        server ? `Preferred server saved for ${server.name}` : "Preferred server saved",
        "success"
      );
    },
    [replaceGroup, showToast]
  );

  const setActiveGroup = useCallback(
    async (groupId: string | null) => {
      await api.setActiveGroup(groupId);
      setActiveGroupId(groupId);
      await Promise.all([refreshGroups(), refreshSetups()]);
      showToast(
        groupId
          ? "The tunnel now runs through this group"
          : "The tunnel runs through the profile again",
        "success"
      );
    },
    [refreshGroups, refreshSetups, showToast]
  );

  const saveGroupPolicy = useCallback(
    async (groupId: string, policy: GroupAutoPolicy) => {
      const view = await api.saveGroupPolicy(groupId, policy);
      replaceGroup(view);
      showToast("Auto-management saved", "success");
    },
    [replaceGroup, showToast]
  );

  const saveGroupChain = useCallback(
    async (groupId: string, chain: ChainConfig) => {
      const view = await api.saveGroupChain(groupId, chain);
      replaceGroup(view);
    },
    [replaceGroup]
  );

  const runGroupPolicy = useCallback(
    async (groupId: string, refresh = false) => {
      const summary = await api.runGroupPolicy(groupId, refresh);
      await Promise.all([refreshGroups(), refreshSetups()]);
      showToast(summary, "info");
      return summary;
    },
    [refreshGroups, refreshSetups, showToast]
  );

  const cancelGroupPolicy = useCallback(async (groupId: string) => {
    await api.cancelGroupPolicy(groupId);
  }, []);

  const startGroupSpeedTest = useCallback(
    async (
      groupId: string,
      direction: SpeedTestDirection,
      sizeMb: number,
      limit: number
    ) => {
      setSpeedTestProgress((prev) =>
        prev?.running
          ? prev
          : {
              running: true,
              profileId: groupId,
              groupId,
              completed: 0,
              total: 0,
            }
      );
      try {
        await api.startGroupSpeedTest(groupId, direction, sizeMb, limit);
      } catch (err) {
        setSpeedTestProgress((prev) =>
          prev?.groupId === groupId && prev.total === 0 ? null : prev
        );
        showToast(err instanceof Error ? err.message : String(err), "error");
        throw err;
      }
    },
    [showToast]
  );

  const clearLogs = useCallback(async () => {
    await api.clearLogs();
    clearLogBuffer();
  }, []);

  const downloadCore = useCallback(
    async (coreType?: CoreType, tag?: string) => {
      const target = coreType ?? settings.coreType;
      const label =
        target === "xray"
          ? "xray"
          : target === "pattCore"
            ? "pattcore"
            : target === "leaf"
              ? "leaf"
              : target === "mihomo"
                ? "mihomo"
                : target === "concord"
                  ? "concord"
                  : "sing-box";
      try {
        showToast(
          `Downloading ${label} ${tag ?? "core"}...`,
          "info"
        );
        const info = await api.downloadCore(target, tag);
        setCoreInfo(info);
        const ver =
          target === "xray"
            ? info.xray?.version
            : target === "pattCore"
              ? info.pattcore?.version
              : target === "leaf"
                ? info.leaf?.version
                : target === "mihomo"
                  ? info.mihomo?.version
                  : target === "concord"
                    ? info.concord?.version
                    : info.singbox?.version;
        showToast(`${label} ${ver ?? ""} installed`, "success");
      } catch (err) {
        showToast(String(err), "error");
      }
    },
    [showToast, settings.coreType]
  );

  const registerWarpAccount = useCallback(async () => {
    const warpCfg = await api.registerWarpAccount();
    setSettings((prev) => ({ ...prev, warpConfig: warpCfg }));
    showToast("WARP account registered", "success");
    return warpCfg;
  }, [showToast]);

  const graphWrites = useRef<Promise<unknown>>(Promise.resolve());
  const saveGraph = useCallback((nextGraph: RoutingGraph, apply = false) => {
    const write = graphWrites.current.then(async () => {
        const res = await api.saveGraph(nextGraph, apply);
        setGraph(res.graph);
        setGraphDiagnostics(res.diagnostics);
        const [updatedGroups, updatedSetups] = await Promise.all([
          api.getGroups().catch(() => null),
          api.getSetups().catch(() => null),
        ]);
        if (updatedGroups) {
          setGroups(updatedGroups);
        }
        if (updatedSetups) {
          setSetups(updatedSetups);
        }
        return res;
    });
    graphWrites.current = write.catch(() => {});
    return write;
  }, []);

  const resetGraph = useCallback(() => {
    const write = graphWrites.current.then(async () => {
      const res = await api.resetGraph();
      setGraph(res.graph);
      setGraphDiagnostics(res.diagnostics);
      return res;
    });
    graphWrites.current = write.catch(() => {});
    return write;
  }, []);

  const setupsRef = useRef(setups);
  setupsRef.current = setups;

  useEffect(() => {
    if (!isAuthorized) return;
    return tray.onAction((ev) => {
      if (ev.action === "toggleConnect") {
        void toggleConnect();
      } else if (ev.action === "toggleSetup" && ev.setupId) {
        const target = setupsRef.current.find((s) => s.id === ev.setupId);
        const isUp =
          target?.status === "connected" || target?.status === "connecting";
        void (isUp ? disconnectSetup(ev.setupId) : connectSetup(ev.setupId));
      }
    });
  }, [isAuthorized, toggleConnect, connectSetup, disconnectSetup]);

  useEffect(() => {
    if (!isAuthorized) return;
    return deepLinks.onUri((rawUri) => {
      try {
        const parsed = new URL(rawUri);
        const remoteUrl =
          parsed.searchParams.get("url") ||
          (rawUri.startsWith("lumina://") ? rawUri : "");
        const name =
          parsed.searchParams.get("name") ||
          decodeURIComponent(parsed.hash.replace(/^#/, "")) ||
          "";
        if (remoteUrl && /^https?:\/\//i.test(remoteUrl)) {
          window.dispatchEvent(
            new CustomEvent("lumina-prefill-profile", {
              detail: { url: remoteUrl, name },
            })
          );
          setAddModalOpen(true);
        }
      } catch {
        // ignore malformed deep link
      }
    });
  }, [isAuthorized]);

  // The value of the context only changes when something in it changes, so
  // a consumer only re-renders when the part it reads moved.
  const value = useMemo<LuminaContextValue>(
    () => ({
      loading,
      activeTab,
      setActiveTab,
      profiles,
      activeProfileId,
      activeProfile,
      activeNode,
      settings,
      rules,
      setups,
      defaultSetup,
      groups,
      activeGroupId,
      activeGroup,
      connection,
      resolvedAutoNode,
      resolvedAutoNodeName,
      pingingAll,
      coreInfo,
      toast,
      showToast,
      dismissToast,
      previewTheme: applyThemeClass,
      previewPerformance: applyPerformanceClasses,
      refreshBootstrap,
      toggleConnect,
      addProfileFromContent,
      addProfileFromUrl,
      updateProfileSubscription,
      updateProfileMeta,
      deleteProfile,
      setActiveProfile,
      selectingNodeId,
      selectProxyNode,
      testNodeLatency,
      testSetupLatency,
      getNodeReliability: api.getNodeReliability,
      runLeakTest: api.runLeakTest,
      getLanShareInfo: api.getLanShareInfo,
      getConnections: api.getConnections,
      closeConnection: api.closeConnection,
      closeAllConnections: api.closeAllConnections,
      testAllLatencies,
      testNodeSpeed,
      startSpeedTest,
      cancelSpeedTest,
      saveSettings,
      saveRouteRules,
      refreshSetups,
      createSetup,
      updateSetup,
      deleteSetup,
      setDefaultSetup,
      connectSetup,
      disconnectSetup,
      createGroup,
      updateGroup,
      deleteGroup,
      setGroupProfiles,
      selectGroupMember,
      setActiveGroup,
      saveGroupPolicy,
      saveGroupChain,
      runGroupPolicy,
      cancelGroupPolicy,
      startGroupSpeedTest,
      clearLogs,
      downloadCore,
      registerWarpAccount,
      graph,
      graphDiagnostics,
      saveGraph,
      resetGraph,
      addModalOpen,
      setAddModalOpen,
      serverUrl,
      serviceReachable,
      feedInterrupted,
      retryEventStream,
      toggling,
      authStatus,
      serviceStatus,
      appAutostart,
      updateServerUrl,
      checkConnectionAndAuth,
      login,
      logout,
      setAuthPassword,
      changeAuthPassword,
      disableAuth,
      refreshServiceStatus,
      toggleStartOnBoot,
      toggleAppAutostart,
      startLocalService,
      stopLocalService,
      restartLocalService,
    }),
    [
      loading,
      activeTab,
      setActiveTab,
      profiles,
      activeProfileId,
      activeProfile,
      activeNode,
      settings,
      rules,
      setups,
      defaultSetup,
      groups,
      activeGroupId,
      activeGroup,
      connection,
      resolvedAutoNode,
      resolvedAutoNodeName,
      pingingAll,
      coreInfo,
      toast,
      showToast,
      dismissToast,
      refreshBootstrap,
      toggleConnect,
      addProfileFromContent,
      addProfileFromUrl,
      updateProfileSubscription,
      updateProfileMeta,
      deleteProfile,
      setActiveProfile,
      selectingNodeId,
      selectProxyNode,
      testNodeLatency,
      testSetupLatency,
      testAllLatencies,
      testNodeSpeed,
      startSpeedTest,
      cancelSpeedTest,
      saveSettings,
      saveRouteRules,
      refreshSetups,
      createSetup,
      updateSetup,
      deleteSetup,
      setDefaultSetup,
      connectSetup,
      disconnectSetup,
      createGroup,
      updateGroup,
      deleteGroup,
      setGroupProfiles,
      selectGroupMember,
      setActiveGroup,
      saveGroupPolicy,
      saveGroupChain,
      runGroupPolicy,
      cancelGroupPolicy,
      startGroupSpeedTest,
      clearLogs,
      downloadCore,
      registerWarpAccount,
      graph,
      graphDiagnostics,
      saveGraph,
      resetGraph,
      addModalOpen,
      serverUrl,
      serviceReachable,
      feedInterrupted,
      toggling,
      authStatus,
      serviceStatus,
      appAutostart,
      updateServerUrl,
      checkConnectionAndAuth,
      login,
      logout,
      setAuthPassword,
      changeAuthPassword,
      disableAuth,
      refreshServiceStatus,
      toggleStartOnBoot,
      toggleAppAutostart,
      startLocalService,
      stopLocalService,
      restartLocalService,
    ]
  );

  return (
    <LuminaContext.Provider value={value}>{children}</LuminaContext.Provider>
  );
}

export function useLumina() {
  const ctx = useContext(LuminaContext);
  if (!ctx) throw new Error("useLumina must be used inside LuminaProvider");
  return ctx;
}
