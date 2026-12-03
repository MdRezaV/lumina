import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";
import {
  api,
  onLogEvent,
  onSpeedProgressEvent,
  onStatsEvent,
  onStatusEvent,
} from "../lib/tauri";
import type {
  AppSettings,
  ConnectionSnapshot,
  CoreInfo,
  LogEntry,
  NavTab,
  Profile,
  ProxyNode,
  RouteRule,
  SpeedTestDirection,
  SpeedTestProgress,
  ThemeMode,
  TrafficStats,
  WarpConfig,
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
  allowInsecure: true,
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
};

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
  resolvedAutoNodeName: string | null;
  pingingAll: boolean;
  speedTestProgress: SpeedTestProgress | null;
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
  testNodeSpeed: (
    profileId: string,
    nodeId: string
  ) => Promise<[number | null, number | null]>;
  startSpeedTest: (
    profileId: string,
    nodeIds: string[],
    direction: SpeedTestDirection,
    sizeMb: number,
    limit: number
  ) => Promise<void>;
  cancelSpeedTest: () => Promise<void>;
  saveSettings: (next: AppSettings) => Promise<void>;
  saveRouteRules: (next: RouteRule[]) => Promise<void>;
  clearLogs: () => Promise<void>;
  downloadCore: () => Promise<void>;
  registerWarpAccount: () => Promise<WarpConfig>;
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
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [coreInfo, setCoreInfo] = useState<CoreInfo>({ installed: false });
  const [resolvedAutoNodeName, setResolvedAutoNodeName] = useState<string | null>(null);
  const [pingingAll, setPingingAll] = useState(false);
  const [speedTestProgress, setSpeedTestProgress] =
    useState<SpeedTestProgress | null>(null);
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
      }),
      onStatsEvent((s) => {
        setStats(s);
      }),
      onLogEvent((entry) =>
        setLogs((prev) => [...prev.slice(-599), entry])
      ),
      onSpeedProgressEvent((prog) => {
        setSpeedTestProgress(prog.running ? prog : null);
        if (prog.lastNodeId) {
          setProfiles((prev) =>
            prev.map((p) =>
              p.id === prog.profileId
                ? {
                    ...p,
                    nodes: p.nodes.map((n) =>
                      n.id === prog.lastNodeId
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
                          }
                        : n
                    ),
                  }
                : p
            )
          );
        }
        if (!prog.running) {
          showToast(
            `Speed test finished (${prog.completed}/${prog.total})`,
            "success"
          );
        }
      }),
    ];
    return () => {
      unlisteners.forEach((p) => p.then((unlisten) => unlisten()));
    };
  }, [refreshBootstrap]);

  useEffect(() => {
    applyThemeClass(settings.theme);
  }, [settings.theme]);

  useEffect(() => {
    if (connection.status !== "connected" || !settings.autoSelect) {
      setResolvedAutoNodeName(null);
      return;
    }
    let cancelled = false;
    const poll = async () => {
      try {
        const name = await api.getActiveAutoNode();
        if (!cancelled) setResolvedAutoNodeName(name);
      } catch {
        // ignore transient errors
      }
    };
    poll();
    const id = setInterval(poll, 4000);
    return () => {
      cancelled = true;
      clearInterval(id);
    };
  }, [connection.status, settings.autoSelect]);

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
      const isAuto = nodeId === "auto";
      setSettings((prev) => ({ ...prev, autoSelect: isAuto }));
      if (!isAuto) {
        setProfiles((prev) =>
          prev.map((p) =>
            p.id === profileId ? { ...p, activeNodeId: nodeId } : p
          )
        );
      }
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
      if (pingingAll) return;
      setPingingAll(true);
      try {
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
      } finally {
        setPingingAll(false);
      }
    },
    [pingingAll, showToast]
  );

  const testNodeSpeed = useCallback(
    async (profileId: string, nodeId: string) => {
      const [down, up] = await api.testNodeSpeed(profileId, nodeId);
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
                          speedMbps: down !== null ? down : n.speedMbps,
                          uploadMbps: up !== null ? up : n.uploadMbps,
                        }
                      : n
                  ),
                }
              : p
          )
        );
      }
      return [down, up] as [number | null, number | null];
    },
    []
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
      await api.startSpeedTest(profileId, nodeIds, direction, sizeMb, limit);
    },
    []
  );

  const cancelSpeedTest = useCallback(async () => {
    await api.cancelSpeedTest();
  }, []);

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

  const registerWarpAccount = useCallback(async () => {
    const warpCfg = await api.registerWarpAccount();
    setSettings((prev) => ({ ...prev, warpConfig: warpCfg }));
    showToast("WARP account registered", "success");
    return warpCfg;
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
    resolvedAutoNodeName,
    pingingAll,
    speedTestProgress,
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
    testNodeSpeed,
    startSpeedTest,
    cancelSpeedTest,
    saveSettings,
    saveRouteRules,
    clearLogs,
    downloadCore,
    registerWarpAccount,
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
