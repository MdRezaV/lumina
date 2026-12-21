import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  Clock3,
  Cpu,
  Pause,
  Play,
  RefreshCw,
  Search,
  Settings2,
  Trash2,
  X,
} from "lucide-react";
import { PageBody, PageHeader } from "@/components/PageHeader";
import { SetupPicker } from "@/components/SetupPicker";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty";
import { Input } from "@/components/ui/input";
import { SelectField } from "@/components/SelectField";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useLuminaStats } from "@/store/liveStore";
import { formatBytes, formatEndpoint, formatDuration, formatSpeed } from "@/lib/format";
import { visiblePoll } from "@/lib/visiblePoll";
import { loadUiState, saveUiState } from "@/lib/uiState";
import { useLumina } from "@/store/useLuminaStore";
import type { ActiveConnection, ActiveConnectionsSnapshot } from "@/types/lumina";

type ConnectionSort = "newest" | "download" | "upload" | "host";

function formatAge(isoStart: string): string {
  const ts = Date.parse(isoStart);
  if (!Number.isFinite(ts)) return "-";
  const sec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (sec < 60) return `${sec}s`;
  const min = Math.floor(sec / 60);
  if (min < 60) return `${min}m ${sec % 60}s`;
  const hr = Math.floor(min / 60);
  return `${hr}h ${min % 60}m`;
}

function processBaseName(path: string): string {
  if (!path) return "";
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

type Breakdown = { key: string; count: number; download: number; upload: number };

function summarize(connections: ActiveConnection[], keyOf: (c: ActiveConnection) => string) {
  const map = new Map<string, Breakdown>();
  for (const conn of connections) {
    const key = keyOf(conn);
    const row = map.get(key) ?? { key, count: 0, download: 0, upload: 0 };
    row.count++;
    row.download += conn.download;
    row.upload += conn.upload;
    map.set(key, row);
  }
  return [...map.values()].sort((a, b) => b.download + b.upload - a.download - a.upload);
}

const TrafficBreakdown = memo(function TrafficBreakdown({
  title,
  label,
  rows,
}: {
  title: string;
  label: string;
  rows: Breakdown[];
}) {
  return (
    <Card className="@container min-w-0 gap-0 py-0">
      <h2 className="border-b border-hairline px-4 py-3.5 text-sm font-semibold">{title}</h2>
      <Table aria-label={title} className="table-fixed text-xs">
        <TableHeader className="bg-field">
          <TableRow>
            <TableHead className="pl-4">{label}</TableHead>
            <TableHead className="w-24 pr-4 text-right @sm:hidden">Traffic</TableHead>
            <TableHead className="hidden w-14 text-right @sm:table-cell">Flows</TableHead>
            <TableHead className="hidden w-20 text-right @sm:table-cell">Down</TableHead>
            <TableHead className="hidden w-20 pr-4 text-right @sm:table-cell">Up</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody className="tabular-nums">
          {!rows.length && (
            <TableRow>
              <TableCell colSpan={4} className="py-8 text-center text-muted-foreground">
                No active traffic yet.
              </TableCell>
            </TableRow>
          )}
          {rows.map((row) => (
            <TableRow key={row.key}>
              <TableCell className="py-3 pl-4" title={row.key}>
                <div className="whitespace-normal [overflow-wrap:anywhere] @sm:truncate">{row.key}</div>
                <div className="mt-1 text-muted-foreground @sm:hidden">
                  {row.count} {row.count === 1 ? "flow" : "flows"}
                </div>
              </TableCell>
              <TableCell className="pr-4 @sm:hidden">
                <TrafficAmounts download={row.download} upload={row.upload} />
              </TableCell>
              <TableCell className="hidden text-right @sm:table-cell">{row.count}</TableCell>
              <TableCell className="hidden text-right @sm:table-cell">{formatBytes(row.download)}</TableCell>
              <TableCell className="hidden pr-4 text-right @sm:table-cell">
                {formatBytes(row.upload)}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Card>
  );
});

function Metric({
  label,
  value,
  icon: Icon,
  tone,
}: {
  label: string;
  value: string;
  icon: typeof Activity;
  tone: string;
}) {
  return (
    <Card className="min-w-0 gap-1 p-3.5 @lg:p-4">
      <div className={`flex items-center gap-1.5 text-xs font-medium ${tone}`}>
        <Icon className="size-3.5 shrink-0" aria-hidden="true" />
        {label}
      </div>
      <span className="text-lg font-bold tabular-nums @lg:text-xl">{value}</span>
    </Card>
  );
}

// The daemon streams totals for the default setup even on a core that
// cannot enumerate sockets. Never report its counters on another setup.
function DefaultTraffic() {
  const stats = useLuminaStats();
  return (
    <div className="grid grid-cols-2 gap-3 @2xl:grid-cols-4">
      <Metric label="Download" value={formatSpeed(stats.downSpeed)} icon={ArrowDown} tone="text-download" />
      <Metric label="Upload" value={formatSpeed(stats.upSpeed)} icon={ArrowUp} tone="text-upload" />
      <Metric
        label="Transferred"
        value={formatBytes(stats.totalDown + stats.totalUp)}
        icon={Activity}
        tone="text-muted-foreground"
      />
      <Metric
        label="Uptime"
        value={formatDuration(stats.uptimeSecs)}
        icon={Clock3}
        tone="text-muted-foreground"
      />
    </div>
  );
}

function TrafficAmounts({ download, upload }: { download: number; upload: number }) {
  return (
    <>
      <div className="flex items-center justify-end gap-1 text-download">
        <ArrowDown aria-label="Down" className="size-3" />
        {formatBytes(download)}
      </div>
      <div className="mt-1 flex items-center justify-end gap-1 text-upload">
        <ArrowUp aria-label="Up" className="size-3" />
        {formatBytes(upload)}
      </div>
    </>
  );
}

const ConnectionTable = memo(function ConnectionTable({
  connections,
  onClose,
  filtered,
}: {
  connections: ActiveConnection[];
  onClose: (conn: ActiveConnection) => void;
  filtered: boolean;
}) {
  return (
    <Card className="min-w-0 gap-0 py-0">
      <Table className="table-fixed text-xs tabular-nums" aria-label="Active connections">
        <TableHeader className="bg-field">
          <TableRow>
            <TableHead className="pl-4">Destination</TableHead>
            <TableHead className="hidden w-[24%] @2xl:table-cell">Rule / Chain</TableHead>
            <TableHead className="w-24 text-right @2xl:hidden">Traffic</TableHead>
            <TableHead className="hidden w-24 text-right @2xl:table-cell">Down</TableHead>
            <TableHead className="hidden w-24 text-right @2xl:table-cell">Up</TableHead>
            <TableHead className="hidden w-20 text-right @2xl:table-cell">Age</TableHead>
            <TableHead className="w-12">
              <span className="sr-only">Actions</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {!connections.length && (
            <TableRow>
              <TableCell colSpan={7} className="py-10 text-center text-muted-foreground">
                {filtered ? "No matches for this filter." : "No active connections."}
              </TableCell>
            </TableRow>
          )}
          {connections.map((conn) => {
            const host = conn.host || conn.destinationIp || "Unknown";
            const address = conn.destinationPort ? formatEndpoint(host, Number(conn.destinationPort)) : host;
            const proc = processBaseName(conn.processPath);
            const rule = [conn.rule, conn.rulePayload].filter(Boolean).join(" · ") || "Default";
            const chain = conn.chains.join(" → ") || "Direct";
            const age = formatAge(conn.start);
            const details = (
              <>
                <div className="truncate" title={rule}>
                  {rule}
                </div>
                <div className="truncate text-muted-foreground" title={chain}>
                  {chain}
                </div>
              </>
            );
            return (
              <TableRow key={conn.id}>
                <TableCell className="py-3 pl-4">
                  <div
                    className="text-[13px] font-semibold whitespace-normal [overflow-wrap:anywhere] @2xl:truncate"
                    title={address}
                  >
                    {address}
                  </div>
                  <div className="mt-0.5 truncate text-muted-foreground" title={conn.processPath}>
                    {[conn.network.toUpperCase(), proc].filter(Boolean).join(" · ")}
                    <span className="@2xl:hidden"> · {age}</span>
                  </div>
                  <div className="mt-1.5 space-y-0.5 @2xl:hidden">{details}</div>
                </TableCell>
                <TableCell className="hidden space-y-0.5 @2xl:table-cell">{details}</TableCell>
                <TableCell className="text-right @2xl:hidden">
                  <TrafficAmounts download={conn.download} upload={conn.upload} />
                </TableCell>
                <TableCell className="hidden text-right @2xl:table-cell">
                  {formatBytes(conn.download)}
                </TableCell>
                <TableCell className="hidden text-right @2xl:table-cell">
                  {formatBytes(conn.upload)}
                </TableCell>
                <TableCell className="hidden text-right text-muted-foreground @2xl:table-cell">
                  {age}
                </TableCell>
                <TableCell className="pr-3 pl-1 text-right">
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`Close connection to ${address}`}
                    onClick={() => onClose(conn)}
                    className="text-muted-foreground hover:text-danger"
                  >
                    <X className="size-3.5" aria-hidden="true" />
                  </Button>
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
    </Card>
  );
});

export function ConnectionsPage() {
  const {
    setups,
    defaultSetup,
    settings,
    showToast,
    feedInterrupted,
    setActiveTab,
    getConnections,
    closeConnection,
    closeAllConnections,
  } = useLumina();
  const [setupId, setSetupId] = useState<string | null>(() => loadUiState("connections.setup"));
  const activeSetup = setups.find((s) => s.id === setupId) ?? null;
  const isConnected = activeSetup?.status === "connected";
  const [lastSnapshot, setSnapshot] = useState<ActiveConnectionsSnapshot | null>(null);
  const snapshot = isConnected && !feedInterrupted && lastSnapshot?.setupId === setupId ? lastSnapshot : null;
  const [readError, setReadError] = useState("");
  const [loading, setLoading] = useState(false);
  const [paused, setPaused] = useState(false);
  const [search, setSearch] = useState("");
  const [sortBy, setSortBy] = useState<ConnectionSort>("newest");
  const [viewTab, setViewTab] = useState<"live" | "breakdown">("live");
  // Only the newest poll may write the snapshot, and nothing may be written
  // once the page is gone.
  const requestSeqRef = useRef(0);
  const loadingRef = useRef(false);
  useEffect(() => {
    if (setupId && setups.some((s) => s.id === setupId)) return;
    setSetupId(defaultSetup?.id ?? setups[0]?.id ?? null);
  }, [setups, defaultSetup, setupId]);

  useEffect(() => {
    saveUiState("connections.setup", setupId);
  }, [setupId]);

  const fetchSnapshot = useCallback(async () => {
    if (!setupId || !isConnected || feedInterrupted || loadingRef.current) return;
    loadingRef.current = true;
    const seq = ++requestSeqRef.current;
    setLoading(true);
    try {
      const data = await getConnections(setupId);
      if (seq !== requestSeqRef.current) return;
      setSnapshot(data);
      setReadError("");
    } catch (err) {
      if (seq === requestSeqRef.current) setReadError(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === requestSeqRef.current) {
        loadingRef.current = false;
        setLoading(false);
      }
    }
  }, [setupId, isConnected, feedInterrupted, getConnections]);

  useEffect(() => {
    setSnapshot(null);
    setReadError("");
    setLoading(false);
    return () => {
      requestSeqRef.current++;
      loadingRef.current = false;
    };
  }, [setupId, isConnected, feedInterrupted, activeSetup?.coreType]);

  const supported = snapshot?.supported !== false;
  const needsPausedSnapshot = paused && !snapshot;
  useEffect(() => {
    if (!setupId || !isConnected || !supported || feedInterrupted) return;
    if (paused) {
      if (needsPausedSnapshot) void fetchSnapshot();
      return;
    }
    const poll = visiblePoll(fetchSnapshot, () => (settings.lowPowerMode ? 4000 : 1500));
    return poll.stop;
  }, [
    setupId,
    isConnected,
    supported,
    paused,
    needsPausedSnapshot,
    feedInterrupted,
    fetchSnapshot,
    settings.lowPowerMode,
  ]);

  const handleCloseOne = useCallback(
    async (conn: ActiveConnection) => {
      if (!setupId) return;
      try {
        await closeConnection(conn.id, setupId);
        setSnapshot((prev) =>
          prev?.setupId === setupId
            ? {
                ...prev,
                connections: prev.connections.filter((c) => c.id !== conn.id),
              }
            : prev,
        );
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "error");
      }
    },
    [setupId, closeConnection, showToast],
  );

  const handleCloseAll = async () => {
    if (!setupId) return;
    try {
      await closeAllConnections(setupId);
      setSnapshot((prev) => (prev?.setupId === setupId ? { ...prev, connections: [] } : prev));
      showToast("Closed all active connections", "success");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  const filteredConnections = useMemo(() => {
    if (viewTab !== "live") return [];
    const list = snapshot?.connections ?? [];
    const q = search.trim().toLowerCase();
    const filtered = q
      ? list.filter((c) => {
          const haystack = [
            c.host,
            c.destinationIp,
            c.destinationPort,
            c.network,
            c.processPath,
            c.rule,
            c.rulePayload,
            ...c.chains,
          ]
            .join(" ")
            .toLowerCase();
          return haystack.includes(q);
        })
      : list;

    return [...filtered].sort((a, b) => {
      if (sortBy === "download") return b.download - a.download;
      if (sortBy === "upload") return b.upload - a.upload;
      if (sortBy === "host") return a.host.localeCompare(b.host);
      return Date.parse(b.start) - Date.parse(a.start);
    });
  }, [snapshot?.connections, search, sortBy, viewTab]);

  const hostBreakdown = useMemo(
    () =>
      viewTab === "breakdown"
        ? summarize(snapshot?.connections ?? [], (c) => c.host || c.destinationIp || "Unknown")
        : [],
    [snapshot?.connections, viewTab],
  );
  const chainBreakdown = useMemo(
    () =>
      viewTab === "breakdown"
        ? summarize(snapshot?.connections ?? [], (c) => c.chains.join(" → ") || "Direct")
        : [],
    [snapshot?.connections, viewTab],
  );
  const coreLabel =
    snapshot?.coreType === "pattCore"
      ? "PattCore"
      : snapshot?.coreType === "leaf"
        ? "Leaf"
        : snapshot?.coreType === "mihomo"
          ? "Mihomo"
          : snapshot?.coreType === "concord"
            ? "Concord"
            : "Xray";
  const canInspect = isConnected && supported && !feedInterrupted;
  const showActions = canInspect && (!!snapshot || !!readError);

  const actions = (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={!snapshot}
        onClick={() => setPaused((p) => !p)}
      >
        {paused ? (
          <>
            <Play className="size-3.5" aria-hidden="true" />
            Resume
          </>
        ) : (
          <>
            <Pause className="size-3.5" aria-hidden="true" />
            Pause
          </>
        )}
      </Button>
      <Button
        type="button"
        variant="outline"
        size="sm"
        onClick={() => void fetchSnapshot()}
        disabled={loading}
      >
        <RefreshCw className={loading ? "size-3.5 animate-spin" : "size-3.5"} aria-hidden="true" />
        Refresh
      </Button>
      <AlertDialog>
        <AlertDialogTrigger asChild>
          <Button
            type="button"
            variant="destructive"
            size="sm"
            disabled={feedInterrupted || !snapshot?.connections.length}
          >
            <Trash2 className="size-3.5" aria-hidden="true" />
            Close all
          </Button>
        </AlertDialogTrigger>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Close all active connections?</AlertDialogTitle>
            <AlertDialogDescription>
              This immediately terminates every open socket on {activeSetup?.name ?? "this setup"}.
              Applications will reconnect as needed.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction onClick={() => void handleCloseAll()}>Close all</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <PageHeader
        title="Connections"
        description="Monitor traffic and inspect active connections by setup."
        actionsClassName="max-lg:contents"
        actions={
          <>
            <SetupPicker
              setups={setups}
              value={setupId}
              onValueChange={setSetupId}
              className="w-[min(38vw,11rem)] min-w-0 sm:w-40"
            />
            {showActions && (
              <div className="flex w-full flex-wrap items-center gap-2 lg:w-auto max-[365px]:[&_button]:px-2 max-[365px]:[&_button_svg]:hidden">
                {actions}
              </div>
            )}
          </>
        }
      />

      <PageBody>
        <div className="@container mx-auto flex w-full max-w-7xl flex-col gap-5 px-4 py-4 sm:px-6 sm:py-5">
          {snapshot?.supported && (
            <div className="grid grid-cols-2 gap-3 @2xl:grid-cols-4">
              <Metric
                label="Active flows"
                value={snapshot.connections.length.toLocaleString()}
                icon={Activity}
                tone="text-muted-foreground"
              />
              <Metric
                label="Downloaded"
                value={formatBytes(snapshot.downloadTotal)}
                icon={ArrowDown}
                tone="text-download"
              />
              <Metric
                label="Uploaded"
                value={formatBytes(snapshot.uploadTotal)}
                icon={ArrowUp}
                tone="text-upload"
              />
              <Metric
                label="Core memory"
                value={snapshot.memory == null ? "—" : formatBytes(snapshot.memory)}
                icon={Cpu}
                tone="text-muted-foreground"
              />
            </div>
          )}
          {!supported && activeSetup?.default && <DefaultTraffic />}

          {readError && (
            <p
              role="status"
              className="break-words rounded-lg bg-warning-soft px-4 py-3 text-sm text-warning"
            >
              Could not refresh connections. {readError}
            </p>
          )}
          {!canInspect ? (
            <Card className="py-0">
              <Empty className="gap-5 px-6 py-10 @lg:py-14">
                <EmptyHeader className="max-w-md">
                  <EmptyMedia variant="icon">
                    <Activity aria-hidden="true" />
                  </EmptyMedia>
                  <EmptyTitle className="text-base font-semibold">
                    {feedInterrupted
                      ? "Waiting for live updates"
                      : !isConnected
                        ? "Setup is disconnected"
                        : `Connection details are unavailable on ${coreLabel}`}
                  </EmptyTitle>
                  <EmptyDescription className="leading-relaxed">
                    {feedInterrupted
                      ? "The list will refresh when the service reconnects."
                      : !isConnected
                        ? "Connect this setup to inspect its traffic."
                        : "To view individual connections, inspect routing rules or close sockets, choose sing-box in Settings and reconnect."}
                  </EmptyDescription>
                </EmptyHeader>
                {!feedInterrupted && (
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => setActiveTab(!isConnected ? "home" : "settings")}
                  >
                    {isConnected && <Settings2 />}
                    {isConnected ? "Open settings" : "Go to Home"}
                  </Button>
                )}
              </Empty>
            </Card>
          ) : !snapshot ? (
            !readError && (
              <p role="status" className="py-6 text-center text-sm text-muted-foreground">
                Loading connections…
              </p>
            )
          ) : (
            <Tabs
              value={viewTab}
              onValueChange={(v) => setViewTab(v as "live" | "breakdown")}
              className="min-w-0 gap-4"
            >
              <div className="flex min-w-0 flex-wrap items-center justify-between gap-3">
                <TabsList>
                  <TabsTrigger value="live">
                    Live ({viewTab === "live" ? filteredConnections.length : snapshot.connections.length})
                  </TabsTrigger>
                  <TabsTrigger value="breakdown">Breakdown</TabsTrigger>
                </TabsList>

                {viewTab === "live" && (
                  <div className="flex w-full min-w-0 items-center gap-2 @2xl:w-auto">
                    <div className="relative min-w-0 flex-1 @2xl:w-60">
                      <Search
                        className="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-muted-foreground"
                        aria-hidden="true"
                      />
                      <Input
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        aria-label="Filter connections"
                        placeholder="Filter connections"
                        className="pl-9 text-sm"
                      />
                    </div>
                    <SelectField
                      value={sortBy}
                      onValueChange={(v) => setSortBy(v as ConnectionSort)}
                      ariaLabel="Sort connections"
                      options={[
                        { value: "newest", label: "Newest" },
                        { value: "download", label: "Most downloaded" },
                        { value: "upload", label: "Most uploaded" },
                        { value: "host", label: "Host A–Z" },
                      ]}
                      className="w-28 shrink-0 text-xs @md:w-40 @md:text-sm"
                    />
                  </div>
                )}
              </div>
              <TabsContent value="live" className="min-w-0">
                <ConnectionTable
                  connections={filteredConnections}
                  filtered={!!search.trim()}
                  onClose={handleCloseOne}
                />
              </TabsContent>
              <TabsContent value="breakdown" className="min-w-0">
                <div className="grid items-start gap-4 @4xl:grid-cols-2">
                  <TrafficBreakdown title="Top hosts" label="Host" rows={hostBreakdown.slice(0, 30)} />
                  <TrafficBreakdown title="By outbound chain" label="Chain" rows={chainBreakdown} />
                </div>
              </TabsContent>
            </Tabs>
          )}
        </div>
      </PageBody>
    </div>
  );
}
