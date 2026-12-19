import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  ArrowDown,
  ArrowUpDown,
  AlertCircle,
  ArrowUp,
  Radio,
  X,
  Check,
  ChevronDown,
  Gauge,
  Loader2,
  Search,
  Square,
  Zap,
} from "lucide-react";
import {
  initialOrder,
  nextOrder,
  orderOptions,
  requiresSingBox,
  sortServers,
  splitServers,
  type ServerOrder,
} from "@/lib/proxyList";
import { loadUiState, saveUiState } from "@/lib/uiState";
import { serverMatcher } from "@/lib/serverSearch";
import { PageBody, PageHeader } from "../components/PageHeader";
import { ProtocolBadge } from "../components/ProtocolBadge";
import { SignalBars } from "../components/SignalBars";
import { SpeedTestModal } from "../components/SpeedTestModal";
import { Button } from "../components/ui/button";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "../components/ui/empty";
import { InputGroup, InputGroupAddon, InputGroupInput } from "../components/ui/input-group";
import { SelectField } from "../components/SelectField";
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { displayName, formatEndpoint, latencyTone } from "../lib/format";

import { useSpeedTestProgress } from "../store/liveStore";
import { useLumina } from "../store/useLuminaStore";
import type { NodeReliability, ProxyNode } from "../types/lumina";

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

/** How many server rows are mounted before the list has to be grown. */
const PAGE_SIZE = 60;

const columns = [
  { key: "name", title: "Server" },
  { key: "protocol", title: "Protocol" },
  { key: "speed", title: "Speed (Mbps)" },
  { key: "latency", title: "Latency" },
] as const;

function ServerHeaders({
  count,
  order,
  onSort,
}: {
  count: number;
  order: ServerOrder;
  onSort: (order: ServerOrder) => void;
}) {
  return (
    <div
      role="row"
      className="hidden grid-cols-[minmax(0,1fr)_8rem_7rem_6rem] gap-2 bg-field px-4 text-xs font-medium text-muted-foreground @2xl:grid"
    >
      {columns.map(({ key, title }) => {
        const active = order.startsWith(key + "-");
        const ascending = order.endsWith("-asc");
        const Icon = active ? (ascending ? ArrowUp : ArrowDown) : ArrowUpDown;
        const right = key === "speed" || key === "latency";
        const next = nextOrder(key, order);
        return (
          <div
            key={key}
            role="columnheader"
            aria-sort={active ? (ascending ? "ascending" : "descending") : undefined}
          >
            <button
              type="button"
              aria-label={`Sort by ${title}`}
              title={`Sort by ${title.toLowerCase()}, ${next.endsWith("-asc") ? "ascending" : "descending"}`}
              className={`focus-ring-inset flex h-10 w-full items-center gap-1 rounded-md whitespace-nowrap hover:text-foreground ${right ? "justify-end pr-1" : ""} ${active ? "font-bold text-primary-strong" : ""}`}
              onClick={() => onSort(next)}
            >
              {title}
              {key === "name" && ` (${count.toLocaleString()})`}
              <Icon className="size-3.5 shrink-0" aria-hidden="true" />
            </button>
          </div>
        );
      })}
    </div>
  );
}

interface ProxyRowProps {
  node: ProxyNode;
  reliability?: NodeReliability;
  isSelected: boolean;
  isLive: boolean;
  isSelecting: boolean;
  disabled: boolean;
  needsSingBox: boolean;
  isCurrentSpeedTarget: boolean;
  isTesting: boolean;
  isSpeedTesting: boolean;
  onSelect: (node: ProxyNode) => void;
  onSpeedTest: (nodeId: string) => void;
  onLatencyTest: (nodeId: string) => void;
}

const ProxyRow = memo(function ProxyRow({
  node,
  reliability,
  isSelected,
  isLive,
  isSelecting,
  disabled,
  needsSingBox,
  isCurrentSpeedTarget,
  isTesting,
  isSpeedTesting,
  onSelect,
  onSpeedTest,
  onLatencyTest,
}: ProxyRowProps) {
  const lat = latencyTone(node.latencyMs);
  const endpoint = formatEndpoint(node.server, node.port);
  return (
    <div
      role="row"
      className={`relative grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2 gap-y-2 px-3 py-2.5 @2xl:grid-cols-[minmax(0,1fr)_8rem_7rem_6rem] @2xl:px-4 ${
        isSelected ? "bg-primary-soft" : isCurrentSpeedTarget ? "bg-field" : "hover:bg-field"
      }`}
    >
      <div role="cell" className="min-w-0">
        <button
          type="button"
          disabled={disabled || needsSingBox}
          aria-busy={isSelecting}
          aria-pressed={isSelected}
          onClick={() => onSelect(node)}
          title={
            needsSingBox
              ? "Switch the core to sing-box in Settings to use this server."
              : `${node.name} · ${endpoint}${node.lastError ? " · " + node.lastError : ""}`
          }
          className="focus-ring-inset absolute inset-0 disabled:cursor-not-allowed"
        >
          <span className="sr-only">
            {isSelected ? "Selected server" : "Select server"}: {node.name}
            {needsSingBox && ", requires sing-box"}
          </span>
        </button>
        <div className="pointer-events-none relative flex min-w-0 items-center gap-3">
          <span
            className={`grid size-8 shrink-0 place-items-center rounded-lg text-xs font-bold ${
              isSelected ? "bg-primary text-primary-foreground" : "bg-muted text-muted-foreground"
            }`}
          >
            {isSelecting ? (
              <Loader2 className="size-4 animate-spin" />
            ) : isSelected ? (
              <Check className="size-4" />
            ) : (
              node.countryCode || <Radio className="size-4" />
            )}
          </span>
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <span className="truncate text-[13px] font-semibold">{displayName(node.name)}</span>
              {isSelecting ? (
                <span className="text-xs text-primary-strong">Switching…</span>
              ) : (
                isLive && <span className="text-xs font-semibold text-success">Live</span>
              )}
              {reliability && reliability.checks > 0 && (
                <span className="shrink-0 text-[11px] text-muted-foreground tabular-nums">
                  {Math.round(reliability.reliabilityScore)}%
                </span>
              )}
            </div>
            <div className="mt-0.5 truncate font-mono text-[11px] text-muted-foreground">{endpoint}</div>
            {needsSingBox ? (
              <div className="text-xs text-warning">Requires sing-box</div>
            ) : (
              node.lastError && <div className="truncate text-xs text-danger">{node.lastError}</div>
            )}
          </div>
        </div>
      </div>
      <div
        role="cell"
        className="pointer-events-none relative flex min-w-0 flex-wrap items-center justify-end gap-1.5 @2xl:justify-start"
      >
        <ProtocolBadge protocol={node.protocol} />
        <span className="truncate text-[11px] text-muted-foreground">
          {node.transport.network}
          {node.tls.realityPublicKey ? " · reality" : ""}
        </span>
      </div>
      <div role="cell" className="min-w-0 justify-self-start @2xl:justify-self-end">
        <button
          type="button"
          aria-label={`Measure the speed of ${node.name}`}
          title="Speed test (Mbps)"
          disabled={isSpeedTesting}
          onClick={() => onSpeedTest(node.id)}
          className="relative flex min-h-8 items-center justify-self-start gap-2 rounded-md px-2 text-xs text-muted-foreground tabular-nums hover:bg-muted hover:text-foreground @2xl:justify-self-end"
        >
          {isSpeedTesting ? (
            <Loader2 className="size-4 animate-spin" />
          ) : node.speedMbps == null && node.uploadMbps == null ? (
            <>
              <Gauge className="size-4" />
              Test
            </>
          ) : (
            <span className="flex flex-wrap gap-x-2 @2xl:flex-col">
              {node.speedMbps != null && (
                <span className="flex items-center gap-1">
                  <ArrowDown className="size-3 text-download" />
                  {node.speedMbps.toFixed(1)}
                </span>
              )}
              {node.uploadMbps != null && (
                <span className="flex items-center gap-1">
                  <ArrowUp className="size-3 text-upload" />
                  {node.uploadMbps.toFixed(1)}
                </span>
              )}
            </span>
          )}
        </button>
      </div>
      <div role="cell" className="justify-self-end">
        <button
          type="button"
          aria-label={`Measure the latency of ${node.name}`}
          title="Ping"
          disabled={isTesting}
          onClick={() => onLatencyTest(node.id)}
          className="relative flex min-h-8 items-center justify-self-end gap-2 rounded-md px-1.5 text-xs font-semibold tabular-nums hover:bg-muted"
        >
          <SignalBars latencyMs={node.latencyMs} />
          <span className={lat.colorClass}>
            {isTesting ? "…" : node.latencyMs == null ? "Ping" : lat.label}
          </span>
        </button>
      </div>
    </div>
  );
});

export function ProxiesPage() {
  const {
    activeProfile,
    activeGroup,
    activeNode,
    resolvedAutoNode,
    getNodeReliability,
    feedInterrupted,
    connection,
    settings,
    resolvedAutoNodeName,
    pingingAll,
    selectingNodeId,
    setActiveTab,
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
  const [sortBy, setSortBy] = useState(() => initialOrder(settings.proxySortBy, loadUiState("proxies.sort")));
  const changeSort = (order: ServerOrder) => {
    setSortBy(order);
    saveUiState("proxies.sort", `${settings.proxySortBy}/${order}`);
  };
  const [selectionError, setSelectionError] = useState("");
  const switching =
    !!selectingNodeId ||
    feedInterrupted ||
    connection.status === "connecting" ||
    connection.status === "disconnecting";
  const showResting = settings.showRestingProxies ?? false;
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testingSpeedId, setTestingSpeedId] = useState<string | null>(null);
  const [speedModalOpen, setSpeedModalOpen] = useState(false);
  // A subscription can hold hundreds of servers: only the first ones are
  // mounted until the reader asks for more.
  const [visibleCount, setVisibleCount] = useState(PAGE_SIZE);
  const [reliabilityMap, setReliabilityMap] = useState<Record<string, NodeReliability>>({});

  const refreshReliability = useCallback(() => {
    void getNodeReliability()
      .then(setReliabilityMap)
      .catch(() => {});
  }, [getNodeReliability]);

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

  const lists = useMemo(() => {
    if (!activeProfile) return { activeList: [], restingList: [] };
    const matches = serverMatcher(query);
    const country = settings.preferredCountry ?? "";
    const filtered = activeProfile.nodes.filter((n) => {
      if (protocolFilter !== "all" && n.protocol !== protocolFilter) {
        return false;
      }
      if (country && n.countryCode !== country) {
        return false;
      }
      return matches(n);
    });

    return splitServers(filtered, settings.maxActiveServers, settings.coreType);
  }, [
    activeProfile,
    query,
    protocolFilter,
    settings.preferredCountry,
    settings.maxActiveServers,
    settings.coreType,
  ]);

  const activeList = useMemo(() => sortServers(lists.activeList, sortBy), [lists.activeList, sortBy]);
  const restingList = useMemo(
    () => (showResting ? sortServers(lists.restingList, sortBy) : lists.restingList),
    [lists.restingList, showResting, sortBy],
  );
  const visibleActive = activeList.slice(0, visibleCount);
  const visibleResting = restingList.slice(0, visibleCount);
  const hiddenActive = activeList.length - visibleActive.length;
  const hiddenResting = showResting ? restingList.length - visibleResting.length : 0;
  const hiddenTotal = hiddenActive + hiddenResting;

  const profileId = activeProfile?.id ?? "";
  const choice = useRef(0);
  useEffect(() => {
    setVisibleCount(PAGE_SIZE);
    return () => {
      choice.current++;
    };
  }, [profileId, query, protocolFilter, settings.preferredCountry, settings.maxActiveServers, sortBy]);
  useEffect(() => setSelectionError(""), [profileId]);
  const handleSelectNode = useCallback(
    (node: ProxyNode | "auto") => {
      choice.current++;
      setSelectionError("");
      const id = node === "auto" ? "auto" : node.id;
      void selectProxyNode(profileId, id).catch((err) => {
        const name = node === "auto" ? "Auto" : displayName(node.name);
        setSelectionError(`Could not switch to ${name}. ${err instanceof Error ? err.message : String(err)}`);
      });
    },
    [profileId, selectProxyNode],
  );

  const handleSpeedNode = useCallback(
    async (nodeId: string) => {
      setTestingSpeedId(nodeId);
      try {
        await testNodeSpeed(profileId, nodeId);
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        setTestingSpeedId(null);
      }
    },
    [profileId, testNodeSpeed, showToast],
  );

  const handleLatencyNode = useCallback(
    async (nodeId: string) => {
      setTestingId(nodeId);
      try {
        await testNodeLatency(profileId, nodeId);
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        setTestingId(null);
      }
    },
    [profileId, testNodeLatency, showToast],
  );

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
                Add a subscription first, then pick the server that should carry your traffic.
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
    const results = await testAllLatencies(profileId);
    refreshReliability();
    return results;
  };

  const handlePickFastest = async () => {
    const request = ++choice.current;
    const best = (read: (n: ProxyNode) => number | null | undefined) => {
      let min = Infinity;
      let winner: ProxyNode | undefined;
      for (const node of lists.activeList) {
        if (requiresSingBox(node, settings.coreType)) continue;
        const ms = read(node);
        if (ms != null && ms < min) {
          min = ms;
          winner = node;
        }
      }
      return winner;
    };
    let winner = best((n) => (n.lastError ? null : n.latencyMs));
    if (!winner) {
      const results = await handleTestAll();
      if (!results || choice.current !== request) return;
      winner = best((n) => results[n.id]?.latencyMs);
    }
    if (!winner) {
      showToast("No matching server answered. Try widening the filters.", "error");
      return;
    }
    handleSelectNode(winner);
  };

  const canSelect = (node: ProxyNode) => !requiresSingBox(node, settings.coreType);
  const compatible = activeProfile.nodes.some(canSelect);
  const autoSelected = settings.autoSelect && !activeGroup;
  const isSpeedRunning = speedTestProgress?.running ?? false;
  const hiddenSelection =
    !autoSelected &&
    !activeGroup &&
    activeNode &&
    !visibleActive.some((n) => n.id === activeNode.id) &&
    !(showResting && visibleResting.some((n) => n.id === activeNode.id));

  const renderNodeRow = (node: (typeof activeList)[number]) => {
    const isSelected = !activeGroup && !settings.autoSelect && activeNode?.id === node.id;
    const isCurrentSpeedTarget = isSpeedRunning && speedTestProgress?.currentNodeId === node.id;
    return (
      <ProxyRow
        key={node.id}
        node={node}
        reliability={reliabilityMap[node.id]}
        isSelected={isSelected}
        disabled={switching}
        needsSingBox={!canSelect(node)}
        isSelecting={selectingNodeId === node.id}
        isLive={
          !feedInterrupted &&
          connection.status === "connected" &&
          (autoSelected || activeGroup
            ? resolvedAutoNode?.nodeId === node.id &&
              (!resolvedAutoNode.profileId || resolvedAutoNode.profileId === profileId)
            : connection.activeNodeId === node.id && connection.activeProfileId === profileId)
        }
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
        className="max-[360px]:[&_button_svg]:hidden"
        description={`${activeProfile.name} · ${activeProfile.nodes.length.toLocaleString()} servers`}
        actions={
          <>
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={switching || pingingAll || !activeList.some(canSelect)}
              onClick={handlePickFastest}
            >
              <Zap data-icon="inline-start" />
              Fastest
            </Button>
            {isSpeedRunning ? (
              <Button type="button" variant="outline" size="sm" onClick={cancelSpeedTest}>
                <Square data-icon="inline-start" />
                Stop ({speedTestProgress?.completed}/{speedTestProgress?.total})
              </Button>
            ) : (
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={!activeList.length}
                onClick={() => setSpeedModalOpen(true)}
              >
                <Gauge data-icon="inline-start" />
                Speed test
              </Button>
            )}
            <Button type="button" size="sm" onClick={handleTestAll} disabled={pingingAll}>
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

      {selectionError && (
        <div
          role="alert"
          className="flex shrink-0 items-start gap-2 border-b border-hairline bg-danger-soft px-4 py-3 text-[13px] text-danger sm:px-6"
        >
          <AlertCircle className="mt-0.5 size-4 shrink-0" />
          <span className="max-h-24 min-w-0 flex-1 overflow-y-auto break-words select-text">
            {selectionError}
          </span>
          <Button variant="ghost" size="xs" onClick={() => setActiveTab("logs")}>
            View logs
          </Button>
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label="Dismiss error"
            onClick={() => setSelectionError("")}
          >
            <X />
          </Button>
        </div>
      )}
      <PageBody>
        <div className="@container mx-auto flex w-full max-w-6xl flex-col gap-3 px-4 py-5 sm:px-6">
          {/* ------------------------------------------------- toolbar */}
          <div className="grid gap-2 @3xl:grid-cols-[minmax(0,1fr)_auto]">
            <InputGroup className="h-9 w-full min-w-0">
              <InputGroupAddon align="inline-start">
                <Search className="size-4 text-muted-foreground" strokeWidth={1.6} aria-hidden="true" />
              </InputGroupAddon>
              <InputGroupInput
                type="text"
                aria-label="Search servers"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search servers"
              />
              {query && (
                <InputGroupAddon align="inline-end">
                  <Button
                    size="icon-xs"
                    variant="ghost"
                    aria-label="Clear search"
                    onClick={() => setQuery("")}
                  >
                    <X />
                  </Button>
                </InputGroupAddon>
              )}
            </InputGroup>

            <div className="grid grid-cols-2 gap-2 @lg:grid-cols-3 @3xl:flex">
              <SelectField
                value={settings.preferredCountry ?? ALL_COUNTRIES}
                onValueChange={(cc) =>
                  void saveSettings({
                    preferredCountry: cc === ALL_COUNTRIES ? null : cc,
                  }).catch((err) => showToast(String(err), "error"))
                }
                options={countryOptions}
                className="w-full @3xl:w-44"
                ariaLabel="Country filter"
              />

              <SelectField
                value={String(settings.maxActiveServers)}
                onValueChange={(v) =>
                  void saveSettings({ maxActiveServers: Number(v) }).catch((err) =>
                    showToast(String(err), "error"),
                  )
                }
                options={[
                  { value: "0", label: "Keep all servers" },
                  { value: "5", label: "Keep the top 5" },
                  { value: "10", label: "Keep the top 10" },
                  { value: "20", label: "Keep the top 20" },
                  { value: "50", label: "Keep the top 50" },
                ]}
                className="w-full @3xl:w-40"
                ariaLabel="Max active servers"
              />

              <SelectField
                value={sortBy}
                onValueChange={changeSort}
                options={orderOptions}
                className="col-span-2 w-full @lg:col-span-1 @3xl:w-40"
                ariaLabel="Sort servers"
              />
            </div>
          </div>

          {(availableProtocols.length > 1 || protocolFilter !== "all") && (
            <ToggleGroup
              type="single"
              variant="outline"
              value={protocolFilter}
              onValueChange={(v) =>
                v &&
                void saveSettings({ proxyProtocolFilter: v }).catch((err) => showToast(String(err), "error"))
              }
              aria-label="Protocol filter"
              className="max-w-full flex-wrap"
            >
              {["all", ...availableProtocols].map((proto) => (
                <ToggleGroupItem
                  key={proto}
                  value={proto}
                  className="h-7 px-2.5 text-[13px] font-normal data-[state=on]:border-primary data-[state=on]:bg-primary/5 data-[state=on]:font-medium data-[state=on]:text-foreground"
                >
                  {proto === "all" ? "All" : proto}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          )}

          {isSpeedRunning && speedTestProgress && (
            <div className="flex flex-col gap-1.5 rounded-xl border border-hairline bg-card px-4 py-3">
              <div className="flex items-center justify-between gap-3 text-[12px]">
                <span className="text-muted-foreground">Background speed test running</span>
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

          {activeGroup && (
            <p className="text-xs text-muted-foreground">
              Using {activeGroup.group.name}. Selecting Auto or a server switches to {activeProfile.name}.
            </p>
          )}
          <button
            type="button"
            disabled={switching || !compatible}
            aria-busy={selectingNodeId === "auto"}
            aria-pressed={autoSelected}
            onClick={() => handleSelectNode("auto")}
            className={`flex items-center justify-between gap-3 rounded-xl border px-4 py-3 text-left transition-colors ${
              autoSelected
                ? "border-primary-strong/50 bg-primary-soft"
                : "border-hairline bg-card hover:border-hairline-strong"
            }`}
          >
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-sm font-medium">Auto</span>
                {settings.preferredCountry && (
                  <span className="font-mono text-[11px] text-muted-foreground">
                    {settings.preferredCountry}
                  </span>
                )}
                {settings.maxActiveServers > 0 && (
                  <span className="text-[11px] text-muted-foreground">top {settings.maxActiveServers}</span>
                )}
              </div>
              <div className="mt-0.5 line-clamp-2 text-xs break-words text-muted-foreground">
                {!compatible
                  ? "This profile requires sing-box. Change the core in Settings."
                  : selectingNodeId === "auto"
                    ? "Switching to Auto…"
                    : autoSelected && feedInterrupted
                      ? "Waiting for live updates…"
                      : autoSelected && resolvedAutoNodeName
                        ? `Carrying traffic through ${resolvedAutoNodeName}`
                        : autoSelected && connection.status === "connected"
                          ? "Finding the active server…"
                          : "Choose a responsive server and recover automatically"}
              </div>
            </div>

            {autoSelected && (
              <Check className="size-4 shrink-0 text-primary-strong" strokeWidth={2.25} aria-hidden="true" />
            )}
          </button>

          {hiddenSelection && (
            <p role="status" className="flex min-w-0 items-center gap-2 text-[13px] text-muted-foreground">
              <Check aria-hidden="true" className="size-4 shrink-0 text-primary-strong" />
              Selected server
              <span className="truncate font-semibold text-foreground" title={activeNode.name}>
                {displayName(activeNode.name)}
              </span>
            </p>
          )}

          {/* ------------------------------------------------ servers */}
          {activeList.length === 0 ? (
            <Empty className="mx-auto max-w-sm">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Search aria-hidden="true" />
                </EmptyMedia>
                <EmptyTitle>No server matches</EmptyTitle>
                <EmptyDescription>
                  Try another search or clear the country and protocol filters.
                </EmptyDescription>
              </EmptyHeader>
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  setQuery("");
                  if (settings.preferredCountry || protocolFilter !== "all")
                    void saveSettings({ preferredCountry: null, proxyProtocolFilter: "all" }).catch((err) =>
                      showToast(String(err), "error"),
                    );
                }}
              >
                Clear filters
              </Button>
            </Empty>
          ) : (
            <div
              role="table"
              aria-label="Servers"
              className="divide-y divide-hairline overflow-hidden rounded-xl border border-hairline bg-card"
            >
              <ServerHeaders count={activeList.length} order={sortBy} onSort={changeSort} />
              {visibleActive.map(renderNodeRow)}
            </div>
          )}

          {restingList.length > 0 && (
            <div className="flex flex-col gap-3 pt-1">
              <button
                type="button"
                onClick={() =>
                  void saveSettings({
                    showRestingProxies: !showResting,
                  }).catch((err) => showToast(String(err), "error"))
                }
                aria-expanded={showResting}
                className="flex items-center gap-2 self-start text-[13px] font-medium text-muted-foreground transition-colors hover:text-foreground"
              >
                <ChevronDown
                  className={`size-3.5 transition-transform duration-150 ${showResting ? "rotate-180" : ""}`}
                  strokeWidth={1.6}
                  aria-hidden="true"
                />
                Resting servers ({restingList.length})
              </button>
              {showResting && (
                <div
                  role="table"
                  aria-label="Resting servers"
                  className="divide-y divide-hairline overflow-hidden rounded-xl border border-hairline bg-card"
                >
                  <ServerHeaders count={restingList.length} order={sortBy} onSort={changeSort} />
                  {visibleResting.map(renderNodeRow)}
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
            {visibleActive.length + (showResting ? visibleResting.length : 0)} of {activeProfile.nodes.length}{" "}
            servers shown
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
