import { memo } from "react";
import {
  Handle,
  NodeResizer,
  Position,
  type NodeProps,
} from "@xyflow/react";
import {
  Copy,
  FolderSync,
  Layers,
  Network,
  Play,
  Route,
  Server,
  Shield,
  Square,
  Star,
} from "lucide-react";
import { cn } from "cn";
import { ProtocolBadge } from "@/components/ProtocolBadge";
import { useCanvasContext } from "./CanvasContext";
import type { GraphNodeData, SubscriptionSelectionMode } from "@/types/lumina";

function NodeShell({
  selected,
  hasError,
  hasWarning,
  accentClass,
  icon: Icon,
  roleLabel,
  title,
  badge,
  headerAction,
  children,
}: {
  selected?: boolean;
  hasError?: boolean;
  hasWarning?: boolean;
  accentClass?: string;
  icon: React.ComponentType<{ className?: string; strokeWidth?: number }>;
  roleLabel: string;
  title: string;
  badge?: string;
  headerAction?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div
      className={cn(
        "w-[252px] rounded-lg border bg-card text-card-foreground shadow-sm",
        accentClass,
        selected ? "border-ring ring-1 ring-ring" : "border-hairline",
        hasError && "border-danger ring-1 ring-danger",
        !hasError && hasWarning && "border-warning"
      )}
    >
      <div className="flex items-center justify-between gap-2 border-b border-hairline px-3 py-2">
        <div className="flex min-w-0 items-center gap-2">
          <Icon
            className="size-3.5 shrink-0 text-primary-strong"
            strokeWidth={1.75}
          />
          <div className="min-w-0">
            <div className="text-[9px] font-semibold uppercase tracking-wider text-muted-foreground">
              {roleLabel}
            </div>
            <div className="truncate text-[12px] font-semibold leading-tight tracking-tight">
              {title}
            </div>
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {badge ? (
            <span className="rounded bg-muted px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">
              {badge}
            </span>
          ) : null}
          {headerAction}
        </div>
      </div>
      <div className="space-y-2 px-3 py-2.5 text-[11px]">{children}</div>
    </div>
  );
}

function useNodeDiagFlags(id: string) {
  const { diagnosticsByNodeId } = useCanvasContext();
  const diags = diagnosticsByNodeId.get(id);
  const hasError = diags?.some((d) => d.severity === "error") ?? false;
  const hasWarning = diags?.some((d) => d.severity === "warning") ?? false;
  return { hasError, hasWarning };
}

export const SetupNode = memo(function SetupNode({
  id,
  data,
  selected,
}: NodeProps) {
  const {
    setupsById,
    onPatchNodeData,
    onConnectSetup,
    onDisconnectSetup,
    onSetDefaultSetup,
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
    <div className="relative">
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        accentClass="lumina-node-accent-input"
        icon={Network}
        roleLabel="Input"
        title={d.label || setup?.name || "Input"}
        badge={setup?.default ? "Default" : undefined}
        headerAction={
          setup ? (
            <button
              type="button"
              title={
                setup.default
                  ? "Default system proxy"
                  : "Set as default system proxy"
              }
              onClick={(e) => {
                e.stopPropagation();
                onSetDefaultSetup(setup.id);
              }}
              className={cn(
                "nodrag rounded p-1 transition-colors hover:bg-accent",
                setup.default ? "text-primary-strong" : "text-muted-foreground"
              )}
            >
              <Star
                className={cn("size-3.5", setup.default && "fill-current")}
              />
            </button>
          ) : null
        }
      >
        {setup ? (
          <>
            <div className="nodrag nowheel space-y-1.5">
              <div className="flex items-center gap-1.5">
                <label className="w-12 shrink-0 text-[10px] text-muted-foreground">
                  Listen IP
                </label>
                <input
                  type="text"
                  value={listenHost}
                  onChange={(e) =>
                    onPatchNodeData(id, { ...d, listenHost: e.target.value })
                  }
                  placeholder="127.0.0.1"
                  className="h-6 min-w-0 flex-1 rounded border border-hairline bg-muted/50 px-1.5 font-mono text-[11px] text-foreground focus:border-ring focus:outline-none"
                />
                <button
                  type="button"
                  title="Copy SOCKS endpoint"
                  onClick={(e) => {
                    e.stopPropagation();
                    onCopyEndpoint(`${listenHost}:${mixedPort}`);
                  }}
                  className="rounded border border-hairline p-1 text-muted-foreground hover:bg-accent hover:text-foreground"
                >
                  <Copy className="size-3" />
                </button>
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                <div className="flex items-center gap-1">
                  <span className="text-[10px] text-muted-foreground">SOCKS</span>
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={mixedPort}
                    onChange={(e) => {
                      const val = Number(e.target.value);
                      onPatchNodeData(id, {
                        ...d,
                        mixedPort: Number.isFinite(val) && val > 0 ? val : null,
                      });
                    }}
                    className="h-6 w-full min-w-0 rounded border border-hairline bg-muted/50 px-1.5 font-mono text-[11px] text-foreground focus:border-ring focus:outline-none"
                  />
                </div>
                <div className="flex items-center gap-1">
                  <span className="text-[10px] text-muted-foreground">HTTP</span>
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={httpPort}
                    onChange={(e) => {
                      const val = Number(e.target.value);
                      onPatchNodeData(id, {
                        ...d,
                        httpPort: Number.isFinite(val) && val > 0 ? val : null,
                      });
                    }}
                    className="h-6 w-full min-w-0 rounded border border-hairline bg-muted/50 px-1.5 font-mono text-[11px] text-foreground focus:border-ring focus:outline-none"
                  />
                </div>
              </div>
            </div>

            <div className="flex items-center justify-between gap-2 pt-0.5">
              <span
                className={cn(
                  "inline-flex items-center gap-1.5 text-[10px] font-medium",
                  isUp ? "text-success" : "text-muted-foreground"
                )}
              >
                <span
                  className={cn(
                    "size-1.5 rounded-full",
                    isUp ? "bg-success" : "bg-muted-foreground"
                  )}
                />
                {status}
              </span>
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
                  "nodrag inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[10px] font-medium transition-colors",
                  isUp
                    ? "border-danger/30 bg-danger-soft text-danger hover:bg-danger/20"
                    : "border-hairline bg-muted/70 text-foreground hover:bg-accent"
                )}
              >
                {isUp ? (
                  <>
                    <Square className="size-2.5 fill-current" />
                    Stop
                  </>
                ) : (
                  <>
                    <Play className="size-2.5 fill-current" />
                    Start
                  </>
                )}
              </button>
            </div>

            <div className="flex items-center justify-end border-t border-hairline pt-1.5 text-[10px] font-medium text-primary-strong">
              <span>Traffic Out</span>
            </div>
          </>
        ) : (
          <div className="text-danger">Setup not found</div>
        )}
      </NodeShell>
      <Handle
        id="out"
        type="source"
        position={Position.Right}
        style={{ top: "89%" }}
        className="lumina-handle-traffic"
        title="Traffic Out"
      />
    </div>
  );
});

export const GroupNode = memo(function GroupNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { groupsById } = useCanvasContext();
  const d = data as Extract<GraphNodeData, { kind: "group" }>;
  const gv = d.groupId ? groupsById.get(d.groupId) : undefined;
  const { hasError, hasWarning } = useNodeDiagFlags(id);

  const kind = gv?.group.kind ?? d.groupKind;
  const kindLabel =
    kind === "urlTest" ? "Fastest" : kind === "fallback" ? "Fallback" : "Select";
  const activeServer = gv?.servers.find((s) => s.active);

  return (
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Traffic In"
      />
      <Handle
        id="members"
        type="target"
        position={Position.Left}
        style={{ top: "89%" }}
        className="lumina-handle-member"
        title="Members (Profiles / Servers / Groups)"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        accentClass="lumina-node-accent-exit"
        icon={Layers}
        roleLabel="Exit · Group"
        title={gv?.group.name || d.name || "Group"}
        badge={kindLabel}
      >
        <div className="flex items-center justify-between text-muted-foreground">
          <span className="truncate">
            {activeServer ? activeServer.name : "No active server"}
          </span>
          {activeServer?.latencyMs != null ? (
            <span className="shrink-0 font-mono text-success">
              {activeServer.latencyMs}ms
            </span>
          ) : null}
        </div>
        <div className="flex items-center justify-between text-[10px] text-muted-foreground">
          <span>{gv ? `${gv.servers.length} servers` : "Canvas group"}</span>
          {gv?.group.auto.enabled ? (
            <span className="text-primary-strong">Auto-managed</span>
          ) : null}
        </div>
        <div className="space-y-1 border-t border-hairline pt-1.5 text-[10px]">
          <div className="flex items-center justify-between text-muted-foreground">
            <span className="text-primary-strong">In</span>
            <span className="text-primary-strong">Chain</span>
          </div>
          <div className="flex items-center justify-between text-muted-foreground">
            <span>Members</span>
            <span>Pool</span>
          </div>
        </div>
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Chain to next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "89%" }}
        className="lumina-handle-member"
        title="Feed as member into parent Group"
      />
    </div>
  );
});

export const SubscriptionNode = memo(function SubscriptionNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { profilesById, profilesList, onPatchNodeData } = useCanvasContext();
  const d = data as Extract<GraphNodeData, { kind: "subscription" }>;
  const profile = profilesById.get(d.profileId);
  const { hasError, hasWarning } = useNodeDiagFlags(id);

  return (
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Traffic In"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        accentClass="lumina-node-accent-exit"
        icon={FolderSync}
        roleLabel="Exit · Profile"
        title={profile?.name ?? "Select Profile"}
        badge={d.selectionMode === "active" ? "Active" : "Auto"}
      >
        <div className="nodrag nowheel flex items-center gap-1.5">
          <select
            value={d.profileId}
            onChange={(e) =>
              onPatchNodeData(id, { ...d, profileId: e.target.value })
            }
            className="h-6 min-w-0 flex-1 rounded border border-hairline bg-muted/50 px-1.5 text-[11px] text-foreground focus:border-ring focus:outline-none"
          >
            {profilesList.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} ({p.nodes.length})
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={() =>
              onPatchNodeData(id, {
                ...d,
                selectionMode: (d.selectionMode === "auto"
                  ? "active"
                  : "auto") as SubscriptionSelectionMode,
              })
            }
            className="h-6 shrink-0 rounded border border-hairline bg-muted/50 px-1.5 text-[10px] font-medium hover:bg-accent"
          >
            {d.selectionMode === "auto" ? "Auto" : "Active"}
          </button>
        </div>
        <div className="space-y-1 border-t border-hairline pt-1.5 text-[10px]">
          <div className="flex items-center justify-between text-primary-strong">
            <span>In</span>
            <span>Chain</span>
          </div>
          <div className="flex items-center justify-end text-muted-foreground">
            <span>Pool</span>
          </div>
        </div>
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Chain to next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "89%" }}
        className="lumina-handle-member"
        title="Feed into Group"
      />
    </div>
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
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Traffic In"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        accentClass="lumina-node-accent-exit"
        icon={Server}
        roleLabel="Exit · Config"
        title={d.label || node?.name || "Single Config"}
        badge={node?.countryCode ?? undefined}
      >
        {node ? (
          <div className="flex items-center justify-between gap-2">
            <ProtocolBadge protocol={node.protocol} />
            <span className="truncate font-mono text-[10px] text-muted-foreground">
              {node.latencyMs != null ? `${node.latencyMs}ms` : node.server}
            </span>
          </div>
        ) : (
          <div className="text-muted-foreground">Pick config in inspector</div>
        )}
        <div className="space-y-1 border-t border-hairline pt-1.5 text-[10px]">
          <div className="flex items-center justify-between text-primary-strong">
            <span>In</span>
            <span>Chain</span>
          </div>
          <div className="flex items-center justify-end text-muted-foreground">
            <span>Pool</span>
          </div>
        </div>
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Chain to next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "89%" }}
        className="lumina-handle-member"
        title="Feed into Group"
      />
    </div>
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
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Traffic In"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        accentClass="lumina-node-accent-exit"
        icon={Shield}
        roleLabel="Exit · WARP"
        title={d.label || "Cloudflare WARP"}
        badge={warpReady ? "Ready" : "Setup"}
      >
        <div className="flex items-center justify-between text-muted-foreground">
          <span className="truncate font-mono text-[10px]">
            {host}:{port}
          </span>
          <span
            className={cn(
              "text-[10px] font-medium",
              warpReady ? "text-success" : "text-warning"
            )}
          >
            {warpReady ? "Registered" : "Unregistered"}
          </span>
        </div>
        <div className="space-y-1 border-t border-hairline pt-1.5 text-[10px]">
          <div className="flex items-center justify-between text-primary-strong">
            <span>In</span>
            <span>Chain</span>
          </div>
          <div className="flex items-center justify-end text-muted-foreground">
            <span>Pool</span>
          </div>
        </div>
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "73%" }}
        className="lumina-handle-traffic"
        title="Chain to next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "89%" }}
        className="lumina-handle-member"
        title="Feed into Group"
      />
    </div>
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
  const outputs = [
    { id: "default", label: "Default", accent: true },
    { id: "direct", label: "Direct", accent: false },
    ...branches.map((b) => ({
      id: `branch:${b.id}`,
      label: b.label,
      accent: true,
    })),
  ];

  return (
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        style={{ top: "54%" }}
        className="lumina-handle-traffic"
        title="Traffic In"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        accentClass="lumina-node-accent-router"
        icon={Route}
        roleLabel="Router"
        title={d.label || "Routing Split"}
        badge={d.regionPreset}
      >
        <div className="text-muted-foreground">
          {d.rules.filter((r) => r.enabled).length} active rules
        </div>
        <div className="space-y-1 border-t border-hairline pt-1.5 text-[10px]">
          {outputs.map((out, idx) => (
            <div
              key={out.id}
              className="flex items-center justify-between"
            >
              <span className="text-primary-strong">
                {idx === 0 ? "In" : ""}
              </span>
              <span
                className={cn(
                  "truncate",
                  out.accent ? "text-primary-strong" : "text-muted-foreground"
                )}
              >
                {out.label}
              </span>
            </div>
          ))}
        </div>
      </NodeShell>
      {outputs.map((out, idx) => {
        const topPct = Math.round(
          54 + ((idx + 0.5) / Math.max(1, outputs.length)) * 38
        );
        return (
          <Handle
            key={out.id}
            id={out.id}
            type="source"
            position={Position.Right}
            style={{ top: `${Math.min(94, topPct)}%` }}
            className="lumina-handle-traffic"
            title={out.label}
          />
        );
      })}
    </div>
  );
});

export const FrameNode = memo(function FrameNode({
  data,
  selected,
}: NodeProps) {
  const d = data as Extract<GraphNodeData, { kind: "frame" }>;

  const toneClass =
    d.tone === "primary"
      ? "border-primary/40 bg-primary-soft/20"
      : d.tone === "success"
        ? "border-success/40 bg-success-soft/20"
        : d.tone === "warning"
          ? "border-warning/40 bg-warning-soft/20"
          : "border-hairline-strong bg-muted/25";

  return (
    <div
      className={cn(
        "h-full w-full rounded-xl border border-dashed",
        toneClass,
        selected && "ring-1 ring-ring"
      )}
    >
      <NodeResizer
        minWidth={280}
        minHeight={180}
        isVisible={selected}
        lineClassName="border-ring"
        handleClassName="size-2.5 rounded-sm bg-ring border border-card"
      />
      <div className="flex items-center justify-between border-b border-hairline/60 px-3 py-1.5">
        <span className="text-[11px] font-semibold tracking-tight text-foreground">
          {d.label || "Frame"}
        </span>
        {d.note ? (
          <span className="truncate text-[10px] text-muted-foreground">
            {d.note}
          </span>
        ) : null}
      </div>
    </div>
  );
});

export const CANVAS_NODE_TYPES = {
  setup: SetupNode,
  group: GroupNode,
  subscription: SubscriptionNode,
  server: ServerNode,
  warp: WarpNode,
  router: RouterNode,
  frame: FrameNode,
};
