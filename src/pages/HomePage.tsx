import { useState } from "react";
import {
  Activity,
  AlertTriangle,
  Check,
  ChevronRight,
  Copy,
  Download,
  Globe,
  Plus,
  RefreshCw,
} from "lucide-react";
import { EclipseButton } from "../components/EclipseButton";
import { SignalBars } from "../components/SignalBars";
import {
  formatBytes,
  formatRemainingDays,
  latencyTone,
} from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type { ProxyMode } from "../types/lumina";

export function HomePage() {
  const {
    profiles,
    activeProfile,
    activeNode,
    connection,
    stats,
    settings,
    coreInfo,
    toggleConnect,
    setActiveProfile,
    testNodeLatency,
    updateProfileSubscription,
    saveSettings,
    downloadCore,
    setAddModalOpen,
    setActiveTab,
    showToast,
  } = useLumina();

  const [pinging, setPinging] = useState(false);
  const [updatingSub, setUpdatingSub] = useState(false);
  const [copiedPort, setCopiedPort] = useState<string | null>(null);

  const sub = activeProfile?.subscriptionInfo;
  const usedBytes = (sub?.upload ?? 0) + (sub?.download ?? 0);
  const totalBytes = sub?.total ?? 0;
  const usagePct =
    totalBytes > 0 ? Math.min(100, (usedBytes / totalBytes) * 100) : 0;
  const remainingDays = formatRemainingDays(sub?.expire);

  const trafficNorm = Math.min(
    1,
    Math.log10(Math.max(1, stats.downSpeed + stats.upSpeed)) / 7
  );

  const handlePing = async () => {
    if (!activeProfile || !activeNode || pinging) return;
    setPinging(true);
    try {
      await testNodeLatency(activeProfile.id, activeNode.id);
    } finally {
      setPinging(false);
    }
  };

  const handleRefreshSub = async () => {
    if (!activeProfile?.url || updatingSub) return;
    setUpdatingSub(true);
    try {
      await updateProfileSubscription(activeProfile.id);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setUpdatingSub(false);
    }
  };

  const handleModeChange = async (mode: ProxyMode) => {
    try {
      await saveSettings({ ...settings, proxyMode: mode });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const copyEndpoint = (label: string, port: number) => {
    const addr = `127.0.0.1:${port}`;
    navigator.clipboard.writeText(addr);
    setCopiedPort(label);
    setTimeout(() => setCopiedPort(null), 1500);
  };

  const latency = latencyTone(activeNode?.latencyMs);

  return (
    <div className="relative h-full flex flex-col overflow-y-auto">
      {/* Subtle dotted world-grid + radial sky backdrop */}
      <div
        className="pointer-events-none absolute inset-0"
        aria-hidden="true"
        style={{
          backgroundImage:
            "radial-gradient(var(--map-dot) 1.2px, transparent 1.2px)",
          backgroundSize: "20px 20px",
          maskImage:
            "radial-gradient(ellipse 75% 60% at 50% 45%, black 25%, transparent 80%)",
        }}
      />
      <div
        className="pointer-events-none absolute inset-0"
        aria-hidden="true"
        style={{
          background:
            "radial-gradient(circle at 50% 44%, rgba(91, 124, 250, 0.1) 0%, rgba(34, 211, 238, 0.03) 38%, transparent 72%)",
        }}
      />

      <div className="relative z-10 flex-1 flex flex-col max-w-2xl w-full mx-auto px-6 py-6 justify-between gap-5">
        {/* Top bar: Core warning + Active Profile Card */}
        <div className="space-y-3">
          {!coreInfo.installed && (
            <div className="flex items-center justify-between gap-3 px-4 py-3 rounded-2xl bg-amber-500/12 border border-amber-500/30 text-amber-500">
              <div className="flex items-center gap-2.5 text-xs font-medium">
                <AlertTriangle className="w-4 h-4 shrink-0" aria-hidden="true" />
                <span>
                  <code className="font-mono">sing-box</code> core is not installed yet.
                </span>
              </div>
              <button
                type="button"
                onClick={downloadCore}
                className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-amber-500 text-slate-950 text-xs font-semibold hover:opacity-90 shrink-0 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5" aria-hidden="true" />
                <span>Download Core</span>
              </button>
            </div>
          )}

          {activeProfile ? (
            <div className="surface-card rounded-2xl p-4 space-y-2.5">
              <div className="flex items-center justify-between gap-3">
                <div className="min-w-0 flex items-center gap-2 flex-wrap">
                  {profiles.length > 1 ? (
                    <select
                      aria-label="Active profile"
                      value={activeProfile.id}
                      onChange={(e) => setActiveProfile(e.target.value)}
                      className="text-sm font-semibold text-[var(--text-primary)] bg-transparent border-none focus:outline-none cursor-pointer pr-1"
                    >
                      {profiles.map((p) => (
                        <option
                          key={p.id}
                          value={p.id}
                          className="bg-[var(--bg-surface)] text-[var(--text-primary)]"
                        >
                          {p.name}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <span className="text-sm font-semibold text-[var(--text-primary)] truncate">
                      {activeProfile.name}
                    </span>
                  )}
                  <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--accent-soft)] text-[var(--accent)] font-semibold">
                    {activeProfile.nodes.length} nodes
                  </span>
                  {remainingDays && (
                    <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--bg-pill)] text-[var(--text-secondary)] font-medium">
                      {remainingDays}
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-1 shrink-0">
                  {activeProfile.url && (
                    <button
                      type="button"
                      onClick={handleRefreshSub}
                      aria-label="Update subscription"
                      title="Update subscription"
                      className="p-2 rounded-xl interactive-hover text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <RefreshCw
                        aria-hidden="true"
                        className={`w-4 h-4 ${updatingSub ? "animate-spin" : ""}`}
                      />
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setAddModalOpen(true)}
                    aria-label="Add profile"
                    title="Add profile"
                    className="p-2 rounded-xl interactive-hover text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <Plus className="w-4 h-4" aria-hidden="true" />
                  </button>
                </div>
              </div>

              {totalBytes > 0 && (
                <div className="space-y-1">
                  <div className="h-1.5 w-full rounded-full bg-[var(--bg-pill)] overflow-hidden">
                    <div
                      className="h-full rounded-full bg-gradient-to-r from-[var(--accent)] to-cyan-400 transition-all"
                      style={{ width: `${usagePct}%` }}
                    />
                  </div>
                  <div className="flex justify-between text-[11px] font-medium text-[var(--text-muted)] tabular-nums">
                    <span>
                      {formatBytes(usedBytes)} used ({usagePct.toFixed(0)}%)
                    </span>
                    <span>{formatBytes(totalBytes)} total</span>
                  </div>
                </div>
              )}
            </div>
          ) : (
            <div className="surface-card rounded-2xl p-5 flex items-center justify-between gap-4">
              <div className="space-y-0.5">
                <div className="text-sm font-semibold text-[var(--text-primary)]">
                  No profile configured
                </div>
                <div className="text-xs text-[var(--text-secondary)]">
                  Import a V2Ray / sing-box subscription URL or paste node links to begin.
                </div>
              </div>
              <button
                type="button"
                onClick={() => setAddModalOpen(true)}
                className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-[var(--accent)] text-white text-xs font-semibold hover:opacity-95 shrink-0 cursor-pointer"
              >
                <Plus className="w-4 h-4" aria-hidden="true" />
                <span>Add Profile</span>
              </button>
            </div>
          )}
        </div>

        {/* Center Eclipse Button & Active Node Pill */}
        <div className="flex flex-col items-center justify-center gap-5 my-auto py-2">
          <EclipseButton
            status={connection.status}
            disabled={!activeProfile || !coreInfo.installed}
            onClick={toggleConnect}
            trafficActivity={trafficNorm}
          />

          {connection.error && (
            <div
              role="alert"
              className="max-w-md text-center text-xs text-rose-500 bg-rose-500/12 border border-rose-500/25 rounded-xl px-3.5 py-2"
            >
              {connection.error}
            </div>
          )}

          {activeNode && (
            <div className="flex items-center gap-2 surface-card rounded-full pl-3.5 pr-2 py-1.5">
              <button
                type="button"
                onClick={() => setActiveTab("proxies")}
                className="flex items-center gap-2 text-xs text-[var(--text-primary)] hover:text-[var(--accent)] cursor-pointer"
              >
                <Globe className="w-3.5 h-3.5 text-[var(--accent)]" aria-hidden="true" />
                <span className="font-medium max-w-[200px] truncate">
                  {activeNode.name}
                </span>
                <span className="uppercase text-[10px] font-semibold px-1.5 py-0.5 rounded bg-[var(--bg-pill)] text-[var(--text-secondary)]">
                  {activeNode.protocol}
                </span>
                <ChevronRight className="w-3.5 h-3.5 text-[var(--text-muted)]" aria-hidden="true" />
              </button>

              <button
                type="button"
                onClick={handlePing}
                aria-label="Test active node latency"
                title="Test latency"
                className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-[var(--bg-pill)] hover:opacity-85 text-xs tabular-nums cursor-pointer"
              >
                <SignalBars latencyMs={activeNode.latencyMs} />
                <Activity
                  aria-hidden="true"
                  className={`w-3 h-3 ${pinging ? "animate-pulse text-[var(--accent)]" : latency.colorClass}`}
                />
                <span className={`font-medium ${latency.colorClass}`}>
                  {pinging ? "..." : latency.label}
                </span>
              </button>
            </div>
          )}
        </div>

        {/* Bottom controls: Proxy Mode & Local Ports */}
        <div className="space-y-3">
          <div
            role="group"
            aria-label="Proxy mode"
            className="surface-card rounded-2xl p-1.5 grid grid-cols-3 gap-1.5"
          >
            {(
              [
                { id: "systemProxy", label: "System Proxy" },
                { id: "proxyOnly", label: "Proxy Only" },
                { id: "tun", label: "TUN Mode" },
              ] as const
            ).map((m) => {
              const active = settings.proxyMode === m.id;
              return (
                <button
                  key={m.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => handleModeChange(m.id)}
                  className={`py-2 rounded-xl text-xs font-semibold transition-colors cursor-pointer ${
                    active
                      ? "bg-[var(--accent)] text-white shadow-sm"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)] interactive-hover"
                  }`}
                >
                  {m.label}
                </button>
              );
            })}
          </div>

          <div className="flex items-center justify-center gap-3 text-[11px] font-medium text-[var(--text-muted)]">
            <button
              type="button"
              onClick={() => copyEndpoint("socks", settings.mixedPort)}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg interactive-hover tabular-nums cursor-pointer"
            >
              <span>Mixed/SOCKS: 127.0.0.1:{settings.mixedPort}</span>
              {copiedPort === "socks" ? (
                <Check className="w-3 h-3 text-emerald-500" aria-hidden="true" />
              ) : (
                <Copy className="w-3 h-3" aria-hidden="true" />
              )}
            </button>
            <span aria-hidden="true">•</span>
            <button
              type="button"
              onClick={() => copyEndpoint("http", settings.httpPort)}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg interactive-hover tabular-nums cursor-pointer"
            >
              <span>HTTP: 127.0.0.1:{settings.httpPort}</span>
              {copiedPort === "http" ? (
                <Check className="w-3 h-3 text-emerald-500" aria-hidden="true" />
              ) : (
                <Copy className="w-3 h-3" aria-hidden="true" />
              )}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
