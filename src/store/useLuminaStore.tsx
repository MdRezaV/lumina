import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";
import { api, onLogEvent, onStatsEvent, onStatusEvent } from "../lib/tauri";
import type {
  AppSettings,
  ConnectionSnapshot,
  CoreInfo,
  LogEntry,
  NavTab,
  Profile,
  ProxyNode,
  RouteRule,
  ThemeMode,
  TrafficStats,
} from "../types/lumina";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  proxyMode: "systemProxy",
  mixedPort: 12334,
  httpPort: 12335,
  clashApiPort: 16756,
  allowLan: false,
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
};

export interface TrafficSample {
  up: number;
  down: number;
}

const HISTORY_LEN = 24;
const emptyHistory = (): TrafficSample[] =>
  Array.from({ length: HISTORY_LEN }, () => ({ up: 0, down: 0 }));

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
  connection: ConnectionSnapshot;
  stats: TrafficStats;
  trafficHistory: TrafficSample[];
  logs: LogEntry[];
  coreInfo: CoreInfo;
  toast: { message: string; kind: "info" | "error" | "success" } | null;
  showToast: (message: string, kind?: "info" | "error" | "success") => void;
  dismissToast: () => void;
  previewTheme: (theme: ThemeMode) => void;
  refreshBootstrap: () => Promise<void>;
  toggleConnect: () => Promise<void>;
  addProfileFromContent: (name: string, content: string) => Promise<void>;
  addProfileFromUrl: (name: string, url: string) => Promise<void>;
  updateProfileSubscription: (profileId: string) => Promise<void>;
  updateProfileMeta: (
    profileId: string,
    name: string,
    url: string | null
  ) => Promise<void>;
  deleteProfile: (profileId: string) => Promise<void>;
  setActiveProfile: (profileId: string) => Promise<void>;
  selectProxyNode: (profileId: string, nodeId: string) => Promise<void>;
  testNodeLatency: (profileId: string, nodeId: string) => Promise<number | null>;
  testAllLatencies: (profileId: string) => Promise<void>;
  saveSettings: (next: AppSettings) => Promise<void>;
  saveRouteRules: (next: RouteRule[]) => Promise<void>;
  clearLogs: () => Promise<void>;
  downloadCore: () => Promise<void>;
  addModalOpen: boolean;
  setAddModalOpen: (open: boolean) => void;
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

export function LuminaProvider({ children }: { children: React.ReactNode }) {
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<NavTab>("home");
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [activeProfileId, setActiveProfileId] = useState<string | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [rules, setRules] = useState<RouteRule[]>([]);
  const [connection, setConnection] = useState<ConnectionSnapshot>({
    status: "disconnected",
  });
  const [stats, setStats] = useState<TrafficStats>({
    upSpeed: 0,
    downSpeed: 0,
    totalUp: 0,
    totalDown: 0,
    uptimeSecs: 0,
  });
  const [trafficHistory, setTrafficHistory] =
    useState<TrafficSample[]>(emptyHistory);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [coreInfo, setCoreInfo] = useState<CoreInfo>({ installed: false });
  const [addModalOpen, setAddModalOpen] = useState(false);
  const [toast, setToast] = useState<{
    message: string;
    kind: "info" | "error" | "success";
  } | null>(null);

  const dismissToast = useCallback(() => setToast(null), []);

  const showToast = useCallback(
    (message: string, kind: "info" | "error" | "success" = "info") => {
      setToast({ message, kind });
      setTimeout(() => {
        setToast((cur) => (cur?.message === message ? null : cur));
      }, 3800);
    },
    []
  );

  const refreshBootstrap = useCallback(async () => {
    try {
      const data = await api.getBootstrapState();
      setProfiles(data.profiles);
      setActiveProfileId(data.activeProfileId ?? null);
      setSettings(data.settings);
      setRules(data.rules);
      setConnection(data.connection);
      setCoreInfo(data.coreInfo);
      setLogs(data.logs);
      applyThemeClass(data.settings.theme);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    refreshBootstrap();
    const unlisteners: Promise<() => void>[] = [
      onStatusEvent((snap) => {
        setConnection(snap);
        if (snap.status === "disconnected") {
          setTrafficHistory(emptyHistory());
        }
      }),
      onStatsEvent((s) => {
        setStats(s);
        setTrafficHistory((prev) => [
          ...prev.slice(1),
          { up: s.upSpeed, down: s.downSpeed },
        ]);
      }),
      onLogEvent((entry) =>
        setLogs((prev) => [...prev.slice(-599), entry])
      ),
    ];
    return () => {
      unlisteners.forEach((p) => p.then((unlisten) => unlisten()));
    };
  }, [refreshBootstrap]);

  useEffect(() => {
    applyThemeClass(settings.theme);
  }, [settings.theme]);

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

  const toggleConnect = useCallback(async () => {
    try {
      if (
        connection.status === "connected" ||
        connection.status === "connecting"
      ) {
        await api.disconnect();
      } else {
        await api.connect();
      }
    } catch (err) {
      showToast(String(err), "error");
    }
  }, [connection.status, showToast]);

  const addProfileFromContent = useCallback(
    async (name: string, content: string) => {
      const created = await api.addProfileFromContent(name, content);
      setProfiles((prev) => [...prev, created]);
      setActiveProfileId((cur) => cur ?? created.id);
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
      showToast(`Updated "${updated.name}"`, "success");
    },
    [showToast]
  );

  const updateProfileMeta = useCallback(
    async (profileId: string, name: string, url: string | null) => {
      const updated = await api.updateProfileMeta(profileId, name, url);
      setProfiles((prev) =>
        prev.map((p) => (p.id === profileId ? updated : p))
      );
      showToast(`Saved "${updated.name}"`, "success");
    },
    [showToast]
  );

  const deleteProfile = useCallback(
    async (profileId: string) => {
      await api.deleteProfile(profileId);
      setProfiles((prev) => {
        const next = prev.filter((p) => p.id !== profileId);
        setActiveProfileId((cur) =>
          cur === profileId ? (next[0]?.id ?? null) : cur
        );
        return next;
      });
      showToast("Profile deleted", "info");
    },
    [showToast]
  );

  const setActiveProfile = useCallback(async (profileId: string) => {
    await api.setActiveProfile(profileId);
    setActiveProfileId(profileId);
  }, []);

  const selectProxyNode = useCallback(
    async (profileId: string, nodeId: string) => {
      await api.selectProxyNode(profileId, nodeId);
      setProfiles((prev) =>
        prev.map((p) =>
          p.id === profileId ? { ...p, activeNodeId: nodeId } : p
        )
      );
    },
    []
  );

  const testNodeLatency = useCallback(
    async (profileId: string, nodeId: string) => {
      const ms = await api.testNodeLatency(profileId, nodeId);
      setProfiles((prev) =>
        prev.map((p) =>
          p.id === profileId
            ? {
                ...p,
                nodes: p.nodes.map((n) =>
                  n.id === nodeId ? { ...n, latencyMs: ms } : n
                ),
              }
            : p
        )
      );
      return ms;
    },
    []
  );

  const testAllLatencies = useCallback(
    async (profileId: string) => {
      const results = await api.testAllLatencies(profileId);
      setProfiles((prev) =>
        prev.map((p) =>
          p.id === profileId
            ? {
                ...p,
                nodes: p.nodes.map((n) =>
                  n.id in results ? { ...n, latencyMs: results[n.id] } : n
                ),
              }
            : p
        )
      );
      showToast("Latency test complete", "success");
    },
    [showToast]
  );

  const saveSettings = useCallback(async (next: AppSettings) => {
    const saved = await api.saveSettings(next);
    setSettings(saved);
    applyThemeClass(saved.theme);
  }, []);

  const saveRouteRules = useCallback(async (next: RouteRule[]) => {
    const saved = await api.saveRouteRules(next);
    setRules(saved);
  }, []);

  const clearLogs = useCallback(async () => {
    await api.clearLogs();
    setLogs([]);
  }, []);

  const downloadCore = useCallback(async () => {
    try {
      showToast("Downloading sing-box core...", "info");
      const info = await api.downloadCore();
      setCoreInfo(info);
      showToast(`sing-box ${info.version ?? ""} installed`, "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  }, [showToast]);

  const value: LuminaContextValue = {
    loading,
    activeTab,
    setActiveTab,
    profiles,
    activeProfileId,
    activeProfile,
    activeNode,
    settings,
    rules,
    connection,
    stats,
    trafficHistory,
    logs,
    coreInfo,
    toast,
    showToast,
    dismissToast,
    previewTheme: applyThemeClass,
    refreshBootstrap,
    toggleConnect,
    addProfileFromContent,
    addProfileFromUrl,
    updateProfileSubscription,
    updateProfileMeta,
    deleteProfile,
    setActiveProfile,
    selectProxyNode,
    testNodeLatency,
    testAllLatencies,
    saveSettings,
    saveRouteRules,
    clearLogs,
    downloadCore,
    addModalOpen,
    setAddModalOpen,
  };

  return (
    <LuminaContext.Provider value={value}>{children}</LuminaContext.Provider>
  );
}

export function useLumina() {
  const ctx = useContext(LuminaContext);
  if (!ctx) throw new Error("useLumina must be used inside LuminaProvider");
  return ctx;
}
