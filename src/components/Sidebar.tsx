import {
  ArrowDown,
  ArrowUp,
  FileCode2,
  FolderKanban,
  Home,
  Route,
  Server,
  Settings,
} from "lucide-react";
import { formatBytes, formatDuration, formatSpeed } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type { NavTab } from "../types/lumina";
import { TrafficSparkline } from "./TrafficSparkline";

const NAV_ITEMS: { id: NavTab; label: string; icon: typeof Home }[] = [
  { id: "home", label: "Home", icon: Home },
  { id: "proxies", label: "Proxies", icon: Server },
  { id: "profiles", label: "Profiles", icon: FolderKanban },
  { id: "routing", label: "Routing", icon: Route },
  { id: "logs", label: "Logs", icon: FileCode2 },
  { id: "settings", label: "Settings", icon: Settings },
];

export function Sidebar() {
  const {
    activeTab,
    setActiveTab,
    connection,
    stats,
    trafficHistory,
    settings,
  } = useLumina();
  const isConnected = connection.status === "connected";

  const modeLabel =
    settings.proxyMode === "systemProxy"
      ? "System"
      : settings.proxyMode === "tun"
        ? "TUN"
        : "Proxy";

  return (
    <aside className="w-[228px] shrink-0 h-full flex flex-col justify-between border-r border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-4">
      <div>
        <div className="flex items-center gap-2.5 px-2.5 pb-5">
          <img
            src="/logo.svg"
            alt="Lumina"
            className="w-8 h-8 rounded-xl shadow-sm"
          />
          <div className="flex items-baseline gap-2">
            <span className="font-semibold text-[15px] tracking-tight text-[var(--text-primary)]">
              Lumina
            </span>
            <span className="text-[10px] font-semibold px-1.5 py-0.5 rounded-full bg-[var(--accent-soft)] text-[var(--accent)]">
              v0.1
            </span>
          </div>
        </div>

        <nav className="space-y-1" aria-label="Main navigation">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => setActiveTab(item.id)}
                className={`relative w-full flex items-center gap-3 px-3 py-2.5 rounded-xl text-[13.5px] font-medium interactive-hover cursor-pointer ${
                  active
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {active && (
                  <span
                    className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-[var(--accent)]"
                    aria-hidden="true"
                  />
                )}
                <Icon className="w-[18px] h-[18px] shrink-0" aria-hidden="true" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>
      </div>

      {/* Hiddify-inspired SidebarStatsOverview with live sparkline */}
      <div className="surface-elevated rounded-2xl p-3.5 space-y-2.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <span
              className={`w-2 h-2 rounded-full ${
                isConnected
                  ? "bg-emerald-500 shadow-[0_0_8px_rgba(34,197,94,0.7)]"
                  : connection.status === "connecting"
                    ? "bg-amber-400 animate-pulse"
                    : connection.status === "error"
                      ? "bg-rose-500"
                      : "bg-[var(--text-muted)]"
              }`}
              aria-hidden="true"
            />
            <span className="text-[11px] font-semibold text-[var(--text-secondary)] capitalize">
              {connection.status}
            </span>
          </div>
          <span className="text-[10px] font-semibold px-2 py-0.5 rounded-md bg-[var(--bg-pill)] text-[var(--text-secondary)]">
            {modeLabel}
          </span>
        </div>

        <TrafficSparkline samples={trafficHistory} active={isConnected} />

        <div className="grid grid-cols-2 gap-2">
          <div className="space-y-0.5">
            <div className="flex items-center gap-1 text-[10px] font-medium text-[var(--text-muted)]">
              <ArrowDown className="w-3 h-3 text-emerald-500" aria-hidden="true" />
              <span>Down</span>
            </div>
            <div className="text-xs font-semibold tabular-nums text-[var(--text-primary)]">
              {formatSpeed(stats.downSpeed)}
            </div>
          </div>
          <div className="space-y-0.5">
            <div className="flex items-center gap-1 text-[10px] font-medium text-[var(--text-muted)]">
              <ArrowUp className="w-3 h-3 text-[var(--accent)]" aria-hidden="true" />
              <span>Up</span>
            </div>
            <div className="text-xs font-semibold tabular-nums text-[var(--text-primary)]">
              {formatSpeed(stats.upSpeed)}
            </div>
          </div>
        </div>

        <div className="pt-2 border-t border-[var(--border-subtle)] flex items-center justify-between text-[11px] font-medium text-[var(--text-muted)] tabular-nums">
          <span>{formatBytes(stats.totalDown + stats.totalUp)}</span>
          <span>{formatDuration(stats.uptimeSecs)}</span>
        </div>
      </div>
    </aside>
  );
}
