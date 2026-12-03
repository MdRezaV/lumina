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

const NAV_ITEMS: { id: NavTab; label: string; icon: typeof Home }[] = [
  { id: "home", label: "Home", icon: Home },
  { id: "proxies", label: "Proxies", icon: Server },
  { id: "profiles", label: "Profiles", icon: FolderKanban },
  { id: "routing", label: "Routing", icon: Route },
  { id: "logs", label: "Logs", icon: FileCode2 },
  { id: "settings", label: "Settings", icon: Settings },
];

export function Sidebar() {
  const { activeTab, setActiveTab, connection, stats, settings } = useLumina();
  const isConnected = connection.status === "connected";

  const modeLabel =
    settings.proxyMode === "systemProxy"
      ? "System Proxy"
      : settings.proxyMode === "tun"
        ? "TUN Mode"
        : "Proxy Only";

  return (
    <aside className="w-[224px] shrink-0 h-full flex flex-col justify-between border-r border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-4">
      <div>
        <div className="flex items-center gap-2.5 px-2.5 pb-5">
          <img
            src="/logo.svg"
            alt="Lumina"
            className="w-8 h-8 rounded-lg shadow-sm"
          />
          <div className="flex items-baseline gap-2">
            <span className="font-semibold text-[15px] tracking-tight text-[var(--text-primary)]">
              Lumina
            </span>
            <span className="text-[10px] font-medium px-1.5 py-0.5 rounded-full bg-[var(--accent-soft)] text-[var(--accent)]">
              v0.1
            </span>
          </div>
        </div>

        <nav className="space-y-1">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setActiveTab(item.id)}
                className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-xl text-[13.5px] font-medium transition-colors cursor-pointer ${
                  active
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-white/5 hover:text-[var(--text-primary)]"
                }`}
              >
                <Icon className="w-[18px] h-[18px] shrink-0" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>
      </div>

      {/* Hiddify-inspired SidebarStatsOverview */}
      <div className="surface-elevated rounded-2xl p-3.5 space-y-2.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <span
              className={`w-2 h-2 rounded-full ${
                isConnected
                  ? "bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.7)]"
                  : connection.status === "connecting"
                    ? "bg-amber-400 animate-pulse"
                    : connection.status === "error"
                      ? "bg-rose-400"
                      : "bg-slate-500"
              }`}
            />
            <span className="text-[11px] font-medium text-[var(--text-secondary)] capitalize">
              {connection.status}
            </span>
          </div>
          <span className="text-[10px] font-medium px-2 py-0.5 rounded-md bg-white/5 text-[var(--text-muted)]">
            {modeLabel}
          </span>
        </div>

        <div className="grid grid-cols-2 gap-2 pt-0.5">
          <div className="space-y-0.5">
            <div className="flex items-center gap-1 text-[10px] text-[var(--text-muted)]">
              <ArrowDown className="w-3 h-3 text-emerald-400" />
              <span>Down</span>
            </div>
            <div className="text-xs font-semibold tabular-nums text-[var(--text-primary)]">
              {formatSpeed(stats.downSpeed)}
            </div>
          </div>
          <div className="space-y-0.5">
            <div className="flex items-center gap-1 text-[10px] text-[var(--text-muted)]">
              <ArrowUp className="w-3 h-3 text-indigo-400" />
              <span>Up</span>
            </div>
            <div className="text-xs font-semibold tabular-nums text-[var(--text-primary)]">
              {formatSpeed(stats.upSpeed)}
            </div>
          </div>
        </div>

        <div className="pt-2 border-t border-[var(--border-subtle)] flex items-center justify-between text-[11px] text-[var(--text-muted)] tabular-nums">
          <span>
            {formatBytes(stats.totalDown + stats.totalUp)}
          </span>
          <span>{formatDuration(stats.uptimeSecs)}</span>
        </div>
      </div>
    </aside>
  );
}
