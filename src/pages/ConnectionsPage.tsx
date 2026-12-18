import { useCallback, useEffect, useMemo, useRef, useState } from "react"
import {
  Activity,
  ArrowDown,
  ArrowUp,
  Pause,
  Play,
  RefreshCw,
  Search,
  Trash2,
  X,
} from "lucide-react"
import { PageBody, PageHeader } from "@/components/PageHeader"
import { SetupPicker } from "@/components/SetupPicker"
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
} from "@/components/ui/alert-dialog"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { Input } from "@/components/ui/input"
import { SelectField } from "@/components/SelectField"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { formatBytes } from "@/lib/format"
import { visiblePoll } from "@/lib/visiblePoll"
import { loadUiState, saveUiState } from "@/lib/uiState"
import { useLumina } from "@/store/useLuminaStore"
import type { ActiveConnection, ActiveConnectionsSnapshot } from "@/types/lumina"

type ConnectionSort = "newest" | "download" | "upload" | "host"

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

export function ConnectionsPage() {
  const { setups, defaultSetup, settings, showToast, feedInterrupted,
    getConnections, closeConnection, closeAllConnections } = useLumina();
  const [setupId, setSetupId] = useState<string | null>(() =>
    loadUiState("connections.setup")
  );
  const activeSetup = setups.find((s) => s.id === setupId) ?? null;
  const isConnected = activeSetup?.status === "connected";
  const [lastSnapshot, setSnapshot] = useState<ActiveConnectionsSnapshot | null>(null);
  const snapshot = isConnected && lastSnapshot?.setupId === setupId ? lastSnapshot : null;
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
      if (seq === requestSeqRef.current)
        setReadError(err instanceof Error ? err.message : String(err));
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
  useEffect(() => {
    if (!setupId || !isConnected || !supported || feedInterrupted) return;
    if (paused) {
      if (!snapshot) void fetchSnapshot();
      return;
    }
    const poll = visiblePoll(fetchSnapshot, () => settings.lowPowerMode ? 4000 : 1500);
    return poll.stop;
  }, [setupId, isConnected, supported, paused, feedInterrupted, fetchSnapshot, settings.lowPowerMode]);

  const handleCloseOne = async (conn: ActiveConnection) => {
    if (!setupId) return;
    try {
      await closeConnection(conn.id, setupId);
      setSnapshot((prev) =>
        prev?.setupId === setupId
          ? {
              ...prev,
              connections: prev.connections.filter((c) => c.id !== conn.id),
            }
          : prev
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    }
  };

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
    const list = snapshot?.connections ?? [];
    const q = search.trim().toLowerCase();
    const filtered = q
      ? list.filter((c) => {
          const haystack = [
            c.host,
            c.destinationIp,
            c.destinationPort,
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
  }, [snapshot?.connections, search, sortBy]);

  const hostBreakdown = useMemo(() => {
    const map = new Map<
      string,
      { key: string; count: number; download: number; upload: number }
    >();
    for (const c of snapshot?.connections ?? []) {
      const key = c.host || c.destinationIp || "unknown";
      const cur = map.get(key) ?? { key, count: 0, download: 0, upload: 0 };
      cur.count += 1;
      cur.download += c.download;
      cur.upload += c.upload;
      map.set(key, cur);
    }
    return [...map.values()].sort(
      (a, b) => b.download + b.upload - (a.download + a.upload)
    );
  }, [snapshot?.connections]);

  const chainBreakdown = useMemo(() => {
    const map = new Map<
      string,
      { key: string; count: number; download: number; upload: number }
    >();
    for (const c of snapshot?.connections ?? []) {
      const key = c.chains.length > 0 ? c.chains.join(" -> ") : "direct";
      const cur = map.get(key) ?? { key, count: 0, download: 0, upload: 0 };
      cur.count += 1;
      cur.download += c.download;
      cur.upload += c.upload;
      map.set(key, cur);
    }
    return [...map.values()].sort(
      (a, b) => b.download + b.upload - (a.download + a.upload)
    );
  }, [snapshot?.connections]);

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <PageHeader
        title="Connections"
        description="Inspect live flows, matched rules, and per-host traffic."
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <SetupPicker
              setups={setups}
              value={setupId}
              onValueChange={setSetupId}
            />
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={!isConnected || !supported || feedInterrupted}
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
              disabled={loading || !isConnected || !supported || feedInterrupted}
            >
              <RefreshCw
                className={loading ? "size-3.5 animate-spin" : "size-3.5"}
                aria-hidden="true"
              />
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
                    This immediately terminates every open socket on{" "}
                    {activeSetup?.name ?? "this setup"}. Applications will reconnect as needed.
                  </AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                  <AlertDialogCancel>Cancel</AlertDialogCancel>
                  <AlertDialogAction onClick={() => void handleCloseAll()}>
                    Close all
                  </AlertDialogAction>
                </AlertDialogFooter>
              </AlertDialogContent>
            </AlertDialog>
          </div>
        }
      />

      <PageBody>
        <div className="flex flex-col gap-5">
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <Card className="gap-0 py-0">
              <CardContent className="p-4">
                <div className="text-[11px] font-medium text-muted-foreground">
                  Active flows
                </div>
                <div className="mt-1 font-mono text-xl font-semibold tabular-nums">
                  {snapshot?.connections.length ?? 0}
                </div>
              </CardContent>
            </Card>
            <Card className="gap-0 py-0">
              <CardContent className="p-4">
                <div className="flex items-center gap-1 text-[11px] font-medium text-muted-foreground">
                  <ArrowDown className="size-3 text-success" aria-hidden="true" />
                  Download total
                </div>
                <div className="mt-1 font-mono text-xl font-semibold tabular-nums">
                  {formatBytes(snapshot?.downloadTotal ?? 0)}
                </div>
              </CardContent>
            </Card>
            <Card className="gap-0 py-0">
              <CardContent className="p-4">
                <div className="flex items-center gap-1 text-[11px] font-medium text-muted-foreground">
                  <ArrowUp className="size-3" aria-hidden="true" />
                  Upload total
                </div>
                <div className="mt-1 font-mono text-xl font-semibold tabular-nums">
                  {formatBytes(snapshot?.uploadTotal ?? 0)}
                </div>
              </CardContent>
            </Card>
            <Card className="gap-0 py-0">
              <CardContent className="p-4">
                <div className="text-[11px] font-medium text-muted-foreground">
                  Core memory
                </div>
                <div className="mt-1 font-mono text-xl font-semibold tabular-nums">
                  {snapshot?.memory != null ? formatBytes(snapshot.memory) : "-"}
                </div>
              </CardContent>
            </Card>
          </div>

          {readError && <p role="status" className="break-words text-xs text-warning">
            Could not refresh connections. {readError}
          </p>}
          {snapshot && !snapshot.supported ? (
            <Card className="gap-0 py-0">
              <CardContent className="p-6">
                <Empty>
                  <EmptyHeader>
                    <EmptyMedia variant="icon">
                      <Activity aria-hidden="true" />
                    </EmptyMedia>
                    <EmptyTitle>Not supported on {snapshot.coreType}</EmptyTitle>
                    <EmptyDescription>
                      Live socket inspection uses sing-box&apos;s Clash API. Switch to
                      sing-box in Settings to inspect and close individual connections.
                    </EmptyDescription>
                  </EmptyHeader>
                </Empty>
              </CardContent>
            </Card>
          ) : !isConnected ? (
            <Card className="gap-0 py-0">
              <CardContent className="p-6">
                <Empty>
                  <EmptyHeader>
                    <EmptyMedia variant="icon">
                      <Activity aria-hidden="true" />
                    </EmptyMedia>
                    <EmptyTitle>Setup is disconnected</EmptyTitle>
                    <EmptyDescription>
                      Connect {activeSetup?.name ?? "this setup"} to stream active
                      connections and traffic breakdown.
                    </EmptyDescription>
                  </EmptyHeader>
                </Empty>
              </CardContent>
            </Card>
          ) : (
            <Tabs
              value={viewTab}
              onValueChange={(v) => setViewTab(v as "live" | "breakdown")}
            >
              <div className="flex flex-wrap items-center justify-between gap-3">
                <TabsList>
                  <TabsTrigger value="live">
                    Live ({filteredConnections.length})
                  </TabsTrigger>
                  <TabsTrigger value="breakdown">
                    Breakdown ({hostBreakdown.length})
                  </TabsTrigger>
                </TabsList>

                {viewTab === "live" && (
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="relative w-[220px]">
                      <Search
                        className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                        aria-hidden="true"
                      />
                      <Input
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder="Filter host, rule, chain..."
                        className="h-8 pl-8 text-[12px]"
                      />
                    </div>
                    <SelectField
                      value={sortBy}
                      onValueChange={(v) => setSortBy(v as ConnectionSort)}
                      options={[
                        { value: "newest", label: "Newest" },
                        { value: "download", label: "Most downloaded" },
                        { value: "upload", label: "Most uploaded" },
                        { value: "host", label: "Host A-Z" },
                      ]}
                      className="h-8 w-[160px] text-[12px]"
                    />
                  </div>
                )}
              </div>

              <TabsContent value="live" className="mt-3">
                <Card className="gap-0 overflow-hidden py-0">
                  <Table>
                    <TableHeader>
                      <TableRow>
                        <TableHead>Destination</TableHead>
                        <TableHead>Net</TableHead>
                        <TableHead>Rule</TableHead>
                        <TableHead>Chain</TableHead>
                        <TableHead className="text-right">Down</TableHead>
                        <TableHead className="text-right">Up</TableHead>
                        <TableHead className="text-right">Age</TableHead>
                        <TableHead className="w-10" />
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {filteredConnections.length === 0 ? (
                        <TableRow>
                          <TableCell
                            colSpan={8}
                            className="py-10 text-center text-[13px] text-muted-foreground"
                          >
                            No matching active connections.
                          </TableCell>
                        </TableRow>
                      ) : (
                        filteredConnections.map((conn) => {
                          const proc = processBaseName(conn.processPath);
                          return (
                            <TableRow key={conn.id}>
                              <TableCell className="max-w-[260px]">
                                <div className="truncate font-mono text-[12px]">
                                  {conn.host || conn.destinationIp}
                                  {conn.destinationPort ? `:${conn.destinationPort}` : ""}
                                </div>
                                {proc && (
                                  <div className="truncate text-[11px] text-muted-foreground">
                                    {proc}
                                  </div>
                                )}
                              </TableCell>
                              <TableCell>
                                <Badge variant="secondary" className="font-mono text-[10px]">
                                  {conn.network.toUpperCase()}
                                </Badge>
                              </TableCell>
                              <TableCell className="max-w-[180px] truncate text-[12px] text-muted-foreground">
                                {conn.rule}
                                {conn.rulePayload ? ` (${conn.rulePayload})` : ""}
                              </TableCell>
                              <TableCell className="max-w-[200px]">
                                <div className="flex flex-wrap gap-1">
                                  {conn.chains.map((ch, idx) => (
                                    <Badge
                                      key={`${conn.id}-${idx}`}
                                      variant="outline"
                                      className="max-w-[160px] truncate text-[10px]"
                                    >
                                      {ch}
                                    </Badge>
                                  ))}
                                </div>
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {formatBytes(conn.download)}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {formatBytes(conn.upload)}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[11px] tabular-nums text-muted-foreground">
                                {formatAge(conn.start)}
                              </TableCell>
                              <TableCell>
                                <Button
                                  type="button"
                                  variant="ghost"
                                  size="icon-sm"
                                  aria-label={`Close connection to ${conn.host || conn.destinationIp}`}
                                  disabled={feedInterrupted}
                                  onClick={() => void handleCloseOne(conn)}
                                  className="text-muted-foreground hover:text-danger"
                                >
                                  <X className="size-3.5" aria-hidden="true" />
                                </Button>
                              </TableCell>
                            </TableRow>
                          );
                        })
                      )}
                    </TableBody>
                  </Table>
                </Card>
              </TabsContent>

              <TabsContent value="breakdown" className="mt-3">
                <div className="grid gap-4 lg:grid-cols-2">
                  <Card className="gap-0 overflow-hidden py-0">
                    <div className="border-b border-hairline px-4 py-3 text-[13px] font-medium">
                      Top hosts
                    </div>
                    <Table>
                      <TableHeader>
                        <TableRow>
                          <TableHead>Host</TableHead>
                          <TableHead className="text-right">Flows</TableHead>
                          <TableHead className="text-right">Down</TableHead>
                          <TableHead className="text-right">Up</TableHead>
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {hostBreakdown.length === 0 ? (
                          <TableRow>
                            <TableCell
                              colSpan={4}
                              className="py-8 text-center text-[12px] text-muted-foreground"
                            >
                              No active traffic yet.
                            </TableCell>
                          </TableRow>
                        ) : (
                          hostBreakdown.slice(0, 30).map((row) => (
                            <TableRow key={row.key}>
                              <TableCell className="max-w-[200px] truncate font-mono text-[12px]">
                                {row.key}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {row.count}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {formatBytes(row.download)}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {formatBytes(row.upload)}
                              </TableCell>
                            </TableRow>
                          ))
                        )}
                      </TableBody>
                    </Table>
                  </Card>

                  <Card className="gap-0 overflow-hidden py-0">
                    <div className="border-b border-hairline px-4 py-3 text-[13px] font-medium">
                      By outbound chain
                    </div>
                    <Table>
                      <TableHeader>
                        <TableRow>
                          <TableHead>Chain</TableHead>
                          <TableHead className="text-right">Flows</TableHead>
                          <TableHead className="text-right">Down</TableHead>
                          <TableHead className="text-right">Up</TableHead>
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {chainBreakdown.length === 0 ? (
                          <TableRow>
                            <TableCell
                              colSpan={4}
                              className="py-8 text-center text-[12px] text-muted-foreground"
                            >
                              No active traffic yet.
                            </TableCell>
                          </TableRow>
                        ) : (
                          chainBreakdown.map((row) => (
                            <TableRow key={row.key}>
                              <TableCell className="max-w-[200px] truncate text-[12px]">
                                {row.key}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {row.count}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {formatBytes(row.download)}
                              </TableCell>
                              <TableCell className="text-right font-mono text-[12px] tabular-nums">
                                {formatBytes(row.upload)}
                              </TableCell>
                            </TableRow>
                          ))
                        )}
                      </TableBody>
                    </Table>
                  </Card>
                </div>
              </TabsContent>
            </Tabs>
          )}
        </div>
      </PageBody>
    </div>
  );
}
