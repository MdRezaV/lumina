import { useState } from "react";
import {
  AlertTriangle,
  Check,
  ChevronRight,
  Copy,
  Download,
  Plus,
  RefreshCw,
} from "lucide-react";
import { EclipseButton } from "../components/EclipseButton";
import { Select } from "../components/Select";
import { SignalBars } from "../components/SignalBars";
import {
  formatBytes,
  formatRemainingDays,
  latencyTone,
} from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type { ChainStatus, ProxyMode } from "../types/lumina";

export function HomePage() {
  const {
    profiles,
    activeProfile,
    activeNode,
    activeGroup,
    connection,
    resolvedAutoNodeName,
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

  const handleQuickChain = async (target: ChainStatus) => {
    const next = settings.chainStatus === target ? "none" : target;
    const needsWarp =
      (next === "extraSecurity" && settings.extraSecurityMode === "warp") ||
      (next === "unblocker" && settings.unblockerMode === "warp");

    if (next !== "none" && needsWarp && !settings.warpConfig) {
      await saveSettings({ ...settings, chainStatus: next });
      setActiveTab("chain");
      showToast("Register free WARP in Chain to activate this hop", "info");
      return;
    }

    try {
      await saveSettings({ ...settings, chainStatus: next });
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
  const groupMember = activeGroup?.servers.find((s) => s.active) ?? null;
  const activeServerLabel = activeGroup
    ? groupMember
      ? `${activeGroup.group.name} · ${groupMember.name}`
      : `${activeGroup.group.name} · Auto`
    : settings.autoSelect
      ? resolvedAutoNodeName
        ? `Auto · ${resolvedAutoNodeName}`
        : "Auto (Best)"
      : activeNode?.name;
  const activeServerTag = activeGroup
    ? activeGroup.group.kind === "select"
      ? "group"
      : "auto"
    : settings.autoSelect
      ? settings.preferredCountry ?? "ALL"
      : activeNode?.protocol;

  return (
    <div className="h-full flex flex-col overflow-y-auto bg-[var(--bg-app)]">
      <div className="flex-1 flex flex-col max-w-2xl w-full mx-auto p-4 sm:p-6 justify-between gap-4 sm:gap-6">
        {/* Top: Core notice + Active profile */}
        <div className="space-y-3">
          {!coreInfo.installed && (
            <div className="surface-card rounded-xl px-4 py-3 flex items-center justify-between gap-3 border-[var(--warning)]">
              <div className="flex items-center gap-2.5 text-xs text-[var(--text-primary)]">
                <AlertTriangle
                  className="w-4 h-4 text-[var(--warning)] shrink-0"
                  strokeWidth={1.5}
                  aria-hidden="true"
                />
                <span>
                  <code className="">
                    {settings.coreType === "xray"
                      ? "xray"
                      : settings.coreType === "pattCore"
                        ? "pattcore"
                        : "sing-box"}
                  </code>{" "}
                  core is not installed
                </span>
              </div>
              <button
                type="button"
                onClick={() => downloadCore(settings.coreType)}
                className="btn-primary h-8 flex items-center gap-1.5 px-3 rounded-lg text-xs font-medium shrink-0 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                <span>
                  Download{" "}
                  {settings.coreType === "xray"
                    ? "xray"
                    : settings.coreType === "pattCore"
                      ? "pattcore"
                      : "sing-box"}
                </span>
              </button>
            </div>
          )}

          {activeProfile ? (
            <div className="surface-card rounded-xl p-5 space-y-3">
              <div className="flex items-center justify-between gap-3">
                <div className="min-w-0 flex items-center gap-3 flex-wrap">
                  {profiles.length > 1 ? (
                    <Select
                      variant="ghost"
                      ariaLabel="Active profile"
                      value={activeProfile.id}
                      onChange={(id) => setActiveProfile(id)}
                      options={profiles.map((p) => ({
                        value: p.id,
                        label: p.name,
                      }))}
                    />
                  ) : (
                    <span className="text-base font-medium text-[var(--text-primary)] truncate">
                      {activeProfile.name}
                    </span>
                  )}
                  <span className=" text-[13px] text-[var(--text-muted)] tabular-nums">
                    {activeProfile.nodes.length} nodes
                  </span>
                  {remainingDays && (
                    <span className=" text-[13px] text-[var(--text-muted)] tabular-nums">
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
                      className="w-9 h-9 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <RefreshCw
                        aria-hidden="true"
                        strokeWidth={1.5}
                        className={`w-4 h-4 ${updatingSub ? "animate-spin" : ""}`}
                      />
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setAddModalOpen(true)}
                    aria-label="Add profile"
                    title="Add profile"
                    className="w-9 h-9 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <Plus className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
                  </button>
                </div>
              </div>

              {totalBytes > 0 && (
                <div className="space-y-1.5">
                  <div className="h-1 w-full rounded-full bg-[var(--bg-raised)] overflow-hidden">
                    <div
                      className="h-full rounded-full bg-[var(--text-primary)]"
                      style={{ width: `${usagePct}%` }}
                    />
                  </div>
                  <div className="flex justify-between text-[13px] text-[var(--text-muted)] tabular-nums">
                    <span>
                      {formatBytes(usedBytes)} used ({usagePct.toFixed(0)}%)
                    </span>
                    <span>{formatBytes(totalBytes)} total</span>
                  </div>
                </div>
              )}
            </div>
          ) : (
            <div className="surface-card rounded-xl p-5 flex items-center justify-between gap-4">
              <div className="space-y-1">
                <div className="text-sm font-medium text-[var(--text-primary)]">
                  No profile configured
                </div>
                <div className="text-xs text-[var(--text-secondary)]">
                  Import a subscription URL or paste proxy links
                </div>
              </div>
              <button
                type="button"
                onClick={() => setAddModalOpen(true)}
                className="btn-primary h-9 flex items-center gap-1.5 px-3.5 rounded-lg text-xs font-medium shrink-0 cursor-pointer"
              >
                <Plus className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
                <span>Add profile</span>
              </button>
            </div>
          )}
        </div>

        {/* Center: Instrument Dial & Active Node Bar */}
        <div className="flex flex-col items-center justify-center gap-6 my-auto py-2">
          <EclipseButton
            status={connection.status}
            disabled={!activeProfile || !coreInfo.installed}
            onClick={toggleConnect}
          />

          {connection.error && (
            <div
              role="alert"
              className="max-w-md text-center text-xs text-[var(--negative)] bg-[var(--negative-soft)] border border-[var(--negative)] rounded-lg px-3.5 py-2"
            >
              {connection.error}
            </div>
          )}

          {(activeGroup || settings.autoSelect || activeNode) && (
            <div className="surface-card rounded-xl flex items-center divide-x divide-[var(--border-hairline)] overflow-hidden">
              <button
                type="button"
                onClick={() => setActiveTab("proxies")}
                className="h-11 flex items-center gap-2.5 px-4 text-sm leading-none text-[var(--text-primary)] interactive-hover cursor-pointer"
              >
                <span className="font-medium max-w-[160px] sm:max-w-[220px] truncate leading-none">
                  {activeServerLabel}
                </span>
                <span className="text-[11px] leading-none text-[var(--text-muted)] uppercase">
                  {activeServerTag}
                </span>
                <ChevronRight
                  className="w-3.5 h-3.5 text-[var(--text-muted)] shrink-0"
                  strokeWidth={1.5}
                  aria-hidden="true"
                />
              </button>

              {activeNode && (
                <button
                  type="button"
                  onClick={handlePing}
                  aria-label="Test active node latency"
                  title="Test latency"
                  className="h-11 flex items-center gap-2 px-3.5 interactive-hover text-sm leading-none tabular-nums cursor-pointer"
                >
                  <SignalBars latencyMs={activeNode.latencyMs} />
                  <span className={`leading-none ${latency.colorClass}`}>
                    {pinging ? "..." : latency.label}
                  </span>
                </button>
              )}
            </div>
          )}
          {!connection.error && activeNode?.lastError && (
            <div
              title={activeNode.lastError}
              className="max-w-full px-3 text-xs text-[var(--negative)] truncate text-center"
            >
              {activeNode.lastError}
            </div>
          )}
        </div>

        {/* Bottom: Minimal Control Dock */}
        <div className="max-w-md w-full mx-auto space-y-2.5 pb-1">
          <div
            role="group"
            aria-label="Proxy mode"
            className="surface-card rounded-full p-1 grid grid-cols-3 gap-1"
          >
            {(
              [
                { id: "systemProxy", label: "System" },
                { id: "proxyOnly", label: "Proxy" },
                { id: "tun", label: "TUN" },
              ] as const
            ).map((m) => {
              const active = settings.proxyMode === m.id;
              return (
                <button
                  key={m.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => handleModeChange(m.id)}
                  className={`h-8 rounded-full text-xs tracking-wide transition-all duration-150 cursor-pointer ${
                    active
                      ? "surface-raised font-medium text-[var(--text-primary)] shadow-xs"
                      : "font-normal text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  {m.label}
                </button>
              );
            })}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 px-1">
            <div className="flex items-center gap-1.5">
              {(
                [
                  {
                    id: "extraSecurity" as const,
                    label: "Security",
                    mode: settings.extraSecurityMode,
                    dot: "bg-[var(--positive)]",
                  },
                  {
                    id: "unblocker" as const,
                    label: "Unblocker",
                    mode: settings.unblockerMode,
                    dot: "bg-[var(--warning)]",
                  },
                ] as const
              ).map((item) => {
                const active = settings.chainStatus === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => handleQuickChain(item.id)}
                    title={
                      active
                        ? `${item.label}: ${item.mode.toUpperCase()}`
                        : `Enable ${item.label.toLowerCase()}`
                    }
                    className={`h-7 px-2.5 rounded-full border text-xs flex items-center gap-1.5 transition-colors duration-150 cursor-pointer ${
                      active
                        ? "border-[var(--border-strong)] bg-[var(--bg-raised)] text-[var(--text-primary)] font-medium"
                        : "border-[var(--border-hairline)] text-[var(--text-muted)] hover:text-[var(--text-secondary)] hover:border-[var(--border-strong)]"
                    }`}
                  >
                    <span
                      className={`w-1.5 h-1.5 rounded-full ${
                        active ? item.dot : "bg-[var(--text-muted)]/50"
                      }`}
                      aria-hidden="true"
                    />
                    <span>{item.label}</span>
                    {active && (
                      <span className="text-[10px] uppercase text-[var(--text-muted)]">
                        {item.mode}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-1 font-mono text-[11px] text-[var(--text-muted)]">
              <button
                type="button"
                onClick={() => copyEndpoint("socks", settings.mixedPort)}
                title={`Copy 127.0.0.1:${settings.mixedPort}`}
                className="h-7 px-2 rounded-full flex items-center gap-1 interactive-hover tabular-nums cursor-pointer"
              >
                <span>SOCKS :{settings.mixedPort}</span>
                {copiedPort === "socks" ? (
                  <Check
                    className="w-3 h-3 text-[var(--positive)]"
                    strokeWidth={1.75}
                    aria-hidden="true"
                  />
                ) : (
                  <Copy className="w-3 h-3 opacity-60" strokeWidth={1.5} aria-hidden="true" />
                )}
              </button>
              <span className="opacity-30" aria-hidden="true">
                ·
              </span>
              <button
                type="button"
                onClick={() => copyEndpoint("http", settings.httpPort)}
                title={`Copy 127.0.0.1:${settings.httpPort}`}
                className="h-7 px-2 rounded-full flex items-center gap-1 interactive-hover tabular-nums cursor-pointer"
              >
                <span>HTTP :{settings.httpPort}</span>
                {copiedPort === "http" ? (
                  <Check
                    className="w-3 h-3 text-[var(--positive)]"
                    strokeWidth={1.75}
                    aria-hidden="true"
                  />
                ) : (
                  <Copy className="w-3 h-3 opacity-60" strokeWidth={1.5} aria-hidden="true" />
                )}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
