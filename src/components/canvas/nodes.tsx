import { memo } from "react";
import {
  Handle,
  NodeResizer,
  Position,
  type NodeProps,
} from "@xyflow/react";
import {
  Ban,
  ChevronDown,
  ChevronRight,
  Copy,
  FolderSync,
  GitFork,
  Globe,
  Layers,
  Network,
  Play,
  RefreshCw,
  Route,
  Server,
  Shield,
  Square,
} from "lucide-react";
import { cn } from "cn";
import { ProtocolBadge } from "@/components/ProtocolBadge";
import { StatusChip } from "@/components/Status";
import { useSpeedTestProgress } from "@/store/liveStore";
import { useCanvasContext } from "./CanvasContext";
import type { GraphNodeData } from "@/types/lumina";

interface SocketSpec {
  id: string;
  label: string;
  kind: "traffic" | "member";
  title?: string;
}

function SocketRow({
  left,
  right,
}: {
  left?: SocketSpec;
  right?: SocketSpec;
}) {
  return (
    <div className="relative flex h-8 items-center justify-between px-4 text-[11px]">
      {left ? (
        <Handle
          id={left.id}
          type="target"
          position={Position.Left}
          className={
            left.kind === "member"
              ? "lumina-handle-member"
              : "lumina-handle-traffic"
          }
          title={left.title ?? left.label}
        />
      ) : null}
      <span
        className={cn(
          "truncate font-medium leading-normal",
          left?.kind === "traffic"
            ? "text-primary-strong"
            : "text-muted-foreground"
        )}
      >
        {left?.label ?? ""}
      </span>
      <span
        className={cn(
          "truncate font-medium leading-normal",
          right?.kind === "traffic"
            ? "text-primary-strong"
            : "text-muted-foreground"
        )}
      >
        {right?.label ?? ""}
      </span>
      {right ? (
        <Handle
          id={right.id}
          type="source"
          position={Position.Right}
          className={
            right.kind === "member"
              ? "lumina-handle-member"
              : "lumina-handle-traffic"
          }
          title={right.title ?? right.label}
        />
      ) : null}
    </div>
  );
}

function NodeShell({
  selected,
  hasError,
  hasWarning,
  liveActive,
  primaryAccent,
  icon: Icon,
  roleLabel,
  title,
  badge,
  body,
  sockets,
}: {
  selected?: boolean;
  hasError?: boolean;
  hasWarning?: boolean;
  liveActive?: boolean;
  primaryAccent?: boolean;
  icon: React.ComponentType<{ className?: string; strokeWidth?: number }>;
  roleLabel: string;
  title: string;
  badge?: React.ReactNode;
  body: React.ReactNode;
  sockets: React.ReactNode;
}) {
  return (
    <div
      className={cn(
        "w-[272px] rounded-xl border bg-card text-card-foreground",
        selected
          ? "border-primary-strong ring-1 ring-primary-strong/30"
          : "border-hairline",
        liveActive && !hasError && !selected && "border-success/60 ring-1 ring-success/40",
        hasError && "border-danger ring-1 ring-danger/30",
        !hasError && hasWarning && "border-warning"
      )}
    >
      <div className="flex items-center justify-between gap-3 border-b border-hairline px-4 py-3">
        <div className="flex min-w-0 flex-1 items-center gap-3">
          <span
            className={cn(
              "grid size-8 shrink-0 place-items-center rounded-lg border border-hairline bg-muted/60",
              primaryAccent ? "text-primary-strong" : "text-muted-foreground"
            )}
          >
            <Icon className="size-4" strokeWidth={1.5} />
          </span>
          <div className="min-w-0 flex-1">
            <div className="break-words font-heading text-[13px] font-medium leading-normal">
              {title}
            </div>
            <div className="text-[11px] leading-normal text-muted-foreground">
              {roleLabel}
            </div>
          </div>
        </div>
        {badge ? <div className="shrink-0">{badge}</div> : null}
      </div>
      <div className="space-y-2 px-4 py-3 text-[12px]">{body}</div>
      <div className="rounded-b-xl border-t border-hairline bg-muted/25 py-1">
        {sockets}
      </div>
    </div>
  );
}

function PillBadge({ children }: { children: React.ReactNode }) {
  return (
    <span className="rounded-md bg-muted px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
      {children}
    </span>
  );
}

function useNodeDiagFlags(id: string) {
  const { diagnosticsByNodeId, liveOverlay, activeNodeIds } = useCanvasContext();
  const diags = diagnosticsByNodeId.get(id);
  const hasError = diags?.some((d) => d.severity === "error") ?? false;
  const hasWarning = diags?.some((d) => d.severity === "warning") ?? false;
  const liveActive = liveOverlay && activeNodeIds.has(id);
  return { hasError, hasWarning, liveActive };
}

export const SetupNode = memo(function SetupNode({
  id,
  data,
  selected,
}: NodeProps) {
  const {
    setupsById,
    onConnectSetup,
    onDisconnectSetup,
    onCopyEndpoint,
  } = useCanvasContext();
  const d = data as Extract<GraphNodeData, { kind: "setup" }>;
  const setup = setupsById.get(d.setupId);
  const { hasError, hasWarning } = useNodeDiagFlags(id);

  const status = setup?.status ?? "disconnected";
  const isUp = status === "connected";
  const isBusy = status === "connecting" || status === "disconnecting";

  const listenHost = d.listenHost ?? setup?.listenHost ?? "127.0.0.1";
  const mixedPort = d.mixedPort ?? setup?.mixedPort ?? 10808;
  const httpPort = d.httpPort ?? setup?.httpPort ?? 10809;

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      primaryAccent
      icon={Network}
      roleLabel="Input endpoint"
      title={d.label || setup?.name || "Input"}
      badge={setup ? <StatusChip status={status} /> : undefined}
      body={
        setup ? (
          <>
            <div className="rounded-lg border border-hairline bg-field p-3">
              <div className="flex items-center justify-between gap-2">
                <span className="truncate font-mono text-[12px] font-medium tabular-nums text-foreground">
                  {listenHost}
                </span>
                <button
                  type="button"
                  aria-label={`Copy SOCKS endpoint ${listenHost}:${mixedPort}`}
                  title="Copy SOCKS endpoint"
                  onClick={(e) => {
                    e.stopPropagation();
                    onCopyEndpoint(`${listenHost}:${mixedPort}`);
                  }}
                  className="nodrag shrink-0 rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground"
                >
                  <Copy className="size-4" strokeWidth={1.5} />
                </button>
              </div>
              <div className="mt-1 flex items-center gap-3 font-mono text-[11px] tabular-nums text-muted-foreground">
                <span>SOCKS :{mixedPort}</span>
                <span>HTTP :{httpPort}</span>
              </div>
            </div>

            <div className="flex items-center justify-end gap-2">
              <button
                type="button"
                disabled={isBusy}
                onClick={(e) => {
                  e.stopPropagation();
                  if (isUp) {
                    onDisconnectSetup(setup.id);
                  } else {
                    onConnectSetup(setup.id);
                  }
                }}
                className={cn(
                  "nodrag inline-flex h-7 items-center gap-1 rounded-md border px-2 text-[11px] font-medium transition-colors",
                  isUp
                    ? "border-danger/30 bg-danger-soft text-danger hover:bg-danger/20"
                    : "border-hairline bg-secondary text-secondary-foreground hover:bg-accent"
                )}
              >
                {isUp ? (
                  <>
                    <Square className="size-3 fill-current" />
                    Stop
                  </>
                ) : (
                  <>
                    <Play className="size-3 fill-current" />
                    Start
                  </>
                )}
              </button>
            </div>
          </>
        ) : (
          <div className="text-danger">Setup not found</div>
        )
      }
      sockets={
        <SocketRow
          right={{ id: "out", label: "Traffic out", kind: "traffic" }}
        />
      }
    />
  );
});

export const GroupNode = memo(function GroupNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { groupsById, onRunGroupPolicy } = useCanvasContext();
  const speedTestProgress = useSpeedTestProgress();
  const d = data as Extract<GraphNodeData, { kind: "group" }>;
  const gv = d.groupId ? groupsById.get(d.groupId) : undefined;
  const { hasError, hasWarning } = useNodeDiagFlags(id);

  const kind = gv?.group.kind ?? d.groupKind;
  const kindLabel =
    kind === "urlTest" ? "Fastest" : kind === "fallback" ? "Fallback" : "Select";
  const pick = gv?.group.auto.pick ?? "latency";
  const pickLabel =
    pick === "speed"
      ? "Best ↓ speed"
      : pick === "uploadSpeed"
        ? "Best ↑ speed"
        : "Lowest ping";
  const activeServer = gv?.servers.find((s) => s.active);
  const isSpeedMode = pick === "speed" || pick === "uploadSpeed";
  const isGroupSpeedBusy =
    isSpeedMode && Boolean(speedTestProgress?.running);
  const isBusy = Boolean(gv?.running) || isGroupSpeedBusy;

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      icon={Layers}
      roleLabel="Group"
      title={gv?.group.name || d.name || "Group"}
      badge={<PillBadge>{kindLabel}</PillBadge>}
      body={
        <>
          <div className="flex items-center justify-between gap-2">
            <span className="truncate font-medium text-foreground">
              {activeServer ? activeServer.name : "No active server"}
            </span>
            <div className="flex shrink-0 items-center gap-1.5 font-mono text-[11px] tabular-nums">
              {pick === "speed" && activeServer?.speedMbps != null ? (
                <span className="text-success">
                  ↓{activeServer.speedMbps.toFixed(1)}
                </span>
              ) : pick === "uploadSpeed" && activeServer?.uploadMbps != null ? (
                <span className="text-success">
                  ↑{activeServer.uploadMbps.toFixed(1)}
                </span>
              ) : null}
              {activeServer?.latencyMs != null ? (
                <span className="text-success">{activeServer.latencyMs}ms</span>
              ) : null}
            </div>
          </div>
          <div className="flex items-center justify-between gap-2 text-[11px] tabular-nums text-muted-foreground">
            <span className="truncate">
              {gv ? `${gv.servers.length} servers` : "Canvas group"} · {pickLabel}
            </span>
            {gv ? (
              <button
                type="button"
                disabled={isBusy}
                title={
                  isSpeedMode
                    ? "Run speed test and select fastest server"
                    : "Run ping test now"
                }
                onClick={(e) => {
                  e.stopPropagation();
                  onRunGroupPolicy(gv.group.id);
                }}
                className="nodrag inline-flex h-6 shrink-0 items-center gap-1 rounded-md border border-hairline bg-secondary px-1.5 text-[10px] font-medium text-secondary-foreground transition-colors hover:bg-accent disabled:opacity-50"
              >
                <RefreshCw
                  className={cn("size-3", isBusy && "animate-spin")}
                  strokeWidth={1.5}
                />
                {isBusy
                  ? "Testing"
                  : gv.group.auto.enabled
                    ? `${gv.group.auto.testMinutes}m`
                    : "Run"}
              </button>
            ) : null}
          </div>
        </>
      }
      sockets={
        <>
          <SocketRow
            left={{ id: "in", label: "In", kind: "traffic" }}
            right={{ id: "next", label: "Chain", kind: "traffic" }}
          />
          <SocketRow
            left={{ id: "members", label: "Members", kind: "member" }}
            right={{ id: "pool", label: "Pool", kind: "member" }}
          />
        </>
      }
    />
  );
});

export const SubscriptionNode = memo(function SubscriptionNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { profilesById, updatingProfileIds, onUpdateProfile } =
    useCanvasContext();
  const d = data as Extract<GraphNodeData, { kind: "subscription" }>;
  const profile = profilesById.get(d.profileId);
  const { hasError, hasWarning } = useNodeDiagFlags(id);
  const isUpdating = Boolean(profile && updatingProfileIds.has(profile.id));

  const resolvedNode = profile
    ? d.selectionMode === "auto"
      ? (profile.activeNodeId
          ? profile.nodes.find((n) => n.id === profile.activeNodeId)
          : undefined) ??
        profile.nodes
          .filter((n) => n.latencyMs != null && !n.lastError)
          .sort((a, b) => (a.latencyMs ?? 99999) - (b.latencyMs ?? 99999))[0] ??
        profile.nodes[0]
      : (d.activeNodeId
          ? profile.nodes.find((n) => n.id === d.activeNodeId)
          : undefined) ??
        (profile.activeNodeId
          ? profile.nodes.find((n) => n.id === profile.activeNodeId)
          : undefined) ??
        profile.nodes[0]
    : undefined;

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      icon={FolderSync}
      roleLabel="Profile"
      title={profile?.name ?? "Select profile"}
      badge={
        <PillBadge>{d.selectionMode === "active" ? "Active" : "Auto"}</PillBadge>
      }
      body={
        <div className="space-y-1">
          <div className="flex items-center justify-between gap-2">
            <span className="truncate font-medium text-foreground">
              {resolvedNode
                ? resolvedNode.name
                : profile
                  ? "No servers"
                  : "Profile missing"}
            </span>
            {resolvedNode?.latencyMs != null ? (
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-success">
                {resolvedNode.latencyMs}ms
              </span>
            ) : null}
          </div>
          <div className="flex items-center justify-between gap-2 text-[11px] tabular-nums text-muted-foreground">
            <span className="truncate">
              {profile ? `${profile.nodes.length} configs` : "Missing"} ·{" "}
              {d.selectionMode === "active" ? "Pinned" : "Fastest"}
            </span>
            {profile?.url ? (
              <button
                type="button"
                disabled={isUpdating}
                title={
                  d.selectionMode === "auto"
                    ? "Update subscription, test all, and pick fastest"
                    : "Update subscription now"
                }
                onClick={(e) => {
                  e.stopPropagation();
                  onUpdateProfile(profile.id, d.selectionMode === "auto");
                }}
                className="nodrag inline-flex h-6 shrink-0 items-center gap-1 rounded-md border border-hairline bg-secondary px-1.5 text-[10px] font-medium text-secondary-foreground transition-colors hover:bg-accent disabled:opacity-50"
              >
                <RefreshCw
                  className={cn("size-3", isUpdating && "animate-spin")}
                  strokeWidth={1.5}
                />
                {isUpdating
                  ? d.selectionMode === "auto"
                    ? "Testing"
                    : "Updating"
                  : profile.autoUpdateHours > 0
                    ? `${profile.autoUpdateHours}h`
                    : "Update"}
              </button>
            ) : null}
          </div>
        </div>
      }
      sockets={
        <>
          <SocketRow
            left={{ id: "in", label: "In", kind: "traffic" }}
            right={{ id: "next", label: "Chain", kind: "traffic" }}
          />
          <SocketRow right={{ id: "pool", label: "Pool", kind: "member" }} />
        </>
      }
    />
  );
});

export const ServerNode = memo(function ServerNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { profilesById } = useCanvasContext();
  const d = data as Extract<GraphNodeData, { kind: "server" }>;
  const profile = profilesById.get(d.profileId);
  const node =
    profile?.nodes.find((n) => n.id === d.fingerprint || n.name === d.label) ??
    profile?.nodes[0];
  const { hasError, hasWarning } = useNodeDiagFlags(id);

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      icon={Server}
      roleLabel="Single config"
      title={d.label || node?.name || "Single config"}
      badge={node?.countryCode ? <PillBadge>{node.countryCode}</PillBadge> : undefined}
      body={
        node ? (
          <div className="flex items-center justify-between gap-2">
            <ProtocolBadge protocol={node.protocol} />
            <span className="truncate font-mono text-[11px] tabular-nums text-muted-foreground">
              {node.latencyMs != null ? `${node.latencyMs}ms` : node.server}
            </span>
          </div>
        ) : (
          <div className="text-muted-foreground">Pick config in inspector</div>
        )
      }
      sockets={
        <>
          <SocketRow
            left={{ id: "in", label: "In", kind: "traffic" }}
            right={{ id: "next", label: "Chain", kind: "traffic" }}
          />
          <SocketRow right={{ id: "pool", label: "Pool", kind: "member" }} />
        </>
      }
    />
  );
});

export const WarpNode = memo(function WarpNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { warpReady, defaultWarpHost, defaultWarpPort } = useCanvasContext();
  const d = data as Extract<GraphNodeData, { kind: "warp" }>;
  const { hasError, hasWarning } = useNodeDiagFlags(id);
  const host = d.endpointHost || defaultWarpHost;
  const port = d.endpointPort || defaultWarpPort;

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      icon={Shield}
      roleLabel="WARP hop"
      title={d.label || "Cloudflare WARP"}
      badge={<PillBadge>{warpReady ? "Ready" : "Setup"}</PillBadge>}
      body={
        <div className="flex items-center justify-between text-[11px]">
          <span className="truncate font-mono tabular-nums text-muted-foreground">
            {host}:{port}
          </span>
          <span
            className={cn(
              "font-medium",
              warpReady ? "text-success" : "text-warning"
            )}
          >
            {warpReady ? "Registered" : "Setup required"}
          </span>
        </div>
      }
      sockets={
        <>
          <SocketRow
            left={{ id: "in", label: "In", kind: "traffic" }}
            right={{ id: "next", label: "Chain", kind: "traffic" }}
          />
          <SocketRow right={{ id: "pool", label: "Pool", kind: "member" }} />
        </>
      }
    />
  );
});

export const RouterNode = memo(function RouterNode({
  id,
  data,
  selected,
}: NodeProps) {
  const d = data as Extract<GraphNodeData, { kind: "router" }>;
  const { hasError, hasWarning } = useNodeDiagFlags(id);

  const branches = d.branches ?? [];
  const outputs: SocketSpec[] = [
    { id: "default", label: "Default", kind: "traffic" },
    { id: "direct", label: "Direct", kind: "member" },
    ...branches.map((b) => ({
      id: `branch:${b.id}`,
      label: b.label,
      kind: "traffic" as const,
    })),
  ];

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      icon={Route}
      roleLabel="Router"
      title={d.label || "Routing split"}
      badge={<PillBadge>{d.regionPreset}</PillBadge>}
      body={
        <div className="text-[11px] tabular-nums text-muted-foreground">
          {d.rules.filter((r) => r.enabled).length} active rules
        </div>
      }
      sockets={
        <>
          {outputs.map((out, idx) => (
            <SocketRow
              key={out.id}
              left={
                idx === 0 ? { id: "in", label: "In", kind: "traffic" } : undefined
              }
              right={out}
            />
          ))}
        </>
      }
    />
  );
});

export const FrameNode = memo(function FrameNode({
  id,
  data,
  selected,
}: NodeProps) {
  const d = data as Extract<GraphNodeData, { kind: "frame" }>;
  const { frameChildCounts, onToggleFrameCollapse } = useCanvasContext();
  const collapsed = Boolean(d.collapsed);
  const childCount = frameChildCounts.get(id) ?? 0;

  const toneClass =
    d.tone === "primary"
      ? "border-primary/35 bg-primary-soft/10"
      : d.tone === "success"
        ? "border-success/35 bg-success-soft/10"
        : d.tone === "warning"
          ? "border-warning/35 bg-warning-soft/10"
          : "border-hairline-strong bg-muted/15";

  return (
    <div
      className={cn(
        "h-full w-full rounded-2xl border",
        toneClass,
        selected && "ring-1 ring-primary-strong/40"
      )}
    >
      <NodeResizer
        minWidth={280}
        minHeight={180}
        isVisible={Boolean(selected && !collapsed)}
        lineClassName="border-primary-strong"
        handleClassName="size-3 rounded-sm bg-primary-strong border border-card"
      />
      <div className="flex items-center justify-between gap-2 border-b border-hairline/60 px-3 py-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onToggleFrameCollapse(id);
            }}
            aria-label={collapsed ? "Expand frame" : "Collapse frame"}
            className="grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            {collapsed ? (
              <ChevronRight className="size-3.5" strokeWidth={1.75} />
            ) : (
              <ChevronDown className="size-3.5" strokeWidth={1.75} />
            )}
          </button>
          <span className="truncate font-heading text-[12px] font-medium leading-normal text-foreground">
            {d.label || "Frame"}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {collapsed && childCount > 0 ? (
            <PillBadge>{childCount} nodes</PillBadge>
          ) : null}
          {d.note ? (
            <span className="max-w-[160px] truncate font-mono text-[11px] tabular-nums text-muted-foreground">
              {d.note}
            </span>
          ) : null}
        </div>
      </div>
    </div>
  );
});

const BALANCER_STRATEGY_LABELS: Record<string, string> = {
  roundRobin: "Round-robin",
  fallback: "Fallback",
  leastPing: "Least ping",
  leastLoad: "Least load",
  random: "Random",
};

export const BalancerNode = memo(function BalancerNode({
  id,
  data,
  selected,
}: NodeProps) {
  const d = data as Extract<GraphNodeData, { kind: "balancer" }>;
  const { hasError, hasWarning, liveActive } = useNodeDiagFlags(id);

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      liveActive={liveActive}
      icon={GitFork}
      roleLabel="Balancer"
      title={d.label || "Balancer"}
      badge={
        <PillBadge>
          {BALANCER_STRATEGY_LABELS[d.strategy] ?? d.strategy}
        </PillBadge>
      }
      body={
        <div className="text-[11px] text-muted-foreground">
          Distributes incoming traffic across connected outputs
        </div>
      }
      sockets={
        <SocketRow
          left={{ id: "in", label: "In", kind: "traffic" }}
          right={{ id: "out", label: "Outputs", kind: "traffic" }}
        />
      }
    />
  );
});

export const BlockNode = memo(function BlockNode({
  id,
  data,
  selected,
}: NodeProps) {
  const d = data as Extract<GraphNodeData, { kind: "block" }>;
  const { hasError, hasWarning, liveActive } = useNodeDiagFlags(id);

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      liveActive={liveActive}
      icon={Ban}
      roleLabel="Sinkhole"
      title={d.label || "Block"}
      badge={<PillBadge>{d.response === "drop" ? "Drop" : "Reject"}</PillBadge>}
      body={
        <div className="text-[11px] text-muted-foreground">
          Drops or rejects matched traffic before it leaves the machine.
        </div>
      }
      sockets={<SocketRow left={{ id: "in", label: "In", kind: "traffic" }} />}
    />
  );
});

export const DnsNode = memo(function DnsNode({
  id,
  data,
  selected,
}: NodeProps) {
  const d = data as Extract<GraphNodeData, { kind: "dns" }>;
  const { hasError, hasWarning, liveActive } = useNodeDiagFlags(id);

  return (
    <NodeShell
      selected={selected}
      hasError={hasError}
      hasWarning={hasWarning}
      liveActive={liveActive}
      icon={Globe}
      roleLabel="DNS"
      title={d.label || "Custom DNS"}
      badge={d.fakeIp ? <PillBadge>Fake-IP</PillBadge> : undefined}
      body={
        <div className="space-y-1 text-[11px] text-muted-foreground">
          <div className="truncate font-mono text-foreground">
            {d.remoteDns || "Default remote DNS"}
          </div>
          {d.directDns ? (
            <div className="truncate font-mono">Direct: {d.directDns}</div>
          ) : null}
        </div>
      }
      sockets={
        <SocketRow
          left={{ id: "in", label: "In", kind: "traffic" }}
          right={{ id: "out", label: "Out", kind: "traffic" }}
        />
      }
    />
  );
});

export const CANVAS_NODE_TYPES = {
  lumina_setup: SetupNode,
  lumina_group: GroupNode,
  lumina_subscription: SubscriptionNode,
  lumina_server: ServerNode,
  lumina_warp: WarpNode,
  lumina_router: RouterNode,
  lumina_balancer: BalancerNode,
  lumina_frame: FrameNode,
  lumina_block: BlockNode,
  lumina_dns: DnsNode,
};
