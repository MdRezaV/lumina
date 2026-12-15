import { memo, useCallback, useEffect, useMemo, useState } from "react"
import {
  Activity,
  Check,
  ChevronDown,
  Gauge,
  Loader2,
  Search,
  Square,
  Zap,
} from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { ProtocolBadge } from "../components/ProtocolBadge"
import { SignalBars } from "../components/SignalBars"
import { SpeedTestModal } from "../components/SpeedTestModal"
import { Button } from "../components/ui/button"
import { Card } from "../components/ui/card"
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "../components/ui/empty"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "../components/ui/input-group"
import { SelectField } from "../components/SelectField"
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group"
import { displayName, latencyTone } from "../lib/format";
import { api } from "../lib/tauri";
import { useSpeedTestProgress } from "../store/liveStore";
import { useLumina } from "../store/useLuminaStore";
import type { NodeReliability, ProxyNode, ProxySortBy } from "../types/lumina";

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

/** Radix treats an empty string as a placeholder, so "no filter" needs a key. */
const ALL_COUNTRIES = "all";

/** How many server cards are mounted before the list has to be grown. */
const PAGE_SIZE = 60;

interface ProxyCardProps {
  node: ProxyNode;
  reliability?: NodeReliability;
  isSelected: boolean;
  isCurrentSpeedTarget: boolean;
  isTesting: boolean;
  isSpeedTesting: boolean;
  onSelect: (nodeId: string) => void;
  onSpeedTest: (nodeId: string) => void;
  onLatencyTest: (nodeId: string) => void;
}

const ProxyCard = memo(function ProxyCard({
  node,
  reliability,
  isSelected,
  isCurrentSpeedTarget,
  isTesting,
  isSpeedTesting,
  onSelect,
  onSpeedTest,
  onLatencyTest,
}: ProxyCardProps) {
  const lat = latencyTone(node.latencyMs);
  const hasDown = node.speedMbps !== undefined && node.speedMbps !== null;
  const hasUp = node.uploadMbps !== undefined && node.uploadMbps !== null;

  return (
    <Card
      className={`relative gap-3 py-3.5 transition-colors hover:border-hairline-strong ${
        isSelected
          ? "border-primary bg-primary/5"
          : isCurrentSpeedTarget
            ? "border-hairline-strong"
            : ""
      }`}
    >
      <button
        type="button"
        aria-pressed={isSelected}
        onClick={() => onSelect(node.id)}
        className="focus-ring-inset absolute inset-0 z-0 rounded-[inherit]"
      >
        <span className="sr-only">
          {isSelected ? `Selected server: ${node.name}` : `Select server: ${node.name}`}
        </span>
      </button>

      <div className="pointer-events-none relative z-10 flex min-w-0 flex-col gap-1.5 px-4">
        <div className="flex items-center justify-between gap-2">
          <span className="truncate text-sm font-medium">{displayName(node.name)}</span>
          <div className="flex shrink-0 items-center gap-1.5">
            {reliability && reliability.checks > 0 && (
              <span
                title={`${reliability.successes}/${reliability.checks} checks${
                  reliability.avgLatencyMs != null
                    ? ` · avg ${reliability.avgLatencyMs} ms`
                    : ""
                }`}
                className={`rounded bg-muted px-1.5 py-0.5 font-mono text-[10px] tabular-nums ${
                  reliability.reliabilityScore >= 80
                    ? "text-success"
                    : reliability.reliabilityScore >= 50
                      ? "text-warning"
                      : "text-danger"
                }`}
              >
                {Math.round(reliability.reliabilityScore)}%
              </span>
            )}
            {node.countryCode && (
              <span className="font-mono text-[11px] text-muted-foreground">
                {node.countryCode}
              </span>
            )}
            {isSelected && (
              <Check className="size-3.5 text-primary-strong" strokeWidth={2.25} aria-hidden="true" />
            )}
          </div>
        </div>

        <div className="truncate font-mono text-[11px] text-muted-foreground tabular-nums">
          {node.server}:{node.port}
        </div>

        {node.lastError && (
          <div
            title={node.lastError}
            className="truncate text-[11px] font-medium text-danger"
          >
            {node.lastError.startsWith("NOT Secure")
              ? "NOT Secure"
              : node.lastError}
          </div>
        )}
      </div>

      <div className="pointer-events-none relative z-10 flex items-center justify-between gap-2 border-t border-hairline px-4 pt-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <ProtocolBadge protocol={node.protocol} />
          <span className="truncate text-[11px] text-muted-foreground">
            {node.transport.network}
            {node.tls.realityPublicKey ? " · reality" : ""}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          <button
            type="button"
            aria-label={`Measure the speed of ${node.name}`}
            title="Speed test"
            onClick={(e) => {
              e.stopPropagation();
              onSpeedTest(node.id);
            }}
            className="pointer-events-auto flex h-7 items-center gap-1.5 rounded-md px-1.5 font-mono text-[11px] tabular-nums text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <Gauge
              className={`size-3.5 ${isSpeedTesting ? "animate-spin" : ""}`}
              strokeWidth={1.6}
              aria-hidden="true"
            />
            {hasDown && <span>↓{node.speedMbps!.toFixed(1)}</span>}
            {hasUp && <span>↑{node.uploadMbps!.toFixed(1)}</span>}
          </button>

          <button
            type="button"
            aria-label={`Measure the latency of ${node.name}`}
            title="Ping"
            onClick={(e) => {
              e.stopPropagation();
              onLatencyTest(node.id);
            }}
            className="pointer-events-auto flex h-7 items-center gap-1.5 rounded-md px-1.5 font-mono text-[11px] tabular-nums transition-colors hover:bg-muted hover:text-foreground"
          >
            <SignalBars latencyMs={node.latencyMs} />
            <span className={lat.colorClass}>
              {isTesting ? "···" : lat.label}
            </span>
          </button>
        </div>
      </div>
    </Card>
  );
});

export function ProxiesPage() {
  const {
    activeProfile,
    activeNode,
    connection,
    settings,
    resolvedAutoNodeName,
    pingingAll,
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
  const speedTestProgress = useSpeedTestProgress();

  const [query, setQuery] = useState("");
  const protocolFilter = settings.proxyProtocolFilter || "all";
  const sortBy: ProxySortBy = settings.proxySortBy || "default";
  const showResting = settings.showRestingProxies ?? false;
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testingSpeedId, setTestingSpeedId] = useState<string | null>(null);
  const [speedModalOpen, setSpeedModalOpen] = useState(false);
  // A subscription can hold hundreds of servers: only the first ones are
  // mounted until the reader asks for more.
  const [visibleCount, setVisibleCount] = useState(PAGE_SIZE);
  const [reliabilityMap, setReliabilityMap] = useState<
    Record<string, NodeReliability>
  >({});

  const refreshReliability = useCallback(() => {
    void api
      .getNodeReliability()
      .then(setReliabilityMap)
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshReliability();
  }, [refreshReliability]);

  const availableProtocols = useMemo(() => {
    if (!activeProfile) return [];
    return Array.from(new Set(activeProfile.nodes.map((n) => n.protocol)));
  }, [activeProfile]);

  const countryOptions = useMemo(() => {
    const counts = new Map<string, number>();
    for (const n of activeProfile?.nodes ?? []) {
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
    return [{ value: ALL_COUNTRIES, label: "All countries" }, ...items];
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

  const visibleActive = activeList.slice(0, visibleCount);
  const visibleResting = restingList.slice(0, visibleCount);
  const hiddenActive = activeList.length - visibleActive.length;
  const hiddenResting = showResting ? restingList.length - visibleResting.length : 0;
  const hiddenTotal = hiddenActive + hiddenResting;

  if (!activeProfile) {
    return (
      <div className="flex h-full flex-col">
        <PageHeader title="Proxies" description="Browse and test the servers of a profile." />
        <PageBody className="grid place-items-center px-6 py-16">
          <Empty className="max-w-sm">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Activity aria-hidden="true" />
              </EmptyMedia>
              <EmptyTitle>No active profile</EmptyTitle>
              <EmptyDescription>
                Add a subscription first, then pick the server that should carry
                your traffic.
              </EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button type="button" onClick={() => setAddModalOpen(true)}>
                Add profile
              </Button>
            </EmptyContent>
          </Empty>
        </PageBody>
      </div>
    );
  }

  const handleTestAll = async () => {
    try {
      await testAllLatencies(activeProfile.id);
      refreshReliability();
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handlePickFastest = async () => {
    try {
      const withLatency = activeList
        .filter((n) => n.latencyMs !== null && n.latencyMs !== undefined)
        .sort((a, b) => (a.latencyMs ?? 99999) - (b.latencyMs ?? 99999));
      if (withLatency.length > 0) {
        await selectProxyNode(activeProfile.id, withLatency[0].id);
      } else {
        await handleTestAll();
      }
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleSelectNode = useCallback(
    (nodeId: string) => {
      void selectProxyNode(activeProfile.id, nodeId).catch((err) =>
        showToast(String(err), "error")
      );
    },
    [activeProfile.id, selectProxyNode, showToast]
  );

  const handleSpeedNode = useCallback(
    async (nodeId: string) => {
      setTestingSpeedId(nodeId);
      try {
        await testNodeSpeed(activeProfile.id, nodeId);
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        setTestingSpeedId(null);
      }
    },
    [activeProfile.id, testNodeSpeed, showToast]
  );

  const handleLatencyNode = useCallback(
    async (nodeId: string) => {
      setTestingId(nodeId);
      try {
        await testNodeLatency(activeProfile.id, nodeId);
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        setTestingId(null);
      }
    },
    [activeProfile.id, testNodeLatency, showToast]
  );

  const isSpeedRunning = speedTestProgress?.running ?? false;

  const renderNodeCard = (node: (typeof activeList)[number]) => {
    const isSelected = !settings.autoSelect && activeNode?.id === node.id;
    const isCurrentSpeedTarget =
      isSpeedRunning && speedTestProgress?.currentNodeId === node.id;
    return (
      <ProxyCard
        key={node.id}
        node={node}
        reliability={reliabilityMap[node.id]}
        isSelected={isSelected}
        isCurrentSpeedTarget={isCurrentSpeedTarget}
        isTesting={testingId === node.id}
        isSpeedTesting={testingSpeedId === node.id || isCurrentSpeedTarget}
        onSelect={handleSelectNode}
        onSpeedTest={handleSpeedNode}
        onLatencyTest={handleLatencyNode}
      />
    );
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Proxies"
        description="Choose the server that carries your traffic and measure how it behaves."
        actions={
          <>
            <Button type="button" variant="outline" onClick={handlePickFastest}>
              <Zap data-icon="inline-start" />
              Fastest
            </Button>
            {isSpeedRunning ? (
              <Button type="button" variant="outline" onClick={cancelSpeedTest}>
                <Square data-icon="inline-start" />
                Stop ({speedTestProgress?.completed}/{speedTestProgress?.total})
              </Button>
            ) : (
              <Button type="button" variant="outline" onClick={() => setSpeedModalOpen(true)}>
                <Gauge data-icon="inline-start" />
                Speed test
              </Button>
            )}
            <Button type="button" onClick={handleTestAll} disabled={pingingAll}>
              {pingingAll ? (
                <Loader2 className="animate-spin" data-icon="inline-start" />
              ) : (
                <Activity data-icon="inline-start" />
              )}
              {pingingAll ? "Pinging" : "Ping all"}
            </Button>
          </>
        }
      />

      <PageBody>
        <div className="mx-auto flex w-full max-w-6xl flex-col gap-4 px-4 py-5 sm:px-6">
          {/* ------------------------------------------------- toolbar */}
          <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
            <InputGroup className="h-9 w-full sm:min-w-[200px] sm:flex-1">
              <InputGroupAddon align="inline-start">
                <Search
                  className="size-4 text-muted-foreground"
                  strokeWidth={1.6}
                  aria-hidden="true"
                />
              </InputGroupAddon>
              <InputGroupInput
                type="text"
                aria-label="Search servers"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search by name, protocol or address"
              />
            </InputGroup>

            <div className="grid grid-cols-1 gap-2 min-[380px]:grid-cols-2 sm:flex sm:items-center">
            <SelectField
              value={settings.preferredCountry ?? ALL_COUNTRIES}
              onValueChange={(cc) =>
                void saveSettings({
                  ...settings,
                  preferredCountry: cc === ALL_COUNTRIES ? null : cc,
                }).catch((err) => showToast(String(err), "error"))
              }
              options={countryOptions}
              className="w-full sm:w-52"
              ariaLabel="Country filter"
            />

            <SelectField
              value={String(settings.maxActiveServers)}
              onValueChange={(v) =>
                void saveSettings({ ...settings, maxActiveServers: Number(v) }).catch(
                  (err) => showToast(String(err), "error")
                )
              }
              options={[
                { value: "0", label: "Keep all servers" },
                { value: "5", label: "Keep the top 5" },
                { value: "10", label: "Keep the top 10" },
                { value: "20", label: "Keep the top 20" },
                { value: "50", label: "Keep the top 50" },
              ]}
              className="w-full sm:w-44"
              ariaLabel="Max active servers"
            />

            <SelectField
              value={sortBy}
              onValueChange={(v) =>
                void saveSettings({ ...settings, proxySortBy: v }).catch((err) =>
                  showToast(String(err), "error")
                )
              }
              options={[
                { value: "default", label: "Sort: default" },
                { value: "latency", label: "Sort: latency" },
                { value: "speed", label: "Sort: speed" },
                { value: "name", label: "Sort: name" },
              ]}
              className="col-span-1 w-full min-[380px]:col-span-2 sm:col-span-1 sm:w-40"
              ariaLabel="Sort servers"
            />
            </div>
          </div>

          {availableProtocols.length > 1 && (
            <ToggleGroup
              type="single"
              variant="outline"
              value={protocolFilter}
              onValueChange={(v) =>
                v &&
                void saveSettings({ ...settings, proxyProtocolFilter: v }).catch(
                  (err) => showToast(String(err), "error")
                )
              }
              className="flex-wrap"
            >
              {["all", ...availableProtocols].map((proto) => (
                <ToggleGroupItem
                  key={proto}
                  value={proto}
                  className="h-7 px-2.5 text-[13px] font-normal data-[state=on]:border-primary data-[state=on]:bg-primary/5 data-[state=on]:font-medium data-[state=on]:text-foreground"
                >
                  {proto}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          )}

          {isSpeedRunning && speedTestProgress && (
            <div className="flex flex-col gap-1.5 rounded-xl border border-hairline bg-card px-4 py-3">
              <div className="flex items-center justify-between gap-3 text-[12px]">
                <span className="text-muted-foreground">
                  Background speed test running
                </span>
                <span className="font-mono tabular-nums">
                  {speedTestProgress.completed} / {speedTestProgress.total}
                </span>
              </div>
              <div className="h-1 w-full overflow-hidden rounded-full bg-muted">
                <div
                  className="h-full rounded-full bg-primary-strong transition-[width] duration-200"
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

          {/* --------------------------------------------------- auto */}
          <button
            type="button"
            aria-pressed={settings.autoSelect}
            onClick={() =>
              void selectProxyNode(activeProfile.id, "auto").catch((err) =>
                showToast(String(err), "error")
              )
            }
            className={`flex flex-wrap items-center justify-between gap-3 rounded-xl border px-4 py-3 text-left transition-colors ${
              settings.autoSelect
                ? "border-primary bg-primary/5"
                : "border-hairline bg-card hover:border-hairline-strong"
            }`}
          >
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-sm font-medium">Auto (best answer)</span>
                {settings.preferredCountry && (
                  <span className="font-mono text-[11px] text-muted-foreground">
                    {settings.preferredCountry}
                  </span>
                )}
                {settings.maxActiveServers > 0 && (
                  <span className="text-[11px] text-muted-foreground">
                    top {settings.maxActiveServers}
                  </span>
                )}
              </div>
              <div className="mt-0.5 truncate text-[12px] text-muted-foreground">
                {settings.autoSelect && resolvedAutoNodeName
                  ? `Carrying traffic through ${resolvedAutoNodeName}`
                  : settings.autoSelect && connection.status === "connected"
                    ? "Selecting fastest server..."
                    : "Picks the server that answers fastest"}
              </div>
            </div>

            {settings.autoSelect && (
              <Check className="size-4 shrink-0 text-primary-strong" strokeWidth={2.25} aria-hidden="true" />
            )}
          </button>

          {/* ------------------------------------------------ servers */}
          {activeList.length === 0 ? (
            <Empty className="max-w-sm">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Search aria-hidden="true" />
                </EmptyMedia>
                <EmptyTitle>No server matches</EmptyTitle>
                <EmptyDescription>
                  Clear the search or widen the filters to see the servers of
                  this profile again.
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
              {visibleActive.map(renderNodeCard)}
            </div>
          )}

          {restingList.length > 0 && (
            <div className="flex flex-col gap-3 pt-1">
              <button
                type="button"
                onClick={() =>
                  void saveSettings({
                    ...settings,
                    showRestingProxies: !showResting,
                  }).catch((err) => showToast(String(err), "error"))
                }
                aria-expanded={showResting}
                className="flex items-center gap-2 self-start text-[13px] font-medium text-muted-foreground transition-colors hover:text-foreground"
              >
                <ChevronDown
                  className={`size-3.5 transition-transform duration-150 ${
                    showResting ? "rotate-180" : ""
                  }`}
                  strokeWidth={1.6}
                  aria-hidden="true"
                />
                Resting servers ({restingList.length})
              </button>
              {showResting && (
                <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
                  {visibleResting.map(renderNodeCard)}
                </div>
              )}
            </div>
          )}

          {hiddenTotal > 0 && (
            <div className="flex justify-center pt-1">
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setVisibleCount((count) => count + PAGE_SIZE)}
              >
                Show more servers ({hiddenTotal} hidden)
              </Button>
            </div>
          )}

          <p className="pt-1 text-[12px] tabular-nums text-muted-foreground">
            {visibleActive.length} of {activeProfile.nodes.length} servers shown
          </p>
        </div>
      </PageBody>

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
              lim,
            );
          } catch (err) {
            showToast(String(err), "error");
          }
        }}
      />
    </div>
  );
}
