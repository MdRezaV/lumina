import { memo } from "react";
import {
  Handle,
  NodeResizer,
  Position,
  type NodeProps,
} from "@xyflow/react";
import {
  FolderSync,
  Layers,
  Network,
  Play,
  Route,
  Server,
  Shield,
  Square,
} from "lucide-react";
import { cn } from "cn";
import { ProtocolBadge } from "@/components/ProtocolBadge";
import { useLumina } from "@/store/useLuminaStore";
import type { GraphNodeData } from "@/types/lumina";

function NodeShell({
  selected,
  hasError,
  hasWarning,
  icon: Icon,
  title,
  badge,
  children,
}: {
  selected?: boolean;
  hasError?: boolean;
  hasWarning?: boolean;
  icon: React.ComponentType<{ className?: string; strokeWidth?: number }>;
  title: string;
  badge?: string;
  children: React.ReactNode;
}) {
  return (
    <div
      className={cn(
        "min-w-[216px] max-w-[248px] rounded-lg border bg-card text-card-foreground shadow-sm transition-colors",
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
          <span className="truncate text-[12px] font-semibold tracking-tight">
            {title}
          </span>
        </div>
        {badge ? (
          <span className="shrink-0 rounded bg-muted px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">
            {badge}
          </span>
        ) : null}
      </div>
      <div className="space-y-1.5 px-3 py-2.5 text-[11px]">{children}</div>
    </div>
  );
}

export const SetupNode = memo(function SetupNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { setups, connectSetup, disconnectSetup, graphDiagnostics } =
    useLumina();
  const d = data as Extract<GraphNodeData, { kind: "setup" }>;
  const setup = setups.find((s) => s.id === d.setupId);
  const diags = graphDiagnostics.filter((diag) => diag.nodeId === id);
  const hasError = diags.some((diag) => diag.severity === "error");
  const hasWarning = diags.some((diag) => diag.severity === "warning");

  const status = setup?.status ?? "disconnected";
  const isUp = status === "connected";
  const isBusy = status === "connecting" || status === "disconnecting";

  return (
    <div className="relative">
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        icon={Network}
        title={d.label || setup?.name || "Setup"}
        badge={setup?.default ? "Default" : "Setup"}
      >
        {setup ? (
          <>
            <div className="flex items-center justify-between text-muted-foreground">
              <span className="font-mono">
                :{setup.mixedPort} / :{setup.httpPort}
              </span>
              <span
                className={cn(
                  "inline-flex items-center gap-1 font-medium",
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
            </div>
            <button
              type="button"
              disabled={isBusy}
              onClick={(e) => {
                e.stopPropagation();
                if (isUp) {
                  void disconnectSetup(setup.id);
                } else {
                  void connectSetup(setup.id);
                }
              }}
              className={cn(
                "nodrag mt-1 flex w-full items-center justify-center gap-1.5 rounded-md border px-2 py-1 text-[11px] font-medium transition-colors",
                isUp
                  ? "border-danger/30 bg-danger-soft text-danger hover:bg-danger/20"
                  : "border-hairline bg-muted/60 text-foreground hover:bg-accent"
              )}
            >
              {isUp ? (
                <>
                  <Square className="size-2.5 fill-current" />
                  Disconnect
                </>
              ) : (
                <>
                  <Play className="size-2.5 fill-current" />
                  Connect
                </>
              )}
            </button>
          </>
        ) : (
          <div className="text-danger">Setup not found</div>
        )}
      </NodeShell>
      <Handle
        id="out"
        type="source"
        position={Position.Right}
        className="lumina-handle-traffic"
        title="Traffic out"
      />
    </div>
  );
});

export const GroupNode = memo(function GroupNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { groups, graphDiagnostics } = useLumina();
  const d = data as Extract<GraphNodeData, { kind: "group" }>;
  const gv = d.groupId
    ? groups.find((g) => g.group.id === d.groupId)
    : undefined;
  const diags = graphDiagnostics.filter((diag) => diag.nodeId === id);
  const hasError = diags.some((diag) => diag.severity === "error");
  const hasWarning = diags.some((diag) => diag.severity === "warning");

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
        style={{ top: "34%" }}
        className="lumina-handle-traffic"
        title="Traffic in"
      />
      <Handle
        id="members"
        type="target"
        position={Position.Left}
        style={{ top: "70%" }}
        className="lumina-handle-member"
        title="Member subscriptions / servers"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        icon={Layers}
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
          <span>
            {gv ? `${gv.servers.length} servers` : "Canvas group"}
          </span>
          {gv?.group.auto.enabled ? (
            <span className="text-primary-strong">Auto-managed</span>
          ) : null}
        </div>
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "34%" }}
        className="lumina-handle-traffic"
        title="Next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "70%" }}
        className="lumina-handle-member"
        title="Provide as member to parent group"
      />
    </div>
  );
});

export const SubscriptionNode = memo(function SubscriptionNode({
  id,
  data,
  selected,
}: NodeProps) {
  const { profiles, graphDiagnostics } = useLumina();
  const d = data as Extract<GraphNodeData, { kind: "subscription" }>;
  const profile = profiles.find((p) => p.id === d.profileId);
  const diags = graphDiagnostics.filter((diag) => diag.nodeId === id);
  const hasError = diags.some((diag) => diag.severity === "error");
  const hasWarning = diags.some((diag) => diag.severity === "warning");

  return (
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        className="lumina-handle-traffic"
        title="Traffic in"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        icon={FolderSync}
        title={profile?.name ?? "Subscription"}
        badge={d.selectionMode === "active" ? "Active" : "Auto"}
      >
        {profile ? (
          <div className="flex items-center justify-between text-muted-foreground">
            <span>{profile.nodes.length} nodes</span>
            <span className="text-[10px]">
              {d.selectionMode === "active" ? "Active node" : "URL-test"}
            </span>
          </div>
        ) : (
          <div className="text-danger">Profile missing</div>
        )}
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "34%" }}
        className="lumina-handle-traffic"
        title="Next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "70%" }}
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
  const { profiles, graphDiagnostics } = useLumina();
  const d = data as Extract<GraphNodeData, { kind: "server" }>;
  const profile = profiles.find((p) => p.id === d.profileId);
  const node = profile?.nodes.find(
    (n) => n.id === d.fingerprint || n.name === d.label
  ) ?? profile?.nodes[0];
  const diags = graphDiagnostics.filter((diag) => diag.nodeId === id);
  const hasError = diags.some((diag) => diag.severity === "error");
  const hasWarning = diags.some((diag) => diag.severity === "warning");

  return (
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        className="lumina-handle-traffic"
        title="Traffic in"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        icon={Server}
        title={d.label || node?.name || "Single Server"}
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
          <div className="text-muted-foreground">Select a server</div>
        )}
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "34%" }}
        className="lumina-handle-traffic"
        title="Next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "70%" }}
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
  const { settings, graphDiagnostics } = useLumina();
  const d = data as Extract<GraphNodeData, { kind: "warp" }>;
  const diags = graphDiagnostics.filter((diag) => diag.nodeId === id);
  const hasError = diags.some((diag) => diag.severity === "error");
  const hasWarning = diags.some((diag) => diag.severity === "warning");
  const registered = Boolean(settings.warpConfig);
  const host = d.endpointHost || settings.warpConfig?.endpointHost || "162.159.192.1";
  const port = d.endpointPort || settings.warpConfig?.endpointPort || 2408;

  return (
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        className="lumina-handle-traffic"
        title="Traffic in"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        icon={Shield}
        title={d.label || "Cloudflare WARP"}
        badge={registered ? "Ready" : "Setup"}
      >
        <div className="flex items-center justify-between text-muted-foreground">
          <span className="truncate font-mono text-[10px]">
            {host}:{port}
          </span>
          <span
            className={cn(
              "text-[10px] font-medium",
              registered ? "text-success" : "text-warning"
            )}
          >
            {registered ? "Registered" : "Not registered"}
          </span>
        </div>
      </NodeShell>
      <Handle
        id="next"
        type="source"
        position={Position.Right}
        style={{ top: "34%" }}
        className="lumina-handle-traffic"
        title="Next hop"
      />
      <Handle
        id="pool"
        type="source"
        position={Position.Right}
        style={{ top: "70%" }}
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
  const { graphDiagnostics } = useLumina();
  const d = data as Extract<GraphNodeData, { kind: "router" }>;
  const diags = graphDiagnostics.filter((diag) => diag.nodeId === id);
  const hasError = diags.some((diag) => diag.severity === "error");
  const hasWarning = diags.some((diag) => diag.severity === "warning");

  const branches = d.branches ?? [];
  const totalHandles = 2 + branches.length;

  return (
    <div className="relative">
      <Handle
        id="in"
        type="target"
        position={Position.Left}
        className="lumina-handle-traffic"
        title="Traffic in"
      />
      <NodeShell
        selected={selected}
        hasError={hasError}
        hasWarning={hasWarning}
        icon={Route}
        title={d.label || "Router"}
        badge={d.regionPreset}
      >
        <div className="text-muted-foreground">
          {d.rules.filter((r) => r.enabled).length} active rules
        </div>
        <div className="mt-1 space-y-1 border-t border-hairline pt-1.5 text-right text-[10px] text-muted-foreground">
          <div>Default</div>
          <div>Direct</div>
          {branches.map((b) => (
            <div key={b.id} className="truncate text-primary-strong">
              {b.label}
            </div>
          ))}
        </div>
      </NodeShell>
      {["default", "direct", ...branches.map((b) => `branch:${b.id}`)].map(
        (hid, idx) => {
          const pct = Math.round(((idx + 1) / (totalHandles + 1)) * 100);
          return (
            <Handle
              key={hid}
              id={hid}
              type="source"
              position={Position.Right}
              style={{ top: `${Math.max(22, Math.min(90, 42 + idx * (48 / Math.max(1, totalHandles))))}%` }}
              className="lumina-handle-traffic"
              title={`${hid} (${pct}%)`}
            />
          );
        }
      )}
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
        "h-full w-full rounded-xl border border-dashed transition-colors",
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
