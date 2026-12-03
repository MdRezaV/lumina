import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  BootstrapState,
  ConnectionSnapshot,
  CoreInfo,
  LogEntry,
  Profile,
  RouteRule,
  SpeedTestDirection,
  SpeedTestProgress,
  TrafficStats,
  WarpConfig,
} from "../types/lumina";

export const api = {
  getBootstrapState: () => invoke<BootstrapState>("get_bootstrap_state"),
  addProfileFromContent: (name: string, content: string) =>
    invoke<Profile>("add_profile_from_content", { name, content }),
  addProfileFromUrl: (name: string, url: string) =>
    invoke<Profile>("add_profile_from_url", { name, url }),
  updateProfileSubscription: (profileId: string) =>
    invoke<Profile>("update_profile_subscription", { profileId }),
  updateProfileMeta: (profileId: string, name: string, url: string | null) =>
    invoke<Profile>("update_profile_meta", { profileId, name, url }),
  deleteProfile: (profileId: string) =>
    invoke<void>("delete_profile", { profileId }),
  setActiveProfile: (profileId: string) =>
    invoke<void>("set_active_profile", { profileId }),
  selectProxyNode: (profileId: string, nodeId: string) =>
    invoke<void>("select_proxy_node", { profileId, nodeId }),
  testNodeLatency: (profileId: string, nodeId: string) =>
    invoke<number | null>("test_node_latency", { profileId, nodeId }),
  testAllLatencies: (profileId: string) =>
    invoke<Record<string, number | null>>("test_all_latencies", { profileId }),
  testNodeSpeed: (profileId: string, nodeId: string) =>
    invoke<[number | null, number | null]>("test_node_speed", {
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
    invoke<void>("start_speed_test", {
      profileId,
      nodeIds,
      direction,
      sizeMb,
      limit,
    }),
  cancelSpeedTest: () => invoke<void>("cancel_speed_test"),
  getActiveAutoNode: () => invoke<string | null>("get_active_auto_node"),
  connect: () => invoke<void>("connect"),
  disconnect: () => invoke<void>("disconnect"),
  saveSettings: (settings: AppSettings) =>
    invoke<AppSettings>("save_settings", { settings }),
  saveRouteRules: (rules: RouteRule[]) =>
    invoke<RouteRule[]>("save_route_rules", { rules }),
  clearLogs: () => invoke<void>("clear_logs"),
  getCoreInfo: () => invoke<CoreInfo>("get_core_info"),
  downloadCore: () => invoke<CoreInfo>("download_core"),
  exportActiveSingboxConfig: () =>
    invoke<string>("export_active_singbox_config"),
  registerWarpAccount: () => invoke<WarpConfig>("register_warp_account"),
};

export function onStatusEvent(
  cb: (status: ConnectionSnapshot) => void
): Promise<UnlistenFn> {
  return listen<ConnectionSnapshot>("lumina://status", (e) => cb(e.payload));
}

export function onStatsEvent(
  cb: (stats: TrafficStats) => void
): Promise<UnlistenFn> {
  return listen<TrafficStats>("lumina://stats", (e) => cb(e.payload));
}

export function onLogEvent(cb: (entry: LogEntry) => void): Promise<UnlistenFn> {
  return listen<LogEntry>("lumina://log", (e) => cb(e.payload));
}

export function onSpeedProgressEvent(
  cb: (progress: SpeedTestProgress) => void
): Promise<UnlistenFn> {
  return listen<SpeedTestProgress>("lumina://speed-progress", (e) =>
    cb(e.payload)
  );
}
