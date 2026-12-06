import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  addEdge,
  Background,
  BackgroundVariant,
  Controls,
  MiniMap,
  ReactFlow,
  ReactFlowProvider,
  useEdgesState,
  useNodesState,
  useReactFlow,
  type Connection,
  type IsValidConnection,
} from "@xyflow/react";
import {
  AlertCircle,
  CheckCircle2,
  FolderSync,
  Frame,
  Layers,
  LayoutGrid,
  Network,
  Plus,
  RotateCcw,
  Route,
  Save,
  Server,
  Shield,
} from "lucide-react";
import {
  autoLayoutNodes,
  fromFlowState,
  toFlowEdges,
  toFlowNodes,
  type CanvasFlowEdge,
  type CanvasFlowNode,
} from "@/components/canvas/layout";
import { NodeInspector } from "@/components/canvas/NodeInspector";
import { CANVAS_NODE_TYPES } from "@/components/canvas/nodes";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { useLumina } from "@/store/useLuminaStore";
import type { GraphNodeData } from "@/types/lumina";

type BlockKind = GraphNodeData["kind"];

const BLOCK_ITEMS: {
  kind: BlockKind;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { kind: "setup", label: "Setup (Ports)", icon: Network },
  { kind: "group", label: "Group", icon: Layers },
  { kind: "subscription", label: "Subscription", icon: FolderSync },
  { kind: "server", label: "Single Server", icon: Server },
  { kind: "warp", label: "Cloudflare WARP", icon: Shield },
  { kind: "router", label: "Routing Rules", icon: Route },
  { kind: "frame", label: "Frame", icon: Frame },
];

function CanvasWorkspace() {
  const {
    graph,
    graphDiagnostics,
    saveGraph,
    resetGraph,
    setups,
    profiles,
    groups,
    showToast,
  } = useLumina();

  const reactFlow = useReactFlow<CanvasFlowNode, CanvasFlowEdge>();
  const [nodes, setNodes, onNodesChange] = useNodesState<CanvasFlowNode>(
    toFlowNodes(graph.nodes)
  );
  const [edges, setEdges, onEdgesChange] = useEdgesState<CanvasFlowEdge>(
    toFlowEdges(graph.edges)
  );
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  const [quickAddOpen, setQuickAddOpen] = useState(false);
  const lastMousePos = useRef<{ x: number; y: number }>({ x: 320, y: 200 });

  // Sync from store when graph is reset or loaded initially
  const lastVersionRef = useRef<string>("");
  useEffect(() => {
    const sig = `${graph.nodes.length}:${graph.edges.length}:${graph.nodes.map((n) => n.id).join(",")}`;
    if (!dirty && sig !== lastVersionRef.current) {
      lastVersionRef.current = sig;
      setNodes(toFlowNodes(graph.nodes));
      setEdges(toFlowEdges(graph.edges));
    }
  }, [graph, dirty, setNodes, setEdges]);

  const selectedNode = useMemo(
    () => nodes.find((n) => n.id === selectedNodeId) ?? null,
    [nodes, selectedNodeId]
  );

  const createBlockData = useCallback(
    (kind: BlockKind): GraphNodeData => {
      switch (kind) {
        case "setup":
          return {
            kind: "setup",
            setupId: setups[0]?.id ?? "",
            label: null,
          };
        case "group":
          return {
            kind: "group",
            groupId: null,
            name: `Group ${groups.length + 1}`,
            groupKind: "urlTest",
            activeFingerprint: null,
          };
        case "subscription":
          return {
            kind: "subscription",
            profileId: profiles[0]?.id ?? "",
            selectionMode: "auto",
          };
        case "server": {
          const p = profiles[0];
          const first = p?.nodes[0];
          return {
            kind: "server",
            profileId: p?.id ?? "",
            fingerprint: first?.id ?? "",
            label: first?.name ?? null,
          };
        }
        case "warp":
          return {
            kind: "warp",
            label: "Cloudflare WARP",
            endpointHost: null,
            endpointPort: null,
            mtu: null,
          };
        case "router":
          return {
            kind: "router",
            label: "Router",
            regionPreset: "bypassLan",
            bypassLan: true,
            rules: [],
            branches: [],
          };
        case "frame":
          return {
            kind: "frame",
            label: "Frame",
            note: null,
            tone: null,
          };
      }
    },
    [setups, profiles, groups.length]
  );

  const addBlock = useCallback(
    (kind: BlockKind, position?: { x: number; y: number }) => {
      const id = `${kind}-${Date.now().toString(36)}`;
      const pos =
        position ??
        reactFlow.screenToFlowPosition({
          x: window.innerWidth / 2 - 100,
          y: window.innerHeight / 2 - 40,
        });
      const data = createBlockData(kind);
      const newNode: CanvasFlowNode = {
        id,
        type: kind,
        position: {
          x: Math.round(pos.x / 16) * 16,
          y: Math.round(pos.y / 16) * 16,
        },
        data: data as GraphNodeData & Record<string, unknown>,
        ...(kind === "frame"
          ? { style: { width: 520, height: 280 }, zIndex: -1 }
          : {}),
      };
      setNodes((nds) =>
        kind === "frame" ? [newNode, ...nds] : [...nds, newNode]
      );
      setSelectedNodeId(id);
      setDirty(true);
      setQuickAddOpen(false);
    },
    [createBlockData, reactFlow, setNodes]
  );

  const isValidConnection: IsValidConnection<CanvasFlowEdge> = useCallback(
    (conn) => {
      if (!conn.source || !conn.target || conn.source === conn.target) {
        return false;
      }
      const src = nodes.find((n) => n.id === conn.source);
      const dst = nodes.find((n) => n.id === conn.target);
      if (!src || !dst) return false;
      if (src.type === "frame" || dst.type === "frame") return false;

      const isMember =
        conn.sourceHandle === "pool" || conn.targetHandle === "members";
      if (isMember) {
        return (
          conn.sourceHandle === "pool" &&
          conn.targetHandle === "members" &&
          dst.type === "group" &&
          src.type !== "setup" &&
          src.type !== "router"
        );
      }

      // Traffic edge
      return conn.targetHandle === "in" && dst.type !== "setup";
    },
    [nodes]
  );

  const onConnect = useCallback(
    (params: Connection) => {
      const isMember =
        params.sourceHandle === "pool" && params.targetHandle === "members";
      const kind = isMember ? "member" : "traffic";
      const newEdge: CanvasFlowEdge = {
        id: `e-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
        source: params.source,
        sourceHandle: params.sourceHandle,
        target: params.target,
        targetHandle: params.targetHandle,
        type: "smoothstep",
        animated: kind === "traffic",
        className:
          kind === "member" ? "lumina-edge-member" : "lumina-edge-traffic",
        data: { kind },
      };
      setEdges((eds) => addEdge(newEdge, eds));
      setDirty(true);
    },
    [setEdges]
  );

  const handleSave = useCallback(
    async (apply = true) => {
      setSaving(true);
      try {
        const nextGraph = fromFlowState(nodes, edges, graph.version || 1);
        const res = await saveGraph(nextGraph, apply);
        setDirty(false);
        const errCount = res.diagnostics.filter(
          (d) => d.severity === "error"
        ).length;
        if (errCount > 0) {
          showToast(
            `Saved with ${errCount} error(s) — check Diagnostics`,
            "error"
          );
        } else {
          showToast(
            apply ? "Canvas saved & applied to active setups" : "Canvas saved",
            "success"
          );
        }
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        setSaving(false);
      }
    },
    [nodes, edges, graph.version, saveGraph, showToast]
  );

  const handleReset = useCallback(async () => {
    setConfirmReset(false);
    setSaving(true);
    try {
      const res = await resetGraph();
      setNodes(toFlowNodes(res.graph.nodes));
      setEdges(toFlowEdges(res.graph.edges));
      setSelectedNodeId(null);
      setDirty(false);
      showToast("Canvas reset from Setups & Groups", "info");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setSaving(false);
    }
  }, [resetGraph, setNodes, setEdges, showToast]);

  const handleAutoLayout = useCallback(() => {
    setNodes((nds) => autoLayoutNodes(nds, edges));
    setDirty(true);
    setTimeout(() => void reactFlow.fitView({ padding: 0.16 }), 30);
  }, [edges, reactFlow, setNodes]);

  // Keyboard shortcuts: Ctrl/Cmd+S to save, Shift+A to open quick-add
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable);

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void handleSave(true);
        return;
      }
      if (!inInput && e.shiftKey && e.key.toUpperCase() === "A") {
        e.preventDefault();
        setQuickAddOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleSave]);

  const handleNodeDragStop = useCallback(
    (_: unknown, dragged: CanvasFlowNode) => {
      setDirty(true);
      if (dragged.type === "frame") return;

      // Compute absolute position of dragged node
      const parent = dragged.parentId
        ? nodes.find((n) => n.id === dragged.parentId)
        : undefined;
      const absX = dragged.position.x + (parent?.position.x ?? 0);
      const absY = dragged.position.y + (parent?.position.y ?? 0);

      const targetFrame = nodes.find((n) => {
        if (n.type !== "frame" || n.id === dragged.id) return false;
        const w =
          typeof n.measured?.width === "number"
            ? n.measured.width
            : typeof n.style?.width === "number"
              ? n.style.width
              : 520;
        const h =
          typeof n.measured?.height === "number"
            ? n.measured.height
            : typeof n.style?.height === "number"
              ? n.style.height
              : 280;
        return (
          absX >= n.position.x &&
          absX <= n.position.x + w &&
          absY >= n.position.y &&
          absY <= n.position.y + h
        );
      });

      if (targetFrame && dragged.parentId !== targetFrame.id) {
        setNodes((nds) =>
          nds.map((n) =>
            n.id === dragged.id
              ? {
                  ...n,
                  parentId: targetFrame.id,
                  position: {
                    x: absX - targetFrame.position.x,
                    y: absY - targetFrame.position.y,
                  },
                }
              : n
          )
        );
      } else if (!targetFrame && dragged.parentId) {
        setNodes((nds) =>
          nds.map((n) =>
            n.id === dragged.id
              ? {
                  ...n,
                  parentId: undefined,
                  position: { x: absX, y: absY },
                }
              : n
          )
        );
      }
    },
    [nodes, setNodes]
  );

  const errorCount = graphDiagnostics.filter(
    (d) => d.severity === "error"
  ).length;
  const warningCount = graphDiagnostics.filter(
    (d) => d.severity === "warning"
  ).length;

  return (
    <div
      className="relative flex h-full w-full overflow-hidden bg-canvas"
      onMouseMove={(e) => {
        lastMousePos.current = { x: e.clientX, y: e.clientY };
      }}
    >
      <div className="relative min-w-0 flex-1">
        <ReactFlow
          nodes={nodes}
          edges={edges}
          nodeTypes={CANVAS_NODE_TYPES}
          onNodesChange={onNodesChange}
          onEdgesChange={onEdgesChange}
          onNodesDelete={() => setDirty(true)}
          onEdgesDelete={() => setDirty(true)}
          onConnect={onConnect}
          isValidConnection={isValidConnection}
          onNodeClick={(_, n) => setSelectedNodeId(n.id)}
          onPaneClick={() => setSelectedNodeId(null)}
          onNodeDragStop={handleNodeDragStop}
          fitView
          fitViewOptions={{ padding: 0.2 }}
          snapToGrid
          snapGrid={[16, 16]}
          deleteKeyCode={["Backspace", "Delete"]}
          proOptions={{ hideAttribution: true }}
        >
          <Background variant={BackgroundVariant.Dots} gap={16} size={1.2} />
          <Controls />
          <MiniMap pannable zoomable />
        </ReactFlow>

        {/* Floating top toolbar */}
        <div className="pointer-events-none absolute top-3 right-3 left-3 z-10 flex flex-wrap items-center justify-between gap-2">
          <div className="pointer-events-auto flex items-center gap-1.5 rounded-lg border border-hairline bg-card/95 p-1.5 shadow-sm backdrop-blur">
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button size="sm" variant="default">
                  <Plus className="mr-1.5 size-3.5" />
                  Add block
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start">
                {BLOCK_ITEMS.map((item) => (
                  <DropdownMenuItem
                    key={item.kind}
                    onClick={() => addBlock(item.kind)}
                  >
                    <item.icon className="mr-2 size-4 text-primary-strong" />
                    {item.label}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>

            <Button size="sm" variant="outline" onClick={handleAutoLayout}>
              <LayoutGrid className="mr-1.5 size-3.5" />
              Auto-layout
            </Button>

            <Button
              size="sm"
              variant="outline"
              onClick={() => setConfirmReset(true)}
            >
              <RotateCcw className="mr-1.5 size-3.5" />
              Reset
            </Button>
          </div>

          <div className="pointer-events-auto flex items-center gap-2 rounded-lg border border-hairline bg-card/95 p-1.5 shadow-sm backdrop-blur">
            <Popover>
              <PopoverTrigger asChild>
                <Button
                  size="sm"
                  variant="ghost"
                  className={
                    errorCount > 0
                      ? "text-danger"
                      : warningCount > 0
                        ? "text-warning"
                        : "text-success"
                  }
                >
                  {errorCount > 0 || warningCount > 0 ? (
                    <AlertCircle className="mr-1.5 size-3.5" />
                  ) : (
                    <CheckCircle2 className="mr-1.5 size-3.5" />
                  )}
                  {errorCount > 0
                    ? `${errorCount} error(s)`
                    : warningCount > 0
                      ? `${warningCount} warning(s)`
                      : "Valid"}
                </Button>
              </PopoverTrigger>
              <PopoverContent align="end" className="w-80 space-y-2">
                <div className="text-xs font-semibold">Graph Diagnostics</div>
                {graphDiagnostics.length === 0 ? (
                  <div className="text-xs text-muted-foreground">
                    All wired paths are valid.
                  </div>
                ) : (
                  <div className="max-h-56 space-y-1.5 overflow-y-auto">
                    {graphDiagnostics.map((diag, i) => (
                      <button
                        key={i}
                        type="button"
                        onClick={() => {
                          if (diag.nodeId) {
                            setSelectedNodeId(diag.nodeId);
                          }
                        }}
                        className="block w-full rounded border border-hairline p-2 text-left text-xs hover:bg-accent"
                      >
                        <span
                          className={
                            diag.severity === "error"
                              ? "font-medium text-danger"
                              : "font-medium text-warning"
                          }
                        >
                          {diag.severity.toUpperCase()}:{" "}
                        </span>
                        <span>{diag.message}</span>
                      </button>
                    ))}
                  </div>
                )}
              </PopoverContent>
            </Popover>

            <Button
              size="sm"
              variant={dirty ? "default" : "outline"}
              disabled={saving}
              onClick={() => void handleSave(true)}
            >
              <Save className="mr-1.5 size-3.5" />
              {saving ? "Saving..." : dirty ? "Save & Apply *" : "Save & Apply"}
            </Button>
          </div>
        </div>

        {/* Blender-style Shift+A Quick-Add palette */}
        {quickAddOpen ? (
          <div
            className="absolute z-20 w-52 rounded-lg border border-hairline bg-popover p-1.5 text-popover-foreground shadow-lg"
            style={{
              left: Math.max(16, Math.min(lastMousePos.current.x - 280, 720)),
              top: Math.max(64, Math.min(lastMousePos.current.y - 40, 480)),
            }}
          >
            <div className="px-2 py-1 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              Add block (Shift+A)
            </div>
            {BLOCK_ITEMS.map((item) => (
              <button
                key={item.kind}
                type="button"
                onClick={() =>
                  addBlock(
                    item.kind,
                    reactFlow.screenToFlowPosition(lastMousePos.current)
                  )
                }
                className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-accent"
              >
                <item.icon className="size-3.5 text-primary-strong" />
                <span>{item.label}</span>
              </button>
            ))}
          </div>
        ) : null}
      </div>

      {selectedNode ? (
        <NodeInspector
          node={selectedNode}
          onUpdateData={(nid, nextData) => {
            setNodes((nds) =>
              nds.map((n) =>
                n.id === nid
                  ? {
                      ...n,
                      data: nextData as GraphNodeData & Record<string, unknown>,
                    }
                  : n
              )
            );
            setDirty(true);
          }}
          onDetachFrame={(nid) => {
            setNodes((nds) =>
              nds.map((n) => {
                if (n.id !== nid || !n.parentId) return n;
                const parent = nds.find((p) => p.id === n.parentId);
                return {
                  ...n,
                  parentId: undefined,
                  position: {
                    x: n.position.x + (parent?.position.x ?? 0),
                    y: n.position.y + (parent?.position.y ?? 0),
                  },
                };
              })
            );
            setDirty(true);
          }}
          onDuplicate={(nid) => {
            const orig = nodes.find((n) => n.id === nid);
            if (!orig) return;
            const copyId = `${orig.type}-${Date.now().toString(36)}`;
            const copy: CanvasFlowNode = {
              ...orig,
              id: copyId,
              selected: false,
              position: { x: orig.position.x + 32, y: orig.position.y + 32 },
            };
            setNodes((nds) => [...nds, copy]);
            setSelectedNodeId(copyId);
            setDirty(true);
          }}
          onDelete={(nid) => {
            setNodes((nds) =>
              nds
                .filter((n) => n.id !== nid)
                .map((n) =>
                  n.parentId === nid ? { ...n, parentId: undefined } : n
                )
            );
            setEdges((eds) =>
              eds.filter((e) => e.source !== nid && e.target !== nid)
            );
            setSelectedNodeId(null);
            setDirty(true);
          }}
          onClose={() => setSelectedNodeId(null)}
        />
      ) : null}

      <AlertDialog open={confirmReset} onOpenChange={setConfirmReset}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Reset routing canvas?</AlertDialogTitle>
            <AlertDialogDescription>
              This rebuilds the canvas layout from your current Setups, Groups,
              and Profiles. Unsaved custom chains will be replaced.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction onClick={() => void handleReset()}>
              Reset canvas
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

export function CanvasPage() {
  return (
    <ReactFlowProvider>
      <CanvasWorkspace />
    </ReactFlowProvider>
  );
}
