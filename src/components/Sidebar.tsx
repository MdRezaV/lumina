import {
  ArrowDown,
  ArrowUp,
  FileText,
  Folder,
  GitBranch,
  Home,
  Layers,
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
  { id: "groups", label: "Groups", icon: Layers },
  { id: "profiles", label: "Profiles", icon: Folder },
  { id: "chain", label: "Chain", icon: GitBranch },
  { id: "routing", label: "Routing", icon: Route },
  { id: "logs", label: "Logs", icon: FileText },
  { id: "settings", label: "Settings", icon: Settings },
];

export function Sidebar() {
  const {
    activeTab,
    setActiveTab,
    connection,
    stats,
    settings,
    speedTestProgress,
  } = useLumina();
  const isConnected = connection.status === "connected";
  const isTransitioning =
    connection.status === "connecting" || connection.status === "disconnecting";

  const modeLabel =
    settings.proxyMode === "systemProxy"
      ? "System"
      : settings.proxyMode === "tun"
        ? "TUN"
        : "Proxy";

  return (
    <aside className="hidden md:flex w-60 shrink-0 h-full flex-col justify-between border-r border-[var(--border-hairline)] bg-[var(--bg-sidebar)]">
      <div>
        <div className="flex h-14 items-center gap-2.5 border-b border-[var(--border-hairline)] px-4">
          <span
            className={`w-2 h-2 rounded-full ${
              isConnected ? "bg-[var(--positive)]" : "bg-[var(--text-primary)]"
            }`}
            aria-hidden="true"
          />
          <span className="text-[15px] font-medium tracking-tight text-[var(--text-primary)]">
            Lumina
          </span>
        </div>

        <nav className="space-y-1 p-3" aria-label="Main navigation">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => setActiveTab(item.id)}
                className={`w-full h-10 flex items-center gap-3 px-3.5 rounded-lg text-sm cursor-pointer ${
                  active
                    ? "surface-raised font-medium text-[var(--text-primary)]"
                    : "font-normal text-[var(--text-secondary)] interactive-hover hover:text-[var(--text-primary)]"
                }`}
              >
                <Icon
                  className={`w-[18px] h-[18px] shrink-0 ${
                    active ? "text-[var(--text-primary)]" : "text-[var(--text-muted)]"
                  }`}
                  strokeWidth={1.5}
                  aria-hidden="true"
                />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>
      </div>

      {/* Circuit Telemetry */}
      <div className="p-3">
        <div className="surface-card rounded-xl p-4 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <span
                className={`w-2 h-2 rounded-full ${
                  isConnected
                    ? "bg-[var(--positive)]"
                    : isTransitioning
                      ? "bg-[var(--warning)]"
                      : connection.status === "error"
                        ? "bg-[var(--negative)]"
                        : "bg-[var(--text-muted)]"
                }`}
                aria-hidden="true"
              />
              <span className="text-[13px] font-medium text-[var(--text-secondary)] capitalize">
                {connection.status}
              </span>
            </div>
            <span className="text-[13px] text-[var(--text-muted)]">
              {modeLabel}
            </span>
          </div>

          <div className="grid grid-cols-2 gap-2">
            <div className="space-y-0.5">
              <div className="flex items-center gap-1 text-xs text-[var(--text-muted)]">
                <ArrowDown className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                <span>Down</span>
              </div>
              <div className="text-[13px] font-medium tabular-nums text-[var(--text-primary)]">
                {formatSpeed(stats.downSpeed)}
              </div>
            </div>
            <div className="space-y-0.5">
              <div className="flex items-center gap-1 text-xs text-[var(--text-muted)]">
                <ArrowUp className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                <span>Up</span>
              </div>
              <div className="text-[13px] font-medium tabular-nums text-[var(--text-primary)]">
                {formatSpeed(stats.upSpeed)}
              </div>
            </div>
          </div>

          <div className="pt-2.5 border-t border-[var(--border-hairline)] flex items-center justify-between text-[13px] text-[var(--text-muted)] tabular-nums">
            <span>{formatBytes(stats.totalDown + stats.totalUp)}</span>
            <span>{formatDuration(stats.uptimeSecs)}</span>
          </div>

          {speedTestProgress?.running && (
            <button
              type="button"
              onClick={() => setActiveTab("proxies")}
              className="w-full pt-2.5 border-t border-[var(--border-hairline)] flex items-center justify-between text-[13px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <span>Speed test</span>
              <span className="tabular-nums text-[var(--positive)]">
                {speedTestProgress.completed}/{speedTestProgress.total}
              </span>
            </button>
          )}
        </div>
      </div>
    </aside>
  );
}

export function MobileHeader() {
  const { connection, stats, speedTestProgress, setActiveTab } = useLumina();
  const isConnected = connection.status === "connected";
  const isTransitioning =
    connection.status === "connecting" || connection.status === "disconnecting";

  return (
    <header className="md:hidden h-12 px-4 shrink-0 flex items-center justify-between gap-3 border-b border-[var(--border-hairline)] bg-[var(--bg-sidebar)]">
      <div className="flex items-center gap-2.5 min-w-0">
        <span
          className={`w-2 h-2 rounded-full shrink-0 ${
            isConnected
              ? "bg-[var(--positive)]"
              : isTransitioning
                ? "bg-[var(--warning)]"
                : connection.status === "error"
                  ? "bg-[var(--negative)]"
                  : "bg-[var(--text-primary)]"
          }`}
          aria-hidden="true"
        />
        <span className="text-[15px] font-medium tracking-tight text-[var(--text-primary)]">
          Lumina
        </span>
      </div>

      <div className="flex items-center gap-3 text-xs tabular-nums shrink-0">
        {speedTestProgress?.running && (
          <button
            type="button"
            onClick={() => setActiveTab("proxies")}
            className="text-[var(--positive)] font-medium cursor-pointer"
          >
            {speedTestProgress.completed}/{speedTestProgress.total}
          </button>
        )}
        {isConnected ? (
          <div className="flex items-center gap-2.5 text-[var(--text-secondary)]">
            <span className="inline-flex items-center gap-1">
              <ArrowDown className="w-3 h-3 text-[var(--positive)]" strokeWidth={1.75} aria-hidden="true" />
              <span>{formatSpeed(stats.downSpeed)}</span>
            </span>
            <span className="inline-flex items-center gap-1">
              <ArrowUp className="w-3 h-3" strokeWidth={1.75} aria-hidden="true" />
              <span>{formatSpeed(stats.upSpeed)}</span>
            </span>
          </div>
        ) : (
          <span className="text-[var(--text-muted)] capitalize">
            {connection.status}
          </span>
        )}
      </div>
    </header>
  );
}

export function MobileBottomNav() {
  const { activeTab, setActiveTab } = useLumina();

  return (
    <nav
      className="md:hidden shrink-0 border-t border-[var(--border-hairline)] bg-[var(--bg-sidebar)] pb-[env(safe-area-inset-bottom)]"
      aria-label="Mobile navigation"
    >
      <div className="flex items-center justify-around px-1">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              aria-current={active ? "page" : undefined}
              onClick={() => setActiveTab(item.id)}
              className={`min-h-[54px] flex-1 min-w-0 flex flex-col items-center justify-center gap-0.5 px-1 text-[10px] cursor-pointer ${
                active
                  ? "text-[var(--text-primary)] font-medium"
                  : "text-[var(--text-muted)] hover:text-[var(--text-secondary)]"
              }`}
            >
              <Icon
                className={`w-[18px] h-[18px] shrink-0 ${
                  active ? "text-[var(--text-primary)]" : "text-[var(--text-muted)]"
                }`}
                strokeWidth={active ? 1.85 : 1.5}
                aria-hidden="true"
              />
              <span className="w-full truncate text-center leading-tight">
                {item.label}
              </span>
            </button>
          );
        })}
      </div>
    </nav>
  );
}
