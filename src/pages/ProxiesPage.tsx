import { useMemo, useState } from "react";
import {
  Activity,
  Check,
  ChevronDown,
  Gauge,
  Loader2,
  Search,
  Square,
  Zap,
} from "lucide-react";
import { GroupsPanel } from "../components/GroupsPanel";
import { Select } from "../components/Select";
import { SignalBars } from "../components/SignalBars";
import { SpeedTestModal } from "../components/SpeedTestModal";
import { latencyTone } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type { ProxySortBy } from "../types/lumina";

const COUNTRY_NAMES: Record<string, string> = {
  DE: "Germany",
  NL: "Netherlands",
  US: "United States",
  GB: "United Kingdom",
  FR: "France",
  FI: "Finland",
  TR: "Turkey",
  SG: "Singapore",
  JP: "Japan",
  CA: "Canada",
  SE: "Sweden",
  CH: "Switzerland",
  PL: "Poland",
  HK: "Hong Kong",
  KR: "Korea",
  AU: "Australia",
  IN: "India",
  AE: "UAE",
  AT: "Austria",
  IT: "Italy",
  ES: "Spain",
  NO: "Norway",
  IE: "Ireland",
  RO: "Romania",
  RU: "Russia",
  IR: "Iran",
};

function ViewTabs({
  view,
  onChange,
}: {
  view: "servers" | "groups";
  onChange: (view: "servers" | "groups") => void;
}) {
  return (
    <div
      role="tablist"
      aria-label="Proxies view"
      className="inline-flex self-start rounded-lg surface-card p-1 gap-1"
    >
      {(["servers", "groups"] as const).map((item) => (
        <button
          key={item}
          role="tab"
          type="button"
          aria-selected={view === item}
          onClick={() => onChange(item)}
          className={`h-8 px-3.5 rounded-md text-[13px] capitalize transition-colors duration-150 cursor-pointer ${
            view === item
              ? "surface-raised font-medium text-[var(--text-primary)]"
              : "text-[var(--text-muted)] interactive-hover hover:text-[var(--text-primary)]"
          }`}
        >
          {item}
        </button>
      ))}
    </div>
  );
}

export function ProxiesPage() {
  const {
    activeProfile,
    activeNode,
    settings,
    resolvedAutoNodeName,
    pingingAll,
    speedTestProgress,
    selectProxyNode,
    testNodeLatency,
    testAllLatencies,
    testNodeSpeed,
    startSpeedTest,
    cancelSpeedTest,
    saveSettings,
    setAddModalOpen,
    showToast,
  } = useLumina();

  const [query, setQuery] = useState("");
  const [view, setView] = useState<"servers" | "groups">("servers");
  const protocolFilter = settings.proxyProtocolFilter || "all";
  const sortBy: ProxySortBy = settings.proxySortBy || "default";
  const showResting = settings.showRestingProxies ?? false;
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testingSpeedId, setTestingSpeedId] = useState<string | null>(null);
  const [speedModalOpen, setSpeedModalOpen] = useState(false);

  const availableProtocols = useMemo(() => {
    if (!activeProfile) return [];
    return Array.from(new Set(activeProfile.nodes.map((n) => n.protocol)));
  }, [activeProfile]);

  const countryOptions = useMemo(() => {
    if (!activeProfile) return [{ value: "", label: "All countries" }];
    const counts = new Map<string, number>();
    for (const n of activeProfile.nodes) {
      if (n.countryCode) {
        counts.set(n.countryCode, (counts.get(n.countryCode) ?? 0) + 1);
      }
    }
    const items = Array.from(counts.entries())
      .sort((a, b) => b[1] - a[1])
      .map(([code, count]) => ({
        value: code,
        label: `${code} · ${COUNTRY_NAMES[code] ?? code} (${count})`,
      }));
    return [{ value: "", label: "All countries" }, ...items];
  }, [activeProfile]);

  const { activeList, restingList } = useMemo(() => {
    if (!activeProfile) return { activeList: [], restingList: [] };
    const q = query.trim().toLowerCase();
    const country = settings.preferredCountry ?? "";
    const filtered = activeProfile.nodes.filter((n) => {
      if (protocolFilter !== "all" && n.protocol !== protocolFilter) {
        return false;
      }
      if (country && n.countryCode !== country) {
        return false;
      }
      if (
        q &&
        !n.name.toLowerCase().includes(q) &&
        !n.protocol.toLowerCase().includes(q) &&
        !n.server.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });

    const sorted = [...filtered];
    if (sortBy === "latency") {
      sorted.sort(
        (a, b) =>
          (a.latencyMs ?? Number.MAX_SAFE_INTEGER) -
          (b.latencyMs ?? Number.MAX_SAFE_INTEGER)
      );
    } else if (sortBy === "speed") {
      sorted.sort((a, b) => (b.speedMbps ?? -1) - (a.speedMbps ?? -1));
    } else if (sortBy === "name") {
      sorted.sort((a, b) => a.name.localeCompare(b.name));
    }

    const limit = settings.maxActiveServers;
    if (limit > 0 && sorted.length > limit) {
      return {
        activeList: sorted.slice(0, limit),
        restingList: sorted.slice(limit),
      };
    }
    return { activeList: sorted, restingList: [] };
  }, [
    activeProfile,
    query,
    protocolFilter,
    sortBy,
    settings.preferredCountry,
    settings.maxActiveServers,
  ]);

  if (!activeProfile) {
    if (view === "groups") {
      return (
        <div className="h-full flex flex-col p-4 sm:p-6 gap-4 overflow-hidden">
          <ViewTabs view={view} onChange={setView} />
          <GroupsPanel />
        </div>
      );
    }
    return (
      <div className="h-full flex flex-col items-center justify-center gap-3 p-8 text-center">
        <div className="text-sm font-medium text-[var(--text-primary)]">
          No active profile
        </div>
        <div className="text-xs text-[var(--text-secondary)] max-w-sm">
          Add or select a profile to browse and test servers
        </div>
        <button
          type="button"
          onClick={() => setAddModalOpen(true)}
          className="btn-primary h-9 px-4 rounded-lg text-xs font-medium cursor-pointer"
        >
          Add profile
        </button>
      </div>
    );
  }

  const handleTestAll = async () => {
    await testAllLatencies(activeProfile.id);
  };

  const handleOpenSpeedTest = () => {
    setSpeedModalOpen(true);
  };

  const handlePickFastest = async () => {
    const withLatency = activeList
      .filter((n) => n.latencyMs !== null && n.latencyMs !== undefined)
      .sort((a, b) => (a.latencyMs ?? 99999) - (b.latencyMs ?? 99999));
    if (withLatency.length > 0) {
      await selectProxyNode(activeProfile.id, withLatency[0].id);
    } else {
      await handleTestAll();
    }
  };

  const isSpeedRunning = speedTestProgress?.running ?? false;

  const renderNodeCard = (node: (typeof activeList)[number]) => {
    const isSelected = !settings.autoSelect && activeNode?.id === node.id;
    const isCurrentSpeedTarget =
      isSpeedRunning && speedTestProgress?.currentNodeId === node.id;
    const lat = latencyTone(node.latencyMs);
    const isTesting = testingId === node.id;
    const isSpeedTesting = testingSpeedId === node.id || isCurrentSpeedTarget;
    const hasDown = node.speedMbps !== undefined && node.speedMbps !== null;
    const hasUp = node.uploadMbps !== undefined && node.uploadMbps !== null;

    return (
      <div
        key={node.id}
        role="button"
        tabIndex={0}
        aria-pressed={isSelected}
        onClick={() => selectProxyNode(activeProfile.id, node.id)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            selectProxyNode(activeProfile.id, node.id);
          }
        }}
        className={`rounded-xl p-4 flex flex-col justify-between gap-3 cursor-pointer transition-colors duration-150 ${
          isSelected || isCurrentSpeedTarget
            ? "surface-raised border-[var(--border-strong)]"
            : "surface-card hover:border-[var(--border-strong)]"
        }`}
      >
        <div className="min-w-0 space-y-1">
          <div className="flex items-center justify-between gap-2">
            <span className="text-sm font-medium text-[var(--text-primary)] truncate">
              {node.name}
            </span>
            <div className="flex items-center gap-1.5 shrink-0">
              {node.countryCode && (
                <span className=" text-xs text-[var(--text-muted)]">
                  {node.countryCode}
                </span>
              )}
              {isSelected && (
                <Check
                  className="w-3.5 h-3.5 text-[var(--positive)]"
                  strokeWidth={2}
                  aria-hidden="true"
                />
              )}
            </div>
          </div>
          <div className=" text-xs text-[var(--text-muted)] truncate tabular-nums">
            {node.server}:{node.port}
          </div>
          {node.lastError && (
            <div
              title={node.lastError}
              className="text-[11px] font-medium text-[var(--negative)] truncate"
            >
              {node.lastError.startsWith("NOT Secure")
                ? "NOT Secure"
                : node.lastError}
            </div>
          )}
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className=" text-xs text-[var(--text-muted)] truncate">
            {node.protocol} · {node.transport.network}
            {node.tls.realityPublicKey ? " · reality" : ""}
          </span>

          <div className="flex items-center gap-1 shrink-0">
            <button
              type="button"
              aria-label={`Speed test ${node.name}`}
              title="Speed test"
              onClick={async (e) => {
                e.stopPropagation();
                setTestingSpeedId(node.id);
                try {
                  await testNodeSpeed(activeProfile.id, node.id);
                } catch (err) {
                  showToast(String(err), "error");
                } finally {
                  setTestingSpeedId(null);
                }
              }}
              className="h-8 flex items-center gap-1.5 px-2.5 rounded-md interactive-hover text-[13px] text-[var(--text-secondary)] tabular-nums cursor-pointer"
            >
              <Gauge
                className={`w-3.5 h-3.5 ${isSpeedTesting ? "animate-spin" : ""}`}
                strokeWidth={1.5}
                aria-hidden="true"
              />
              {hasDown && <span>↓{node.speedMbps!.toFixed(1)}</span>}
              {hasUp && <span>↑{node.uploadMbps!.toFixed(1)}</span>}
            </button>

            <button
              type="button"
              aria-label={`Ping ${node.name}`}
              onClick={async (e) => {
                e.stopPropagation();
                setTestingId(node.id);
                try {
                  await testNodeLatency(activeProfile.id, node.id);
                } catch (err) {
                  showToast(String(err), "error");
                } finally {
                  setTestingId(null);
                }
              }}
              className="h-8 flex items-center gap-1.5 px-2.5 rounded-md interactive-hover text-[13px] tabular-nums cursor-pointer"
            >
              <SignalBars latencyMs={node.latencyMs} />
              <span className={lat.colorClass}>
                {isTesting ? "..." : lat.label}
              </span>
            </button>
          </div>
        </div>
      </div>
    );
  };

  return (
    <div className="h-full flex flex-col p-4 sm:p-6 gap-4 overflow-hidden">
      <ViewTabs view={view} onChange={setView} />
      {view === "groups" ? (
        <GroupsPanel />
      ) : (
        <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-medium tracking-tight text-[var(--text-primary)]">
            Proxies
          </h1>
          <p className="text-sm text-[var(--text-muted)] tabular-nums mt-0.5">
            {activeProfile.name} · {activeList.length}/{activeProfile.nodes.length} active
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={handlePickFastest}
            className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
          >
            <Zap className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            <span>Fastest</span>
          </button>
          {isSpeedRunning ? (
            <button
              type="button"
              onClick={cancelSpeedTest}
              className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium text-[var(--negative)] cursor-pointer"
            >
              <Square className="w-3 h-3" strokeWidth={1.5} aria-hidden="true" />
              <span>Stop ({speedTestProgress?.completed}/{speedTestProgress?.total})</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={handleOpenSpeedTest}
              className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
            >
              <Gauge className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              <span>Speed test</span>
            </button>
          )}
          <button
            type="button"
            onClick={handleTestAll}
            disabled={pingingAll}
            className="btn-primary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-60 cursor-pointer"
          >
            {pingingAll ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
            ) : (
              <Activity className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            )}
            <span>{pingingAll ? "Pinging" : "Ping all"}</span>
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative flex-1 min-w-0 basis-[160px]">
          <Search
            className="w-4 h-4 text-[var(--text-muted)] absolute left-3 top-1/2 -translate-y-1/2"
            strokeWidth={1.5}
            aria-hidden="true"
          />
          <input
            type="text"
            aria-label="Search servers"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search"
            className="surface-input w-full h-10 pl-9 pr-3.5 rounded-lg text-sm placeholder:text-[var(--text-muted)]"
          />
        </div>

        <Select<string>
          ariaLabel="Country filter"
          value={settings.preferredCountry ?? ""}
          onChange={(cc) =>
            saveSettings({ ...settings, preferredCountry: cc || null })
          }
          className="w-full sm:w-48"
          options={countryOptions}
        />

        <Select<string>
          ariaLabel="Max active servers"
          value={String(settings.maxActiveServers)}
          onChange={(v) =>
            saveSettings({ ...settings, maxActiveServers: Number(v) })
          }
          className="w-full sm:w-40"
          options={[
            { value: "0", label: "Limit: All" },
            { value: "5", label: "Keep top 5" },
            { value: "10", label: "Keep top 10" },
            { value: "20", label: "Keep top 20" },
            { value: "50", label: "Keep top 50" },
          ]}
        />

        <Select<ProxySortBy>
          ariaLabel="Sort proxies"
          value={sortBy}
          onChange={(v) => saveSettings({ ...settings, proxySortBy: v })}
          className="w-full sm:w-40"
          options={[
            { value: "default", label: "Sort: Default" },
            { value: "latency", label: "Sort: Latency" },
            { value: "speed", label: "Sort: Speed" },
            { value: "name", label: "Sort: Name" },
          ]}
        />
      </div>

      {isSpeedRunning && speedTestProgress && (
        <div className="surface-card rounded-xl px-4 py-2.5 space-y-1.5">
          <div className="flex items-center justify-between text-xs">
            <span className="text-[var(--text-secondary)]">
              Running background speed test
            </span>
            <span className=" text-[var(--text-primary)] tabular-nums">
              {speedTestProgress.completed} / {speedTestProgress.total}
            </span>
          </div>
          <div className="h-1 w-full rounded-full bg-[var(--bg-raised)] overflow-hidden">
            <div
              className="h-full rounded-full bg-[var(--positive)] transition-[width] duration-200"
              style={{
                width: `${
                  speedTestProgress.total > 0
                    ? (speedTestProgress.completed / speedTestProgress.total) * 100
                    : 0
                }%`,
              }}
            />
          </div>
        </div>
      )}

      {availableProtocols.length > 1 && (
        <div className="flex flex-wrap items-center gap-1">
          {["all", ...availableProtocols].map((proto) => {
            const active = protocolFilter === proto;
            return (
              <button
                key={proto}
                type="button"
                onClick={() =>
                  saveSettings({ ...settings, proxyProtocolFilter: proto })
                }
                className={`h-8 px-3 rounded-md text-[13px] transition-colors duration-150 cursor-pointer ${
                  active
                    ? "surface-raised font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-muted)] interactive-hover hover:text-[var(--text-primary)]"
                }`}
              >
                {proto}
              </button>
            );
          })}
        </div>
      )}

      <div className="flex-1 overflow-y-auto pr-1 space-y-4">
        {/* Pinned Auto (Best) selection card */}
        <div
          role="button"
          tabIndex={0}
          aria-pressed={settings.autoSelect}
          onClick={() => selectProxyNode(activeProfile.id, "auto")}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              selectProxyNode(activeProfile.id, "auto");
            }
          }}
          className={`rounded-xl p-4 flex flex-wrap sm:flex-nowrap items-center justify-between gap-3 sm:gap-4 cursor-pointer transition-colors duration-150 ${
            settings.autoSelect
              ? "surface-raised border-[var(--border-strong)]"
              : "surface-card hover:border-[var(--border-strong)]"
          }`}
        >
          <div className="min-w-0 space-y-0.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-base font-medium text-[var(--text-primary)]">
                Auto (Best)
              </span>
              {settings.preferredCountry && (
                <span className=" text-xs text-[var(--text-muted)]">
                  · {settings.preferredCountry}
                </span>
              )}
              {settings.maxActiveServers > 0 && (
                <span className=" text-xs text-[var(--text-muted)]">
                  · top {settings.maxActiveServers}
                </span>
              )}
            </div>
            <div className="text-[13px] text-[var(--text-secondary)] truncate">
              {settings.autoSelect && resolvedAutoNodeName
                ? `Active: ${resolvedAutoNodeName}`
                : "Automatically picks lowest-latency server"}
            </div>
          </div>

          {settings.autoSelect && (
            <Check
              className="w-4 h-4 text-[var(--positive)] shrink-0"
              strokeWidth={2}
              aria-hidden="true"
            />
          )}
        </div>

        {/* Active servers grid */}
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
          {activeList.map(renderNodeCard)}
        </div>

        {/* Resting servers (when Keep Top limit is active) */}
        {restingList.length > 0 && (
          <div className="space-y-3 pt-2">
            <button
              type="button"
              onClick={() =>
                saveSettings({
                  ...settings,
                  showRestingProxies: !showResting,
                })
              }
              className="flex items-center gap-2 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <ChevronDown
                className={`w-3.5 h-3.5 transition-transform duration-150 ${
                  showResting ? "rotate-180" : ""
                }`}
                strokeWidth={1.5}
                aria-hidden="true"
              />
              <span>Resting servers ({restingList.length})</span>
            </button>
            {showResting && (
              <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
                {restingList.map(renderNodeCard)}
              </div>
            )}
          </div>
        )}
      </div>

      <SpeedTestModal
        open={speedModalOpen}
        totalAvailable={activeList.length}
        initialDirection={settings.speedTestDirection}
        initialSizeMb={settings.speedTestSizeMb}
        initialLimit={settings.speedTestLimit}
        onClose={() => setSpeedModalOpen(false)}
        onStart={async (dir, sizeMb, lim) => {
          try {
            await startSpeedTest(
              activeProfile.id,
              activeList.map((n) => n.id),
              dir,
              sizeMb,
              lim
            );
          } catch (err) {
            showToast(String(err), "error");
          }
        }}
      />
        </>
      )}
    </div>
  );
}
