import { useEffect, useState } from "react";
import {
  Activity,
  Copy,
  FileCode2,
  Gauge,
  Play,
  Plus,
  RefreshCw,
  Shield,
  Square,
  Trash2,
  Unlink,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { api } from "@/lib/tauri";
import { useSpeedTestProgress } from "@/store/liveStore";

function CommittedNumberInput({
  value,
  min,
  max,
  fallback,
  onCommit,
  className,
}: {
  value: number;
  min: number;
  max: number;
  fallback: number;
  onCommit: (next: number) => void;
  className?: string;
}) {
  const [text, setText] = useState(String(value));
  useEffect(() => {
    setText(String(value));
  }, [value]);

  const commit = () => {
    const parsed = Number(text.trim());
    const clamped =
      text.trim() === "" || !Number.isFinite(parsed)
        ? fallback
        : Math.max(min, Math.min(max, Math.round(parsed)));
    setText(String(clamped));
    if (clamped !== value) {
      onCommit(clamped);
    }
  };

  return (
    <Input
      type="number"
      min={min}
      max={max}
      className={className}
      value={text}
      onChange={(e) => setText(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.currentTarget.blur();
        }
      }}
    />
  );
}
import { useLumina } from "@/store/useLuminaStore";
import type {
  BalancerStrategy,
  GraphBranch,
  GraphNodeData,
  GraphRouteRule,
  GroupAutoPolicy,
  GroupKind,
  GroupPick,
  RegionPreset,
  RuleMatchType,
  SpeedTestDirection,
  SpeedTestProgress,
  SubscriptionSelectionMode,
} from "@/types/lumina";
import type { CanvasFlowEdge, CanvasFlowNode } from "./layout";

interface SocketDoc {
  id: string;
  label: string;
  kind: "traffic" | "member";
  description: string;
}

function getNodeSockets(data: GraphNodeData): {
  inputs: SocketDoc[];
  outputs: SocketDoc[];
} {
  switch (data.kind) {
    case "setup":
      return {
        inputs: [],
        outputs: [
          {
            id: "out",
            label: "Traffic out",
            kind: "traffic",
            description:
              "Sends local SOCKS5/HTTP (or TUN) traffic into a Router or Exit hop.",
          },
        ],
      };
    case "group":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Receives incoming traffic from an Input, Router, or previous hop.",
          },
          {
            id: "members",
            label: "Members",
            kind: "member",
            description:
              "Accepts Profile, Single config, WARP, or child Group pools to balance between.",
          },
        ],
        outputs: [
          {
            id: "next",
            label: "Chain",
            kind: "traffic",
            description:
              "Forwards traffic from this group through another downstream hop.",
          },
          {
            id: "pool",
            label: "Pool",
            kind: "member",
            description:
              "Exposes this group as a nested member inside a parent Group.",
          },
        ],
      };
    case "subscription":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Routes traffic directly through this profile's Auto or Active server.",
          },
        ],
        outputs: [
          {
            id: "next",
            label: "Chain",
            kind: "traffic",
            description:
              "Chains traffic from this profile into a downstream hop.",
          },
          {
            id: "pool",
            label: "Pool",
            kind: "member",
            description:
              "Feeds all servers in this subscription into a Group's Members socket.",
          },
        ],
      };
    case "server":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Routes traffic directly through this single proxy server.",
          },
        ],
        outputs: [
          {
            id: "next",
            label: "Chain",
            kind: "traffic",
            description:
              "Chains traffic from this server into another downstream hop.",
          },
          {
            id: "pool",
            label: "Pool",
            kind: "member",
            description:
              "Adds this single server as a member of a Group.",
          },
        ],
      };
    case "warp":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Tunnels traffic through Cloudflare WARP (either as first hop or exit hop).",
          },
        ],
        outputs: [
          {
            id: "next",
            label: "Chain",
            kind: "traffic",
            description:
              "Forwards WARP-tunneled traffic into another downstream hop.",
          },
          {
            id: "pool",
            label: "Pool",
            kind: "member",
            description:
              "Provides this WARP tunnel as a member inside a Group.",
          },
        ],
      };
    case "router":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Receives traffic from an Input endpoint and evaluates region & custom rules.",
          },
        ],
        outputs: [
          {
            id: "default",
            label: "Default",
            kind: "traffic",
            description:
              "Fallback path for all traffic not matched by Direct, Block, or split branches.",
          },
          {
            id: "direct",
            label: "Direct",
            kind: "member",
            description:
              "Path for LAN bypass, region preset, and rules targeting Direct (defaults to direct).",
          },
          ...(data.branches ?? []).map((b) => ({
            id: `branch:${b.id}`,
            label: b.label,
            kind: "traffic" as const,
            description: `Custom split branch for rules targeting "${b.label}".`,
          })),
        ],
      };
    case "balancer":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Receives traffic from one or more upstream blocks and distributes it across Outputs.",
          },
        ],
        outputs: [
          {
            id: "out",
            label: "Outputs",
            kind: "traffic",
            description:
              "Fan-out traffic socket: connect to multiple downstream Profiles, Groups, Servers, or WARP blocks.",
          },
        ],
      };
    case "frame":
      return { inputs: [], outputs: [] };
    case "block":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Receives traffic from a Router branch or Setup and drops or rejects it.",
          },
        ],
        outputs: [],
      };
    case "dns":
      return {
        inputs: [
          {
            id: "in",
            label: "In",
            kind: "traffic",
            description:
              "Receives traffic from a Setup and applies this DNS override before forwarding.",
          },
        ],
        outputs: [
          {
            id: "out",
            label: "Out",
            kind: "traffic",
            description: "Forwards traffic to a Router, Group, Balancer, or Server.",
          },
        ],
      };
  }
}

function getNodeDisplayName(n: CanvasFlowNode): string {
  const d = n.data as GraphNodeData;
  switch (d.kind) {
    case "setup":
      return d.label || n.id;
    case "group":
      return d.name || n.id;
    case "subscription":
      return n.id;
    case "server":
      return d.label || n.id;
    case "warp":
      return d.label || "Cloudflare WARP";
    case "router":
      return d.label || "Router";
    case "balancer":
      return d.label || "Balancer";
    case "frame":
      return d.label || "Frame";
    case "block":
      return d.label || "Block";
    case "dns":
      return d.label || "Custom DNS";
  }
}

interface NodeInspectorProps {
  node: CanvasFlowNode;
  nodes: CanvasFlowNode[];
  edges: CanvasFlowEdge[];
  onUpdateData: (nodeId: string, data: GraphNodeData) => void;
  onSelectNode: (nodeId: string) => void;
  onDisconnectEdge: (edgeId: string) => void;
  onDetachFrame: (nodeId: string) => void;
  onDuplicate: (nodeId: string) => void;
  onDelete: (nodeId: string) => void;
  onClose: () => void;
}

export function NodeInspector({
  node,
  nodes,
  edges,
  onUpdateData,
  onSelectNode,
  onDisconnectEdge,
  onDetachFrame,
  onDuplicate,
  onDelete,
  onClose,
}: NodeInspectorProps) {
  const { setups, profiles, groups } = useLumina();
  const d = node.data as GraphNodeData;

  const displayTitle = (() => {
    switch (d.kind) {
      case "setup":
        return d.label || setups.find((s) => s.id === d.setupId)?.name || "Input";
      case "group":
        return d.name || groups.find((g) => g.group.id === d.groupId)?.group.name || "Group";
      case "subscription":
        return profiles.find((p) => p.id === d.profileId)?.name || "Profile";
      case "server":
        return d.label || "Single config";
      case "warp":
        return d.label || "Cloudflare WARP";
      case "router":
        return d.label || "Routing split";
      case "balancer":
        return d.label || "Balancer";
      case "frame":
        return d.label || "Frame";
      case "block":
        return d.label || "Block";
      case "dns":
        return d.label || "Custom DNS";
    }
  })();

  return (
    <aside className="flex h-full w-[336px] shrink-0 flex-col overflow-hidden border-l border-hairline bg-card text-card-foreground">
      <div className="flex items-center justify-between border-b border-hairline px-4 py-3">
        <div className="min-w-0">
          <div className="text-[11px] font-medium text-muted-foreground">
            {d.kind === "setup"
              ? "Input endpoint"
              : d.kind === "subscription"
                ? "Profile"
                : d.kind === "server"
                  ? "Single config"
                  : d.kind.charAt(0).toUpperCase() + d.kind.slice(1)}
          </div>
          <div className="truncate font-heading text-[15px] font-medium">
            {displayTitle}
          </div>
        </div>
        <Button variant="ghost" size="icon-sm" onClick={onClose} aria-label="Close inspector">
          <X className="size-4" strokeWidth={1.5} />
        </Button>
      </div>

      <ScrollArea className="min-h-0 flex-1 overflow-x-hidden [&_[data-radix-scroll-area-viewport]>div]:!block [&_[data-radix-scroll-area-viewport]>div]:!w-full">
        <div className="min-w-0 w-full space-y-5 p-4">
          {d.kind === "setup" && (
            <SetupInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "group" && (
            <GroupInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "subscription" && (
            <SubscriptionInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "server" && (
            <ServerInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "warp" && (
            <WarpInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "router" && (
            <RouterInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "balancer" && (
            <BalancerInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "frame" && (
            <FrameInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "block" && (
            <BlockInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "dns" && (
            <DnsInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}

          <SocketsSection
            nodeId={node.id}
            data={d}
            nodes={nodes}
            edges={edges}
            onSelectNode={onSelectNode}
            onDisconnectEdge={onDisconnectEdge}
          />

          {node.parentId ? (
            <Button
              variant="outline"
              size="sm"
              className="w-full"
              onClick={() => onDetachFrame(node.id)}
            >
              <Unlink className="mr-1.5 size-3.5" />
              Detach from frame
            </Button>
          ) : null}
        </div>
      </ScrollArea>

      <div className="flex items-center gap-2 border-t border-hairline p-3">
        <Button
          variant="outline"
          size="sm"
          className="flex-1"
          onClick={() => onDuplicate(node.id)}
        >
          <Copy className="mr-1.5 size-3.5" />
          Duplicate
        </Button>
        <Button
          variant="destructive"
          size="sm"
          className="flex-1"
          onClick={() => onDelete(node.id)}
        >
          <Trash2 className="mr-1.5 size-3.5" />
          Delete
        </Button>
      </div>
    </aside>
  );
}

function SocketsSection({
  nodeId,
  data,
  nodes,
  edges,
  onSelectNode,
  onDisconnectEdge,
}: {
  nodeId: string;
  data: GraphNodeData;
  nodes: CanvasFlowNode[];
  edges: CanvasFlowEdge[];
  onSelectNode: (nodeId: string) => void;
  onDisconnectEdge: (edgeId: string) => void;
}) {
  const { inputs, outputs } = getNodeSockets(data);
  const nodeById = new Map(nodes.map((n) => [n.id, n]));

  if (data.kind === "frame") {
    return (
      <div className="space-y-2 border-t border-hairline pt-4">
        <div className="text-[12px] font-medium text-foreground">
          Inputs &amp; outputs
        </div>
        <p className="text-[11px] leading-relaxed text-muted-foreground">
          Visual container only — drag blocks inside to group them together
        </p>
      </div>
    );
  }

  const renderSocketList = (
    title: string,
    list: SocketDoc[],
    direction: "in" | "out",
    emptyText: string
  ) => (
    <div className="space-y-2">
      <div className="text-[11px] font-medium text-muted-foreground">
        {title}
      </div>
      {list.length === 0 ? (
        <div className="rounded-lg border border-hairline bg-field px-3 py-2 text-[11px] text-muted-foreground">
          {emptyText}
        </div>
      ) : (
        <div className="space-y-2">
          {list.map((sock) => {
            const wired = edges.filter((e) =>
              direction === "in"
                ? e.target === nodeId && (e.targetHandle || "in") === sock.id
                : e.source === nodeId && (e.sourceHandle || "out") === sock.id
            );

            return (
              <div
                key={`${direction}-${sock.id}`}
                className="space-y-2 rounded-lg border border-hairline bg-field p-3"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <span
                      className={`size-2 shrink-0 rounded-full ${
                        sock.kind === "traffic"
                          ? "bg-primary-strong"
                          : "bg-muted-foreground"
                      }`}
                    />
                    <span className="text-[12px] font-medium text-foreground">
                      {sock.label}
                    </span>
                  </div>
                  <span className="font-mono text-[11px] text-muted-foreground">
                    {sock.kind === "traffic" ? "Traffic" : "Member"}
                  </span>
                </div>
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {sock.description}
                </p>
                {wired.length > 0 ? (
                  <div className="flex flex-wrap gap-1 pt-0.5">
                    {wired.map((edge) => {
                      const peerId =
                        direction === "in" ? edge.source : edge.target;
                      const peerNode = nodeById.get(peerId);
                      const peerLabel = peerNode
                        ? getNodeDisplayName(peerNode)
                        : peerId;
                      return (
                        <span
                          key={edge.id}
                          className="inline-flex items-center gap-1 rounded-md border border-hairline bg-card px-2 py-0.5 text-[11px]"
                        >
                          <button
                            type="button"
                            onClick={() => onSelectNode(peerId)}
                            className="max-w-[140px] truncate font-medium text-foreground hover:text-primary-strong"
                            title={`Select ${peerLabel}`}
                          >
                            {direction === "in" ? "← " : "→ "}
                            {peerLabel}
                          </button>
                          <button
                            type="button"
                            onClick={() => onDisconnectEdge(edge.id)}
                            className="text-muted-foreground hover:text-danger"
                            aria-label={`Disconnect ${peerLabel}`}
                            title="Disconnect"
                          >
                            <X className="size-3" strokeWidth={1.5} />
                          </button>
                        </span>
                      );
                    })}
                  </div>
                ) : (
                  <div className="text-[11px] text-muted-foreground">
                    Not connected
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );

  return (
    <div className="space-y-3 border-t border-hairline pt-4">
      <div className="text-[12px] font-medium text-foreground">
        Inputs &amp; outputs
      </div>
      {renderSocketList(
        "Inputs",
        inputs,
        "in",
        "None — this block is an entry point"
      )}
      {renderSocketList("Outputs", outputs, "out", "No outputs")}
    </div>
  );
}

function SetupInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "setup" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const {
    setups,
    connectSetup,
    disconnectSetup,
    showToast,
  } = useLumina();
  const advancedSetups = setups.filter((s) => !s.default);
  const setup = advancedSetups.find((s) => s.id === data.setupId);
  const [exported, setExported] = useState<string | null>(null);

  const listenHost = data.listenHost ?? setup?.listenHost ?? "127.0.0.1";
  const mixedPort = data.mixedPort ?? setup?.mixedPort ?? 10808;
  const httpPort = data.httpPort ?? setup?.httpPort ?? 10809;

  const handleExport = async () => {
    if (!setup) return;
    try {
      const json = await api.exportSetupConfig(setup.id);
      setExported(json);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Input name</Label>
        <Input
          value={data.label ?? setup?.name ?? ""}
          placeholder="Default"
          onChange={(e) =>
            onChange({ ...data, label: e.target.value || null })
          }
        />
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center justify-between">
          <Label>Listen IP</Label>
          <div className="flex gap-1">
            <button
              type="button"
              onClick={() => onChange({ ...data, listenHost: "127.0.0.1" })}
              className="rounded border border-hairline px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground hover:bg-accent hover:text-foreground"
            >
              127.0.0.1
            </button>
            <button
              type="button"
              onClick={() => onChange({ ...data, listenHost: "0.0.0.0" })}
              className="rounded border border-hairline px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground hover:bg-accent hover:text-foreground"
            >
              0.0.0.0
            </button>
          </div>
        </div>
        <Input
          className="font-mono"
          value={listenHost}
          placeholder="127.0.0.1"
          onChange={(e) =>
            onChange({ ...data, listenHost: e.target.value })
          }
        />
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div className="space-y-1.5">
          <Label>SOCKS5 / Mixed port</Label>
          <Input
            type="number"
            min={1}
            max={65535}
            className="font-mono"
            value={mixedPort}
            onChange={(e) => {
              const v = Number(e.target.value);
              onChange({
                ...data,
                mixedPort: Number.isFinite(v) && v > 0 ? v : null,
              });
            }}
          />
        </div>
        <div className="space-y-1.5">
          <Label>HTTP port</Label>
          <Input
            type="number"
            min={1}
            max={65535}
            className="font-mono"
            value={httpPort}
            onChange={(e) => {
              const v = Number(e.target.value);
              onChange({
                ...data,
                httpPort: Number.isFinite(v) && v > 0 ? v : null,
              });
            }}
          />
        </div>
      </div>

      {setup ? (
        <div className="space-y-2 rounded-lg border border-hairline bg-muted/40 p-3 text-xs">
          <div className="flex gap-2">
            <Button
              size="sm"
              variant={setup.status === "connected" ? "destructive" : "default"}
              className="flex-1"
              onClick={() =>
                setup.status === "connected"
                  ? void disconnectSetup(setup.id)
                  : void connectSetup(setup.id)
              }
            >
              {setup.status === "connected" ? (
                <>
                  <Square className="mr-1.5 size-3 fill-current" />
                  Stop
                </>
              ) : (
                <>
                  <Play className="mr-1.5 size-3 fill-current" />
                  Start
                </>
              )}
            </Button>
            <Button size="sm" variant="outline" onClick={handleExport}>
              <FileCode2 className="mr-1.5 size-3.5" />
              Config
            </Button>
          </div>
        </div>
      ) : null}

      <Dialog open={exported !== null} onOpenChange={() => setExported(null)}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Compiled Core Config</DialogTitle>
          </DialogHeader>
          <pre className="max-h-[60vh] overflow-auto rounded-md border border-hairline bg-muted p-3 font-mono text-[11px]">
            {exported}
          </pre>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function SpeedProgressCard({
  progress,
  currentName,
  onCancel,
}: {
  progress: SpeedTestProgress;
  currentName?: string | null;
  onCancel: () => void;
}) {
  const pct =
    progress.total > 0
      ? Math.min(100, Math.round((progress.completed / progress.total) * 100))
      : 0;
  return (
    <div className="min-w-0 w-full space-y-2 overflow-hidden rounded-lg border border-hairline bg-muted/40 p-2.5 text-[11px]">
      <div className="flex min-w-0 items-center justify-between gap-2">
        <span className="min-w-0 flex-1 truncate font-medium text-foreground">
          {currentName ? `Testing ${currentName}` : "Starting speed test..."}
        </span>
        <span className="shrink-0 font-mono tabular-nums text-muted-foreground">
          {progress.completed}/{progress.total || "?"}
        </span>
      </div>
      <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
        <div
          className="h-full bg-primary-strong transition-all"
          style={{ width: `${pct}%` }}
        />
      </div>
      <div className="flex min-w-0 items-center justify-between gap-2">
        <span className="min-w-0 flex-1 truncate font-mono text-[10px] tabular-nums text-muted-foreground">
          {progress.downloadMbps != null || progress.uploadMbps != null
            ? [
                progress.downloadMbps != null
                  ? `↓${progress.downloadMbps.toFixed(1)} Mbps`
                  : null,
                progress.uploadMbps != null
                  ? `↑${progress.uploadMbps.toFixed(1)} Mbps`
                  : null,
              ]
                .filter(Boolean)
                .join(" · ")
            : progress.lastError
              ? progress.lastError
              : "Measuring throughput"}
        </span>
        <button
          type="button"
          onClick={onCancel}
          className="shrink-0 rounded border border-hairline px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
        >
          Cancel
        </button>
      </div>
    </div>
  );
}

function GroupInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "group" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const {
    groups,
    createGroup,
    updateGroup,
    saveGroupPolicy,
    runGroupPolicy,
    startGroupSpeedTest,
    cancelSpeedTest,
    selectGroupMember,
    showToast,
  } = useLumina();
  const speedTestProgress = useSpeedTestProgress();
  const gv = data.groupId
    ? groups.find((g) => g.group.id === data.groupId)
    : undefined;
  const [running, setRunning] = useState(false);
  const [speedRunning, setSpeedRunning] = useState(false);
  const [creatingGroup, setCreatingGroup] = useState(false);
  const [memberFilter, setMemberFilter] = useState("");

  const policy: GroupAutoPolicy | undefined = gv?.group.auto;

  const handleEnableManaged = async () => {
    setCreatingGroup(true);
    try {
      const created = await createGroup(
        data.name.trim() || "Group",
        data.groupKind,
        []
      );
      onChange({
        ...data,
        groupId: created.group.id,
        name: created.group.name,
        groupKind: created.group.kind,
        activeFingerprint: created.group.activeFingerprint ?? null,
      });
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setCreatingGroup(false);
    }
  };

  const handleKindChange = async (kind: GroupKind) => {
    onChange({ ...data, groupKind: kind });
    if (gv) {
      try {
        await updateGroup(gv.group.id, { kind });
      } catch (err) {
        showToast(String(err), "error");
      }
    }
  };

  const handlePolicyPatch = async (patch: Partial<GroupAutoPolicy>) => {
    if (!gv || !policy) return;
    try {
      await saveGroupPolicy(gv.group.id, { ...policy, ...patch });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handlePickChange = async (pick: GroupPick) => {
    if (!gv || !policy) return;
    let speedTestDirection = policy.speedTestDirection;
    if (pick === "speed" && speedTestDirection === "upload") {
      speedTestDirection = "both";
    } else if (pick === "uploadSpeed" && speedTestDirection === "download") {
      speedTestDirection = "upload";
    }
    try {
      if (
        (pick === "speed" || pick === "uploadSpeed") &&
        gv.group.kind === "fallback"
      ) {
        onChange({ ...data, groupKind: "urlTest" });
        await updateGroup(gv.group.id, { kind: "urlTest" });
      }
      await saveGroupPolicy(gv.group.id, {
        ...policy,
        pick,
        speedTestDirection,
      });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleRunTest = async (refresh: boolean) => {
    if (!gv) return;
    setRunning(true);
    try {
      await runGroupPolicy(gv.group.id, refresh);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setRunning(false);
    }
  };

  const handleRunSpeedTest = async () => {
    if (!gv || !policy) return;
    setSpeedRunning(true);
    try {
      await startGroupSpeedTest(
        gv.group.id,
        policy.speedTestDirection,
        policy.speedTestSizeMb,
        policy.speedTestLimit
      );
      showToast("Group speed test started", "info");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setSpeedRunning(false);
    }
  };

  const filteredServers = (gv?.servers ?? []).filter((s) => {
    const q = memberFilter.trim().toLowerCase();
    if (!q) return true;
    return (
      s.name.toLowerCase().includes(q) ||
      s.protocol.toLowerCase().includes(q) ||
      (s.countryCode ?? "").toLowerCase().includes(q)
    );
  });

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Group name</Label>
        <Input
          value={data.name}
          onChange={(e) => onChange({ ...data, name: e.target.value })}
          onBlur={() => {
            if (gv && data.name.trim() && data.name !== gv.group.name) {
              void updateGroup(gv.group.id, { name: data.name.trim() });
            }
          }}
        />
      </div>

      <div className="space-y-1.5">
        <Label>Selection mode</Label>
        <Select
          value={gv?.group.kind ?? data.groupKind}
          onValueChange={(v) => void handleKindChange(v as GroupKind)}
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="urlTest">Auto best (URL-test)</SelectItem>
            <SelectItem value="fallback">Fallback</SelectItem>
            <SelectItem value="select">Manual select</SelectItem>
          </SelectContent>
        </Select>
      </div>

      {gv && policy ? (
        <>
          <div className="space-y-1.5">
            <Label>Rank / Pick by</Label>
            <Select
              value={policy.pick}
              onValueChange={(v) => void handlePickChange(v as GroupPick)}
            >
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="latency">Lowest latency (ping)</SelectItem>
                <SelectItem value="speed">Highest download speed</SelectItem>
                <SelectItem value="uploadSpeed">Highest upload speed</SelectItem>
              </SelectContent>
            </Select>
          </div>

          <div className="space-y-3 border-t border-hairline pt-3">
            <div className="flex items-center justify-between">
              <Label>Auto-management</Label>
              <Switch
                checked={policy.enabled}
                onCheckedChange={(enabled) =>
                  void handlePolicyPatch({ enabled })
                }
              />
            </div>

            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <Label className="text-[11px]">Test interval (m)</Label>
                <CommittedNumberInput
                  min={5}
                  max={1440}
                  fallback={60}
                  className="font-mono tabular-nums"
                  value={policy.testMinutes}
                  onCommit={(testMinutes) => void handlePolicyPatch({ testMinutes })}
                />
              </div>
              <div className="space-y-1">
                <Label className="text-[11px]">Sub refresh (h)</Label>
                <CommittedNumberInput
                  min={0}
                  max={168}
                  fallback={0}
                  className="font-mono tabular-nums"
                  value={policy.updateHours}
                  onCommit={(updateHours) => void handlePolicyPatch({ updateHours })}
                />
              </div>
              <div className="space-y-1">
                <Label className="text-[11px]">Max latency (ms)</Label>
                <CommittedNumberInput
                  min={0}
                  max={10000}
                  fallback={0}
                  className="font-mono tabular-nums"
                  value={policy.maxLatencyMs}
                  onCommit={(maxLatencyMs) => void handlePolicyPatch({ maxLatencyMs })}
                />
              </div>
              <div className="space-y-1">
                <Label className="text-[11px]">Max kept servers</Label>
                <CommittedNumberInput
                  min={0}
                  max={500}
                  fallback={0}
                  className="font-mono tabular-nums"
                  value={policy.maxMembers}
                  onCommit={(maxMembers) => void handlePolicyPatch({ maxMembers })}
                />
              </div>
              <div className="col-span-2 space-y-1">
                <Label className="text-[11px]">
                  Test sample limit (0 = all)
                </Label>
                <CommittedNumberInput
                  min={0}
                  max={1000}
                  fallback={0}
                  className="font-mono tabular-nums"
                  value={policy.testLimit}
                  onCommit={(testLimit) => void handlePolicyPatch({ testLimit })}
                />
              </div>
            </div>

            <div className="flex items-center justify-between">
              <Label className="text-xs text-muted-foreground">
                Randomize test order
              </Label>
              <Switch
                checked={policy.testRandom}
                onCheckedChange={(testRandom) =>
                  void handlePolicyPatch({ testRandom })
                }
              />
            </div>
          </div>

          <div className="space-y-3 border-t border-hairline pt-3">
            <div className="flex items-center justify-between">
              <Label>Scheduled speed tests</Label>
              <Switch
                checked={policy.speedTestEnabled}
                onCheckedChange={(speedTestEnabled) =>
                  void handlePolicyPatch({ speedTestEnabled })
                }
              />
            </div>

            <div className="space-y-1.5">
              <Label className="text-[11px]">Direction</Label>
              <Select
                value={policy.speedTestDirection}
                onValueChange={(v) =>
                  void handlePolicyPatch({
                    speedTestDirection: v as SpeedTestDirection,
                  })
                }
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="download">Download</SelectItem>
                  <SelectItem value="upload">Upload</SelectItem>
                  <SelectItem value="both">Both (download + upload)</SelectItem>
                </SelectContent>
              </Select>
            </div>

            <div className="grid grid-cols-3 gap-2">
              <div className="space-y-1">
                <Label className="text-[11px]">Interval (h)</Label>
                <CommittedNumberInput
                  min={1}
                  max={168}
                  fallback={6}
                  className="font-mono tabular-nums"
                  value={policy.speedTestIntervalHours}
                  onCommit={(speedTestIntervalHours) =>
                    void handlePolicyPatch({ speedTestIntervalHours })
                  }
                />
              </div>
              <div className="space-y-1">
                <Label className="text-[11px]">Size (MB)</Label>
                <CommittedNumberInput
                  min={1}
                  max={50}
                  fallback={5}
                  className="font-mono tabular-nums"
                  value={policy.speedTestSizeMb}
                  onCommit={(speedTestSizeMb) =>
                    void handlePolicyPatch({ speedTestSizeMb })
                  }
                />
              </div>
              <div className="space-y-1">
                <Label className="text-[11px]">Limit</Label>
                <CommittedNumberInput
                  min={0}
                  max={100}
                  fallback={0}
                  className="font-mono tabular-nums"
                  value={policy.speedTestLimit}
                  onCommit={(speedTestLimit) =>
                    void handlePolicyPatch({ speedTestLimit })
                  }
                />
              </div>
            </div>

            <div className="flex items-center justify-between">
              <Label className="text-xs text-muted-foreground">
                Randomize test order
              </Label>
              <Switch
                checked={policy.speedTestRandom}
                onCheckedChange={(speedTestRandom) =>
                  void handlePolicyPatch({ speedTestRandom })
                }
              />
            </div>
          </div>

          <div className="space-y-2 border-t border-hairline pt-3">
            {gv.group.lastSummary || gv.running ? (
              <div className="rounded-lg border border-hairline bg-muted/40 px-2.5 py-2 text-[11px] text-muted-foreground">
                {gv.running ? "Running health test..." : gv.group.lastSummary}
              </div>
            ) : null}

            {speedTestProgress?.running &&
            (speedTestProgress.groupId === gv.group.id ||
              speedTestProgress.profileId === gv.group.id) ? (
              <SpeedProgressCard
                progress={speedTestProgress}
                currentName={
                  gv.servers.find(
                    (s) => s.nodeId === speedTestProgress.currentNodeId
                  )?.name
                }
                onCancel={() => void cancelSpeedTest()}
              />
            ) : null}

            {(() => {
              const withDown = gv.servers.filter((s) => s.speedMbps != null);
              const withUp = gv.servers.filter((s) => s.uploadMbps != null);
              if (withDown.length === 0 && withUp.length === 0) return null;
              const topDown = [...withDown].sort(
                (a, b) => (b.speedMbps ?? 0) - (a.speedMbps ?? 0)
              )[0];
              const topUp = [...withUp].sort(
                (a, b) => (b.uploadMbps ?? 0) - (a.uploadMbps ?? 0)
              )[0];
              return (
                <div className="space-y-1 rounded-lg border border-hairline bg-muted/40 px-2.5 py-2 text-[11px]">
                  <div className="flex items-center justify-between text-muted-foreground">
                    <span>Speed results</span>
                    <span className="font-mono tabular-nums">
                      {Math.max(withDown.length, withUp.length)}/
                      {gv.servers.length} tested
                    </span>
                  </div>
                  {topDown ? (
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-foreground">
                        Top ↓ {topDown.name}
                      </span>
                      <span className="shrink-0 font-mono tabular-nums text-success">
                        {topDown.speedMbps?.toFixed(1)} Mbps
                      </span>
                    </div>
                  ) : null}
                  {topUp ? (
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-foreground">
                        Top ↑ {topUp.name}
                      </span>
                      <span className="shrink-0 font-mono tabular-nums text-success">
                        {topUp.uploadMbps?.toFixed(1)} Mbps
                      </span>
                    </div>
                  ) : null}
                </div>
              );
            })()}

            <div className="grid grid-cols-2 gap-2">
              <Button
                size="sm"
                variant="outline"
                disabled={running || gv.running}
                onClick={() => void handleRunTest(false)}
              >
                <Activity className="mr-1.5 size-3.5" strokeWidth={1.5} />
                Ping test
              </Button>
              <Button
                size="sm"
                variant="outline"
                disabled={running || gv.running}
                onClick={() => void handleRunTest(true)}
              >
                <RefreshCw
                  className={`mr-1.5 size-3.5 ${running || gv.running ? "animate-spin" : ""}`}
                  strokeWidth={1.5}
                />
                Refresh + ping
              </Button>
            </div>
            <Button
              size="sm"
              variant="outline"
              className="w-full"
              disabled={
                speedRunning ||
                Boolean(speedTestProgress?.running) ||
                gv.servers.length === 0
              }
              onClick={() => void handleRunSpeedTest()}
            >
              <Gauge className="mr-1.5 size-3.5" strokeWidth={1.5} />
              {speedTestProgress?.running
                ? "Speed test running..."
                : "Run speed test now"}
            </Button>
          </div>

          <div className="space-y-2 border-t border-hairline pt-3">
            <div className="flex items-center justify-between">
              <Label>Members ({gv.servers.length})</Label>
            </div>
            <Input
              placeholder="Filter members"
              value={memberFilter}
              onChange={(e) => setMemberFilter(e.target.value)}
            />
            <div className="max-h-56 space-y-1 overflow-y-auto rounded-md border border-hairline p-1.5">
              {filteredServers.map((s) => (
                <button
                  key={s.fingerprint}
                  type="button"
                  onClick={() => {
                    onChange({ ...data, activeFingerprint: s.fingerprint });
                    void selectGroupMember(gv.group.id, s.fingerprint);
                  }}
                  className={`flex w-full items-center justify-between gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors ${
                    s.active
                      ? "bg-primary-soft text-primary-soft-foreground"
                      : "hover:bg-accent"
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium">{s.name}</div>
                    <div className="flex items-center gap-1.5 font-mono text-[10px] text-muted-foreground">
                      <span>{s.protocol}</span>
                      {s.countryCode ? <span>· {s.countryCode}</span> : null}
                      {!s.inGroup ? <span>· filtered</span> : null}
                    </div>
                  </div>
                  <div className="shrink-0 text-right font-mono text-[10px] tabular-nums text-muted-foreground">
                    {s.latencyMs != null ? (
                      <div className="text-success">{s.latencyMs}ms</div>
                    ) : null}
                    {s.speedMbps != null || s.uploadMbps != null ? (
                      <div>
                        {s.speedMbps != null ? `↓${s.speedMbps.toFixed(1)}` : ""}
                        {s.speedMbps != null && s.uploadMbps != null ? " " : ""}
                        {s.uploadMbps != null
                          ? `↑${s.uploadMbps.toFixed(1)}`
                          : ""}
                      </div>
                    ) : null}
                  </div>
                </button>
              ))}
              {filteredServers.length === 0 ? (
                <div className="py-3 text-center text-xs text-muted-foreground">
                  {gv.servers.length === 0
                    ? "Wire Profiles or Servers into members"
                    : "No matching members"}
                </div>
              ) : null}
            </div>
          </div>
        </>
      ) : (
        <div className="space-y-2 rounded-lg border border-hairline bg-muted/40 p-3 text-xs">
          <p className="text-muted-foreground">
            Attach a managed group to unlock speed ranking, scheduled tests, and
            server filtering.
          </p>
          <Button
            size="sm"
            className="w-full"
            disabled={creatingGroup}
            onClick={() => void handleEnableManaged()}
          >
            {creatingGroup ? "Enabling..." : "Enable managed group"}
          </Button>
        </div>
      )}
    </div>
  );
}

function SubscriptionInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "subscription" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const {
    profiles,
    settings,
    pingingAll,
    updateProfileSubscription,
    updateProfileMeta,
    selectProxyNode,
    testAllLatencies,
    startSpeedTest,
    cancelSpeedTest,
    showToast,
  } = useLumina();
  const speedTestProgress = useSpeedTestProgress();
  const [filter, setFilter] = useState("");
  const [refreshing, setRefreshing] = useState(false);

  const profile = profiles.find((p) => p.id === data.profileId);
  const resolvedActiveId =
    data.activeNodeId ?? profile?.activeNodeId ?? profile?.nodes[0]?.id ?? "";
  const resolvedActiveNode = profile?.nodes.find(
    (n) => n.id === resolvedActiveId
  );
  const healthyCount =
    profile?.nodes.filter((n) => n.latencyMs != null && n.latencyMs > 0)
      .length ?? 0;

  const filteredNodes = (profile?.nodes ?? []).filter((n) => {
    const q = filter.trim().toLowerCase();
    if (!q) return true;
    return (
      n.name.toLowerCase().includes(q) ||
      n.server.toLowerCase().includes(q) ||
      n.protocol.toLowerCase().includes(q)
    );
  });

  const handleRefresh = async () => {
    if (!profile?.url || refreshing) return;
    setRefreshing(true);
    try {
      const autoSelect = data.selectionMode === "auto";
      const updated = await updateProfileSubscription(profile.id, autoSelect);
      if (autoSelect && updated.activeNodeId) {
        onChange({
          ...data,
          activeNodeId: updated.activeNodeId,
        });
      }
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setRefreshing(false);
    }
  };

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Profile</Label>
        <div className="flex items-center gap-1.5">
          <Select
            value={data.profileId}
            onValueChange={(val) => {
              const target = profiles.find((p) => p.id === val);
              onChange({
                ...data,
                profileId: val,
                activeNodeId:
                  target?.activeNodeId ?? target?.nodes[0]?.id ?? null,
              });
            }}
          >
            <SelectTrigger className="min-w-0 flex-1">
              <SelectValue placeholder="Choose profile" />
            </SelectTrigger>
            <SelectContent>
              {profiles.map((p) => (
                <SelectItem key={p.id} value={p.id}>
                  {p.name} ({p.nodes.length})
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {profile?.url ? (
            <Button
              type="button"
              size="icon-sm"
              variant="outline"
              disabled={refreshing}
              title="Refresh subscription"
              aria-label="Refresh subscription"
              onClick={() => void handleRefresh()}
            >
              <RefreshCw
                className={`size-3.5 ${refreshing ? "animate-spin" : ""}`}
                strokeWidth={1.5}
              />
            </Button>
          ) : null}
        </div>
      </div>

      {profile ? (
        <div className="space-y-1 rounded-lg border border-hairline bg-muted/40 px-3 py-2 text-[11px]">
          <div className="flex items-center justify-between text-muted-foreground">
            <span>{profile.nodes.length} servers</span>
            <span>{healthyCount} tested</span>
          </div>
          <div className="truncate font-medium text-foreground">
            Active: {resolvedActiveNode?.name ?? "None"}
          </div>
        </div>
      ) : null}

      <div className="space-y-1.5">
        <Label>When used as traffic hop</Label>
        <Select
          value={data.selectionMode}
          onValueChange={(val) =>
            onChange({
              ...data,
              selectionMode: val as SubscriptionSelectionMode,
            })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="auto">Auto (fastest URL-test)</SelectItem>
            <SelectItem value="active">Active server only</SelectItem>
          </SelectContent>
        </Select>
      </div>

      {profile?.url ? (
        <div className="space-y-1.5">
          <Label className="text-[11px]">
            Auto-update interval (h, 0 = off)
          </Label>
          <CommittedNumberInput
            min={0}
            max={168}
            fallback={0}
            className="font-mono tabular-nums"
            value={profile.autoUpdateHours}
            onCommit={(hours) => {
              void updateProfileMeta(
                profile.id,
                profile.name,
                profile.url ?? null,
                hours
              ).catch((err) => showToast(String(err), "error"));
            }}
          />
        </div>
      ) : null}

      {profile ? (
        <>
          <div className="grid grid-cols-2 gap-2">
            <Button
              size="sm"
              variant="outline"
              disabled={pingingAll || profile.nodes.length === 0}
              onClick={() => void testAllLatencies(profile.id)}
            >
              <Activity className="mr-1.5 size-3.5" strokeWidth={1.5} />
              {pingingAll ? "Pinging..." : "Ping all"}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={
                Boolean(speedTestProgress?.running) ||
                profile.nodes.length === 0
              }
              onClick={() =>
                void startSpeedTest(
                  profile.id,
                  [],
                  settings.speedTestDirection,
                  settings.speedTestSizeMb,
                  settings.speedTestLimit
                )
              }
            >
              <Gauge className="mr-1.5 size-3.5" strokeWidth={1.5} />
              {speedTestProgress?.running ? "Testing..." : "Speed test"}
            </Button>
          </div>

          {speedTestProgress?.running &&
          speedTestProgress.profileId === profile.id ? (
            <SpeedProgressCard
              progress={speedTestProgress}
              currentName={
                profile.nodes.find(
                  (n) => n.id === speedTestProgress.currentNodeId
                )?.name
              }
              onCancel={() => void cancelSpeedTest()}
            />
          ) : null}

          <div className="space-y-1.5 border-t border-hairline pt-3">
            <Label>Active server</Label>
            <Input
              placeholder="Filter servers"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
            />
            <div className="max-h-60 space-y-1 overflow-y-auto rounded-md border border-hairline p-1.5">
              {filteredNodes.map((n) => {
                const active = n.id === resolvedActiveId;
                return (
                  <button
                    key={n.id}
                    type="button"
                    onClick={() => {
                      onChange({
                        ...data,
                        activeNodeId: n.id,
                        selectionMode: "active",
                      });
                      void selectProxyNode(profile.id, n.id).catch((err) =>
                        showToast(String(err), "error")
                      );
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors ${
                      active
                        ? "bg-primary-soft text-primary-soft-foreground"
                        : "hover:bg-accent"
                    }`}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="truncate font-medium">{n.name}</div>
                      <div className="flex items-center gap-1.5 font-mono text-[10px] text-muted-foreground">
                        <span>{n.protocol}</span>
                        {n.countryCode ? <span>· {n.countryCode}</span> : null}
                      </div>
                    </div>
                    <div className="shrink-0 text-right font-mono text-[10px] tabular-nums text-muted-foreground">
                      {n.latencyMs != null ? (
                        <div className="text-success">{n.latencyMs}ms</div>
                      ) : null}
                      {n.speedMbps != null || n.uploadMbps != null ? (
                        <div>
                          {n.speedMbps != null
                            ? `↓${n.speedMbps.toFixed(1)}`
                            : ""}
                          {n.speedMbps != null && n.uploadMbps != null
                            ? " "
                            : ""}
                          {n.uploadMbps != null
                            ? `↑${n.uploadMbps.toFixed(1)}`
                            : ""}
                        </div>
                      ) : null}
                    </div>
                  </button>
                );
              })}
              {filteredNodes.length === 0 ? (
                <div className="py-3 text-center text-xs text-muted-foreground">
                  No matching servers
                </div>
              ) : null}
            </div>
          </div>
        </>
      ) : null}
    </div>
  );
}

function ServerInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "server" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const { profiles } = useLumina();
  const [filter, setFilter] = useState("");
  const profile = profiles.find((p) => p.id === data.profileId) ?? profiles[0];
  const nodes = (profile?.nodes ?? []).filter((n) =>
    n.name.toLowerCase().includes(filter.trim().toLowerCase())
  );

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Subscription</Label>
        <Select
          value={data.profileId}
          onValueChange={(val) => {
            const p = profiles.find((pr) => pr.id === val);
            const first = p?.nodes[0];
            onChange({
              ...data,
              profileId: val,
              fingerprint: first?.id ?? "",
              label: first?.name ?? null,
            });
          }}
        >
          <SelectTrigger>
            <SelectValue placeholder="Choose subscription" />
          </SelectTrigger>
          <SelectContent>
            {profiles.map((p) => (
              <SelectItem key={p.id} value={p.id}>
                {p.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>

      <div className="space-y-1.5">
        <Label>Server</Label>
        <Input
          placeholder="Filter servers"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <div className="max-h-56 space-y-1 overflow-y-auto rounded-md border border-hairline p-1.5">
          {nodes.map((n) => {
            const active =
              n.id === data.fingerprint || n.name === data.label;
            return (
              <button
                key={n.id}
                type="button"
                onClick={() =>
                  onChange({
                    ...data,
                    fingerprint: n.id,
                    label: n.name,
                  })
                }
                className={`flex w-full items-center justify-between rounded px-2 py-1.5 text-left text-xs transition-colors ${
                  active
                    ? "bg-primary-soft text-primary-soft-foreground"
                    : "hover:bg-accent"
                }`}
              >
                <span className="truncate">{n.name}</span>
                <span className="ml-2 shrink-0 font-mono text-[10px] text-muted-foreground">
                  {n.latencyMs != null ? `${n.latencyMs}ms` : n.protocol}
                </span>
              </button>
            );
          })}
          {nodes.length === 0 ? (
            <div className="py-3 text-center text-xs text-muted-foreground">
              No matching servers
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function WarpInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "warp" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const { settings, registerWarpAccount, showToast } = useLumina();
  const [busy, setBusy] = useState(false);

  const handleRegister = async () => {
    setBusy(true);
    try {
      await registerWarpAccount();
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      <div className="rounded-lg border border-hairline bg-muted/40 p-3 text-xs">
        {settings.warpConfig ? (
          <div className="space-y-1">
            <div className="font-medium text-success">WARP account ready</div>
            <div className="font-mono text-[11px] text-muted-foreground">
              {settings.warpConfig.addressV4}
            </div>
          </div>
        ) : (
          <div className="space-y-2">
            <div className="text-muted-foreground">
              No WARP credentials registered yet.
            </div>
            <Button
              size="sm"
              className="w-full"
              disabled={busy}
              onClick={handleRegister}
            >
              <Shield className="mr-1.5 size-3.5" />
              {busy ? "Registering..." : "Register free WARP account"}
            </Button>
          </div>
        )}
      </div>

      <div className="space-y-1.5">
        <Label>Block label</Label>
        <Input
          value={data.label ?? ""}
          placeholder="Cloudflare WARP"
          onChange={(e) =>
            onChange({ ...data, label: e.target.value || null })
          }
        />
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div className="space-y-1.5">
          <Label>Endpoint host</Label>
          <Input
            value={data.endpointHost ?? ""}
            placeholder={settings.warpConfig?.endpointHost ?? "162.159.192.1"}
            onChange={(e) =>
              onChange({ ...data, endpointHost: e.target.value || null })
            }
          />
        </div>
        <div className="space-y-1.5">
          <Label>Port</Label>
          <Input
            type="number"
            value={data.endpointPort ?? ""}
            placeholder={String(settings.warpConfig?.endpointPort ?? 2408)}
            onChange={(e) =>
              onChange({
                ...data,
                endpointPort: e.target.value ? Number(e.target.value) : null,
              })
            }
          />
        </div>
      </div>
    </div>
  );
}

function RouterInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "router" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const [branchLabel, setBranchLabel] = useState("");
  const [ruleValue, setRuleValue] = useState("");
  const [ruleMatchType, setRuleMatchType] =
    useState<RuleMatchType>("domainSuffix");
  const [ruleTarget, setRuleTarget] = useState("direct");

  const addBranch = () => {
    if (!branchLabel.trim()) return;
    const id = `b-${crypto.randomUUID().slice(0, 8)}`;
    const nextBranches: GraphBranch[] = [
      ...(data.branches ?? []),
      { id, label: branchLabel.trim() },
    ];
    onChange({ ...data, branches: nextBranches });
    setBranchLabel("");
  };

  const removeBranch = (id: string) => {
    onChange({
      ...data,
      branches: (data.branches ?? []).filter((b) => b.id !== id),
      rules: data.rules.map((r) =>
        r.target === id ? { ...r, target: "proxy" } : r
      ),
    });
  };

  const addRule = () => {
    if (!ruleValue.trim()) return;
    const rule: GraphRouteRule = {
      id: `r-${crypto.randomUUID().slice(0, 8)}`,
      enabled: true,
      matchType: ruleMatchType,
      value: ruleValue.trim(),
      target: ruleTarget,
    };
    onChange({ ...data, rules: [...data.rules, rule] });
    setRuleValue("");
  };

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Region preset</Label>
        <Select
          value={data.regionPreset}
          onValueChange={(v) =>
            onChange({ ...data, regionPreset: v as RegionPreset })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="bypassLan">Bypass LAN</SelectItem>
            <SelectItem value="iran">Iran</SelectItem>
            <SelectItem value="china">China</SelectItem>
            <SelectItem value="russia">Russia</SelectItem>
            <SelectItem value="global">Global</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div className="flex items-center justify-between">
        <Label>Bypass private LAN IPs</Label>
        <Switch
          checked={data.bypassLan}
          onCheckedChange={(bypassLan) => onChange({ ...data, bypassLan })}
        />
      </div>

      <div className="space-y-2 border-t border-hairline pt-3">
        <Label>Split output branches</Label>
        <div className="flex gap-1.5">
          <Input
            value={branchLabel}
            placeholder="e.g. AI / Streaming"
            onChange={(e) => setBranchLabel(e.target.value)}
          />
          <Button
            size="sm"
            variant="outline"
            aria-label="Add branch"
            onClick={addBranch}
          >
            <Plus className="size-3.5" />
          </Button>
        </div>
        {(data.branches ?? []).map((b) => (
          <div
            key={b.id}
            className="flex items-center justify-between rounded border border-hairline px-2 py-1 text-xs"
          >
            <span className="truncate">{b.label}</span>
            <Button
              size="icon"
              variant="ghost"
              aria-label={`Remove branch ${b.label}`}
              className="size-6"
              onClick={() => removeBranch(b.id)}
            >
              <X className="size-3" />
            </Button>
          </div>
        ))}
      </div>

      <div className="space-y-2 border-t border-hairline pt-3">
        <Label>Routing rules</Label>
        <div className="space-y-1.5">
          <div className="grid grid-cols-2 gap-1.5">
            <Select
              value={ruleMatchType}
              onValueChange={(v) => setRuleMatchType(v as RuleMatchType)}
            >
              <SelectTrigger className="h-8 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="domainSuffix">Domain suffix</SelectItem>
                <SelectItem value="domain">Domain</SelectItem>
                <SelectItem value="domainKeyword">Keyword</SelectItem>
                <SelectItem value="ipCidr">IP CIDR</SelectItem>
                <SelectItem value="port">Port</SelectItem>
              </SelectContent>
            </Select>
            <Select value={ruleTarget} onValueChange={setRuleTarget}>
              <SelectTrigger className="h-8 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="direct">Direct</SelectItem>
                <SelectItem value="block">Block</SelectItem>
                <SelectItem value="proxy">Default</SelectItem>
                {(data.branches ?? []).map((b) => (
                  <SelectItem key={b.id} value={b.id}>
                    {b.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="flex gap-1.5">
            <Input
              className="h-8 text-xs"
              placeholder="openai.com"
              value={ruleValue}
              onChange={(e) => setRuleValue(e.target.value)}
            />
            <Button size="sm" variant="outline" onClick={addRule}>
              Add
            </Button>
          </div>
        </div>

        <div className="space-y-1">
          {data.rules.map((r) => (
            <div
              key={r.id}
              className="flex items-center justify-between gap-2 rounded border border-hairline px-2 py-1 text-xs"
            >
              <div className="min-w-0 flex-1">
                <div className="truncate font-mono text-[11px]">{r.value}</div>
                <div className="text-[10px] text-muted-foreground">
                  {r.matchType} → {r.target}
                </div>
              </div>
              <Button
                size="icon"
                variant="ghost"
                aria-label={`Delete rule ${r.value}`}
                className="size-6 shrink-0"
                onClick={() =>
                  onChange({
                    ...data,
                    rules: data.rules.filter((item) => item.id !== r.id),
                  })
                }
              >
                <Trash2 className="size-3" />
              </Button>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function BalancerInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "balancer" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Balancer name</Label>
        <Input
          value={data.label ?? ""}
          placeholder="Balancer"
          onChange={(e) =>
            onChange({ ...data, label: e.target.value || null })
          }
        />
      </div>

      <div className="space-y-1.5">
        <Label>Distribution strategy</Label>
        <Select
          value={data.strategy}
          onValueChange={(v) =>
            onChange({ ...data, strategy: v as BalancerStrategy })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="roundRobin">Round-robin</SelectItem>
            <SelectItem value="fallback">Fallback (ordered)</SelectItem>
            <SelectItem value="leastPing">Lowest latency (Least ping)</SelectItem>
            <SelectItem value="leastLoad">Least load</SelectItem>
            <SelectItem value="random">Random</SelectItem>
          </SelectContent>
        </Select>
      </div>

      {data.strategy === "leastPing" || data.strategy === "leastLoad" ? (
        <div className="grid grid-cols-2 gap-2">
          <div className="space-y-1">
            <Label className="text-[11px]">Interval (s)</Label>
            <Input
              type="number"
              min={30}
              className="font-mono tabular-nums"
              value={data.intervalSecs ?? 180}
              onChange={(e) => {
                const v = Number(e.target.value);
                onChange({
                  ...data,
                  intervalSecs: Number.isFinite(v) && v >= 30 ? v : null,
                });
              }}
            />
          </div>
          <div className="space-y-1">
            <Label className="text-[11px]">Tolerance (ms)</Label>
            <Input
              type="number"
              min={0}
              className="font-mono tabular-nums"
              value={data.toleranceMs ?? 50}
              onChange={(e) => {
                const v = Number(e.target.value);
                onChange({
                  ...data,
                  toleranceMs: Number.isFinite(v) && v >= 0 ? v : null,
                });
              }}
            />
          </div>
        </div>
      ) : null}

      <p className="text-[11px] leading-relaxed text-muted-foreground">
        Wire this block&apos;s <span className="font-mono">Outputs</span>{" "}
        socket to multiple downstream blocks. Only Balancer outputs can fan out
        to multiple targets.
      </p>
    </div>
  );
}

function FrameInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "frame" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Frame title</Label>
        <Input
          value={data.label}
          onChange={(e) => onChange({ ...data, label: e.target.value })}
        />
      </div>
      <div className="space-y-1.5">
        <Label>Note</Label>
        <Textarea
          rows={3}
          value={data.note ?? ""}
          placeholder="Note"
          onChange={(e) =>
            onChange({ ...data, note: e.target.value || null })
          }
        />
      </div>
      <div className="space-y-1.5">
        <Label>Tone</Label>
        <Select
          value={data.tone ?? "default"}
          onValueChange={(v) =>
            onChange({ ...data, tone: v === "default" ? null : v })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="default">Neutral</SelectItem>
            <SelectItem value="primary">Accent</SelectItem>
            <SelectItem value="success">Success</SelectItem>
            <SelectItem value="warning">Warning</SelectItem>
          </SelectContent>
        </Select>
      </div>
      <div className="flex items-center justify-between rounded-lg border border-hairline bg-field px-3 py-2.5">
        <div>
          <div className="text-[12px] font-medium">Collapse frame</div>
          <div className="text-[11px] text-muted-foreground">
            Hide child blocks to simplify large topologies
          </div>
        </div>
        <Switch
          checked={Boolean(data.collapsed)}
          onCheckedChange={(checked) =>
            onChange({ ...data, collapsed: checked })
          }
        />
      </div>
    </div>
  );
}

function BlockInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "block" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Label</Label>
        <Input
          value={data.label ?? ""}
          placeholder="Ad / Sinkhole Block"
          onChange={(e) =>
            onChange({ ...data, label: e.target.value || null })
          }
        />
      </div>
      <div className="space-y-1.5">
        <Label>Response mode</Label>
        <Select
          value={data.response ?? "reject"}
          onValueChange={(v) =>
            onChange({ ...data, response: v as "drop" | "reject" })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="reject">Reject (reset / ICMP)</SelectItem>
            <SelectItem value="drop">Drop (silent)</SelectItem>
          </SelectContent>
        </Select>
      </div>
    </div>
  );
}

function DnsInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "dns" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Label</Label>
        <Input
          value={data.label ?? ""}
          placeholder="Custom DNS"
          onChange={(e) =>
            onChange({ ...data, label: e.target.value || null })
          }
        />
      </div>
      <div className="space-y-1.5">
        <Label>Remote DNS</Label>
        <Input
          className="font-mono text-[12px]"
          value={data.remoteDns ?? ""}
          placeholder="https://1.1.1.1/dns-query"
          onChange={(e) =>
            onChange({ ...data, remoteDns: e.target.value || null })
          }
        />
      </div>
      <div className="space-y-1.5">
        <Label>Direct DNS</Label>
        <Input
          className="font-mono text-[12px]"
          value={data.directDns ?? ""}
          placeholder="1.1.1.1"
          onChange={(e) =>
            onChange({ ...data, directDns: e.target.value || null })
          }
        />
      </div>
      <div className="flex items-center justify-between rounded-lg border border-hairline bg-field px-3 py-2.5">
        <div>
          <div className="text-[12px] font-medium">Fake-IP</div>
          <div className="text-[11px] text-muted-foreground">
            Return synthetic IPs for faster DNS resolution
          </div>
        </div>
        <Switch
          checked={Boolean(data.fakeIp)}
          onCheckedChange={(checked) => onChange({ ...data, fakeIp: checked })}
        />
      </div>
    </div>
  );
}
