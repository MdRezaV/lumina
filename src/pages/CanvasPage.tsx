import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import "@xyflow/react/dist/style.css";
import {
  addEdge,
  Controls,
  MiniMap,
  ReactFlow,
  ReactFlowProvider,
  useEdgesState,
  useNodesState,
  useReactFlow,
  type Connection,
  type DefaultEdgeOptions,
  type FitViewOptions,
  type IsValidConnection,
} from "@xyflow/react";
import {
  Activity,
  AlertCircle,
  Ban,
  CheckCircle2,
  ChevronDown,
  Download,
  FolderSync,
  Frame,
  GitFork,
  Globe,
  Layers,
  LayoutGrid,
  Map as MapIcon,
  MoreHorizontal,
  Network,
  Plus,
  Redo2,
  RotateCcw,
  Route,
  Save,
  Server,
  Shield,
  Sparkles,
  Undo2,
  Upload,
} from "lucide-react";
import { CanvasProvider, type CanvasContextValue } from "@/components/canvas/CanvasContext";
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
import { PageHeader } from "@/components/PageHeader";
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
import { api } from "@/lib/tauri";
import { useLumina } from "@/store/useLuminaStore";
import type { GraphDiagnostic, GraphNodeData } from "@/types/lumina";

type BlockKind = GraphNodeData["kind"];

const FIT_VIEW_OPTIONS: FitViewOptions<CanvasFlowNode> = {
  padding: 0.24,
  maxZoom: 1,
  minZoom: 0.5,
};
const SNAP_GRID: [number, number] = [16, 16];
const DELETE_KEYS = ["Backspace", "Delete"];
const PRO_OPTIONS = { hideAttribution: true };
const DEFAULT_EDGE_OPTIONS: DefaultEdgeOptions = {
  type: "default",
  animated: false,
};

const EXIT_ITEMS: {
  kind: BlockKind;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { kind: "group", label: "Group", icon: Layers },
  { kind: "subscription", label: "Profile / Subscription", icon: FolderSync },
  { kind: "server", label: "Single Config / Server", icon: Server },
  { kind: "warp", label: "Cloudflare WARP", icon: Shield },
];

const ALL_BLOCK_ITEMS: {
  kind: BlockKind;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { kind: "setup", label: "Input (IP & Ports)", icon: Network },
  ...EXIT_ITEMS,
  { kind: "router", label: "Router (Split Rules)", icon: Route },
  { kind: "balancer", label: "Balancer (Round-robin / Strategy)", icon: GitFork },
  { kind: "dns", label: "DNS (Custom / Fake-IP)", icon: Globe },
  { kind: "block", label: "Block / Sinkhole", icon: Ban },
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
    settings,
    createGroup,
    deleteGroup,
    saveGroupPolicy,
    runGroupPolicy,
    startGroupSpeedTest,
    updateProfileSubscription,
    refreshSetups,
    deleteSetup,
    connectSetup,
    disconnectSetup,
    showToast,
  } = useLumina();

  const advancedSetups = useMemo(
    () => setups.filter((s) => !s.default),
    [setups]
  );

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
  const [showMiniMap, setShowMiniMap] = useState(false);
  const [liveOverlay, setLiveOverlay] = useState(true);
  const [canUndo, setCanUndo] = useState(false);
  const [canRedo, setCanRedo] = useState(false);
  const historyPastRef = useRef<{ nodes: CanvasFlowNode[]; edges: CanvasFlowEdge[] }[]>([]);
  const historyFutureRef = useRef<{ nodes: CanvasFlowNode[]; edges: CanvasFlowEdge[] }[]>([]);
  const importInputRef = useRef<HTMLInputElement | null>(null);
  const [updatingProfileIds, setUpdatingProfileIds] = useState<Set<string>>(
    () => new Set()
  );
  const [contextMenu, setContextMenu] = useState<{
    screenX: number;
    screenY: number;
  } | null>(null);
  const paneRef = useRef<HTMLDivElement | null>(null);
  const snappingViewportRef = useRef(false);

  const handleMoveEnd = useCallback(
    (_: unknown, vp: { x: number; y: number; zoom: number }) => {
      if (snappingViewportRef.current) {
        snappingViewportRef.current = false;
        return;
      }
      const nextX = Math.round(vp.x);
      const nextY = Math.round(vp.y);
      const nextZoom =
        vp.zoom >= 0.96 ? 1 : Math.round(vp.zoom * 20) / 20;

      if (nextX !== vp.x || nextY !== vp.y || nextZoom !== vp.zoom) {
        snappingViewportRef.current = true;
        void reactFlow.setViewport(
          { x: nextX, y: nextY, zoom: nextZoom },
          { duration: 0 }
        );
      }

      // Force WebKitGTK TextureMapper to discard stale low-res tiles after wheel zoom
      requestAnimationFrame(() => {
        const nodesLayer = paneRef.current?.querySelector(
          ".react-flow__nodes"
        ) as HTMLElement | null;
        if (nodesLayer) {
          nodesLayer.style.willChange = "transform";
          void nodesLayer.offsetHeight;
          requestAnimationFrame(() => {
            nodesLayer.style.willChange = "auto";
          });
        }
      });
    },
    [reactFlow]
  );

  // Sync from store when graph is reset or loaded initially
  const lastVersionRef = useRef<string>("");
  useEffect(() => {
    const sig = `${JSON.stringify(graph.nodes)}|${JSON.stringify(graph.edges)}`;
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

  const pushHistory = useCallback(() => {
    const snap = {
      nodes: reactFlow.getNodes().map((n) => ({ ...n, data: { ...n.data } })),
      edges: reactFlow.getEdges().map((e) => ({ ...e })),
    };
    historyPastRef.current = [...historyPastRef.current.slice(-39), snap];
    historyFutureRef.current = [];
    setCanUndo(true);
    setCanRedo(false);
  }, [reactFlow]);

  const handleUndo = useCallback(() => {
    const prev = historyPastRef.current.pop();
    if (!prev) return;
    const cur = {
      nodes: reactFlow.getNodes().map((n) => ({ ...n, data: { ...n.data } })),
      edges: reactFlow.getEdges().map((e) => ({ ...e })),
    };
    historyFutureRef.current = [...historyFutureRef.current, cur];
    setNodes(prev.nodes);
    setEdges(prev.edges);
    setCanUndo(historyPastRef.current.length > 0);
    setCanRedo(true);
    setDirty(true);
  }, [reactFlow, setNodes, setEdges]);

  const handleRedo = useCallback(() => {
    const next = historyFutureRef.current.pop();
    if (!next) return;
    const cur = {
      nodes: reactFlow.getNodes().map((n) => ({ ...n, data: { ...n.data } })),
      edges: reactFlow.getEdges().map((e) => ({ ...e })),
    };
    historyPastRef.current = [...historyPastRef.current, cur];
    setNodes(next.nodes);
    setEdges(next.edges);
    setCanUndo(true);
    setCanRedo(historyFutureRef.current.length > 0);
    setDirty(true);
  }, [reactFlow, setNodes, setEdges]);

  const onPatchNodeData = useCallback(
    (nodeId: string, nextData: GraphNodeData) => {
      pushHistory();
      setNodes((nds) =>
        nds.map((n) =>
          n.id === nodeId
            ? {
                ...n,
                data: nextData as GraphNodeData & Record<string, unknown>,
              }
            : n
        )
      );
      setDirty(true);
    },
    [pushHistory, setNodes]
  );

  const onToggleFrameCollapse = useCallback(
    (frameId: string) => {
      pushHistory();
      setNodes((nds) => {
        const frame = nds.find((n) => n.id === frameId);
        if (!frame || frame.data.kind !== "frame") return nds;
        const nextCollapsed = !Boolean(frame.data.collapsed);
        return nds.map((n) => {
          if (n.id === frameId && n.data.kind === "frame") {
            return {
              ...n,
              data: { ...n.data, collapsed: nextCollapsed },
              style: {
                ...n.style,
                width: nextCollapsed ? 300 : 640,
                height: nextCollapsed ? 56 : 320,
              },
            };
          }
          if (n.parentId === frameId) {
            return { ...n, hidden: nextCollapsed };
          }
          return n;
        });
      });
      setDirty(true);
    },
    [pushHistory, setNodes]
  );

  const onCopyEndpoint = useCallback(
    (endpoint: string) => {
      void navigator.clipboard.writeText(endpoint);
      showToast(`Copied ${endpoint}`, "info");
    },
    [showToast]
  );

  const onUpdateProfile = useCallback(
    async (profileId: string) => {
      setUpdatingProfileIds((prev) => {
        if (prev.has(profileId)) return prev;
        const next = new Set(prev);
        next.add(profileId);
        return next;
      });
      try {
        await updateProfileSubscription(profileId);
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        setUpdatingProfileIds((prev) => {
          const next = new Set(prev);
          next.delete(profileId);
          return next;
        });
      }
    },
    [showToast, updateProfileSubscription]
  );

  const { activeSetupIds, activeNodeIds, activeEdgeIds, frameChildCounts } = useMemo(() => {
    const connectedSetups = new Set(
      setups.filter((s) => s.status === "connected").map((s) => s.id)
    );
    const activeNodes = new Set<string>();
    const activeEdges = new Set<string>();
    const childCounts = new Map<string, number>();

    const outByNode = new Map<string, CanvasFlowEdge[]>();
    for (const e of edges) {
      if ((e.data?.kind ?? "traffic") === "traffic") {
        const list = outByNode.get(e.source) ?? [];
        list.push(e);
        outByNode.set(e.source, list);
      }
    }

    const queue: string[] = [];
    for (const n of nodes) {
      if (n.parentId) {
        childCounts.set(n.parentId, (childCounts.get(n.parentId) ?? 0) + 1);
      }
      if (n.data.kind === "setup" && connectedSetups.has(n.data.setupId)) {
        activeNodes.add(n.id);
        queue.push(n.id);
      }
    }

    while (queue.length > 0) {
      const cur = queue.shift()!;
      for (const edge of outByNode.get(cur) ?? []) {
        activeEdges.add(edge.id);
        if (!activeNodes.has(edge.target)) {
          activeNodes.add(edge.target);
          queue.push(edge.target);
        }
      }
    }

    return {
      activeSetupIds: connectedSetups,
      activeNodeIds: activeNodes,
      activeEdgeIds: activeEdges,
      frameChildCounts: childCounts,
    };
  }, [setups, nodes, edges]);

  const displayEdges = useMemo(() => {
    const hiddenNodeIds = new Set(nodes.filter((n) => n.hidden).map((n) => n.id));
    return edges.map((e) => ({
      ...e,
      hidden: hiddenNodeIds.has(e.source) || hiddenNodeIds.has(e.target),
      animated:
        !settings.disableAnimations &&
        !settings.lowPowerMode &&
        liveOverlay &&
        activeEdgeIds.has(e.id),
    }));
  }, [edges, nodes, liveOverlay, activeEdgeIds]);

  const canvasContextValue = useMemo<CanvasContextValue>(() => {
    const setupsById = new Map(setups.map((s) => [s.id, s]));
    const profilesById = new Map(profiles.map((p) => [p.id, p]));
    const groupsById = new Map(groups.map((g) => [g.group.id, g]));
    const diagnosticsByNodeId = new Map<string, GraphDiagnostic[]>();
    for (const d of graphDiagnostics) {
      if (!d.nodeId) continue;
      const list = diagnosticsByNodeId.get(d.nodeId);
      if (list) list.push(d);
      else diagnosticsByNodeId.set(d.nodeId, [d]);
    }
    return {
      setupsById,
      profilesById,
      groupsById,
      profilesList: profiles,
      warpReady: Boolean(settings.warpConfig),
      defaultWarpHost: settings.warpConfig?.endpointHost ?? "162.159.192.1",
      defaultWarpPort: settings.warpConfig?.endpointPort ?? 2408,
      updatingProfileIds,
      diagnosticsByNodeId,
      liveOverlay,
      activeSetupIds,
      activeNodeIds,
      frameChildCounts,
      onToggleFrameCollapse,
      onPatchNodeData,
      onConnectSetup: (id) => void connectSetup(id),
      onDisconnectSetup: (id) => void disconnectSetup(id),
      onRunGroupPolicy: (id) => {
        const gv = groups.find((g) => g.group.id === id);
        const policy = gv?.group.auto;
        if (policy && (policy.pick === "speed" || policy.pick === "uploadSpeed")) {
          const dir =
            policy.pick === "uploadSpeed"
              ? policy.speedTestDirection === "download"
                ? "upload"
                : policy.speedTestDirection
              : policy.speedTestDirection === "upload"
                ? "download"
                : policy.speedTestDirection;
          void startGroupSpeedTest(
            id,
            dir,
            policy.speedTestSizeMb,
            policy.speedTestLimit
          );
        } else {
          void runGroupPolicy(id, false);
        }
      },
      onUpdateProfile: (id) => void onUpdateProfile(id),
      onCopyEndpoint,
    };
  }, [
    setups,
    profiles,
    groups,
    settings.warpConfig,
    updatingProfileIds,
    graphDiagnostics,
    onPatchNodeData,
    connectSetup,
    disconnectSetup,
    runGroupPolicy,
    startGroupSpeedTest,
    onUpdateProfile,
    onCopyEndpoint,
  ]);

  const createBlockData = useCallback(
    async (kind: BlockKind): Promise<GraphNodeData> => {
      switch (kind) {
        case "setup": {
          const idx = advancedSetups.length + 1;
          const created = await api.createSetup(`Input ${idx}`);
          await refreshSetups();
          return {
            kind: "setup",
            setupId: created.id,
            label: created.name,
            listenHost: created.listenHost,
            mixedPort: created.mixedPort,
            httpPort: created.httpPort,
          };
        }
        case "group": {
          const existingNames = new Set(
            groups.map((g) => g.group.name.trim().toLowerCase())
          );
          let idx = groups.length + 1;
          while (existingNames.has(`group ${idx}`)) {
            idx += 1;
          }
          const created = await createGroup(`Group ${idx}`, "urlTest", []);
          return {
            kind: "group",
            groupId: created.group.id,
            name: created.group.name,
            groupKind: created.group.kind,
            activeFingerprint: created.group.activeFingerprint ?? null,
          };
        }
        case "subscription":
          return {
            kind: "subscription",
            profileId: profiles[0]?.id ?? "",
            selectionMode: "auto",
            activeNodeId: profiles[0]?.activeNodeId ?? null,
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
        case "balancer":
          return {
            kind: "balancer",
            label: "Balancer",
            strategy: "roundRobin",
            intervalSecs: null,
            toleranceMs: null,
          };
        case "frame":
          return {
            kind: "frame",
            label: "Frame",
            note: null,
            tone: null,
            collapsed: false,
          };
        case "block":
          return {
            kind: "block",
            label: "Ad / Sinkhole Block",
            response: "reject",
          };
        case "dns":
          return {
            kind: "dns",
            label: "Custom DNS",
            remoteDns: "https://1.1.1.1/dns-query",
            directDns: "1.1.1.1",
            fakeIp: false,
          };
      }
    },
    [advancedSetups.length, createGroup, refreshSetups, profiles, groups]
  );

  const addBlock = useCallback(
    async (kind: BlockKind, screenPos?: { x: number; y: number }) => {
      try {
        pushHistory();
        const id = `${kind}-${crypto.randomUUID().slice(0, 8)}`;
        const flowPos = reactFlow.screenToFlowPosition(
          screenPos ?? {
            x: window.innerWidth / 2 - 120,
            y: window.innerHeight / 2 - 40,
          }
        );
        const data = await createBlockData(kind);
        const newNode: CanvasFlowNode = {
          id,
          type: `lumina_${kind}`,
          position: {
            x: Math.round(flowPos.x / 16) * 16,
            y: Math.round(flowPos.y / 16) * 16,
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
        setContextMenu(null);
        requestAnimationFrame(() => {
          const nodesLayer = paneRef.current?.querySelector(
            ".react-flow__nodes"
          ) as HTMLElement | null;
          if (nodesLayer) {
            nodesLayer.style.willChange = "transform";
            void nodesLayer.offsetHeight;
            requestAnimationFrame(() => {
              nodesLayer.style.willChange = "auto";
            });
          }
        });
      } catch (err) {
        showToast(String(err), "error");
      }
    },
    [createBlockData, reactFlow, setNodes, showToast]
  );

  const isValidConnection: IsValidConnection<CanvasFlowEdge> = useCallback(
    (conn) => {
      if (!conn.source || !conn.target || conn.source === conn.target) {
        return false;
      }
      const curNodes = reactFlow.getNodes();
      const src = curNodes.find((n) => n.id === conn.source);
      const dst = curNodes.find((n) => n.id === conn.target);
      if (!src || !dst) return false;
      const srcKind = src.data.kind;
      const dstKind = dst.data.kind;
      if (srcKind === "frame" || dstKind === "frame") return false;

      const curEdges = reactFlow.getEdges();
      const srcHandle = conn.sourceHandle ?? "";
      const dstHandle = conn.targetHandle ?? "";
      const duplicate = curEdges.some(
        (e) =>
          e.source === conn.source &&
          (e.sourceHandle ?? "") === srcHandle &&
          e.target === conn.target &&
          (e.targetHandle ?? "") === dstHandle
      );
      if (duplicate) return false;

      const isMember =
        conn.sourceHandle === "pool" || conn.targetHandle === "members";
      if (isMember) {
        return (
          conn.sourceHandle === "pool" &&
          conn.targetHandle === "members" &&
          dstKind === "group" &&
          srcKind !== "setup" &&
          srcKind !== "router" &&
          srcKind !== "balancer"
        );
      }

      if (
        conn.targetHandle !== "in" ||
        dstKind === "setup" ||
        srcKind === "subscription" ||
        dstKind === "subscription"
      ) {
        return false;
      }

      // Single outgoing traffic connection per output socket (except Balancer fan-out).
      if (srcKind !== "balancer") {
        const effSrcHandle = srcHandle || "out";
        const alreadyWired = curEdges.some(
          (e) =>
            (e.data?.kind ?? "traffic") === "traffic" &&
            e.source === conn.source &&
            (e.sourceHandle || "out") === effSrcHandle
        );
        if (alreadyWired) return false;
      }

      return true;
    },
    [reactFlow]
  );

  const onConnect = useCallback(
    (params: Connection) => {
      pushHistory();
      const isMember =
        params.sourceHandle === "pool" && params.targetHandle === "members";
      const kind = isMember ? "member" : "traffic";
      const newEdge: CanvasFlowEdge = {
        id: `e-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
        source: params.source,
        sourceHandle: params.sourceHandle,
        target: params.target,
        targetHandle: params.targetHandle,
        type: "default",
        animated: false,
        className:
          kind === "member" ? "lumina-edge-member" : "lumina-edge-traffic",
        data: { kind },
      };
      setEdges((eds) => addEdge(newEdge, eds));
      setDirty(true);
    },
    [setEdges]
  );

  const cleanupDeletedNodes = useCallback(
    (deletedNodes: CanvasFlowNode[], remainingNodes: CanvasFlowNode[]) => {
      const remainingSetupIds = new Set(
        remainingNodes
          .filter((n) => n.data.kind === "setup")
          .map((n) => (n.data as Extract<GraphNodeData, { kind: "setup" }>).setupId)
      );
      const setupsToDelete = new Set<string>();
      const remainingGroupIds = new Set(
        remainingNodes
          .filter((n) => n.data.kind === "group")
          .map((n) => (n.data as Extract<GraphNodeData, { kind: "group" }>).groupId)
          .filter((id): id is string => Boolean(id))
      );
      const groupsToDelete = new Set<string>();

      for (const dn of deletedNodes) {
        if (dn.data.kind === "setup") {
          const sid = (dn.data as Extract<GraphNodeData, { kind: "setup" }>).setupId;
          if (sid && !remainingSetupIds.has(sid)) {
            setupsToDelete.add(sid);
          }
        } else if (dn.data.kind === "group") {
          const gid = (dn.data as Extract<GraphNodeData, { kind: "group" }>).groupId;
          if (gid && !remainingGroupIds.has(gid)) {
            groupsToDelete.add(gid);
          }
        }
      }
      for (const sid of setupsToDelete) {
        if (setups.some((s) => s.id === sid && !s.default)) {
          void deleteSetup(sid).catch((err) => showToast(String(err), "error"));
        }
      }
      const defaultSetupGroupId = setups.find((s) => s.default)?.groupId;
      for (const gid of groupsToDelete) {
        if (gid !== defaultSetupGroupId && groups.some((g) => g.group.id === gid)) {
          void deleteGroup(gid).catch((err) => showToast(String(err), "error"));
        }
      }
    },
    [deleteGroup, deleteSetup, groups, setups, showToast]
  );

  const handleSave = useCallback(
    async (apply = true) => {
      setSaving(true);
      try {
        const nextGraph = fromFlowState(
          reactFlow.getNodes(),
          reactFlow.getEdges(),
          graph.version || 1
        );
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
            apply ? "Setups saved & applied" : "Setups saved",
            "success"
          );
        }
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        setSaving(false);
      }
    },
    [reactFlow, graph.version, saveGraph, showToast]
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
      showToast("Setups canvas reset", "info");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setSaving(false);
    }
  }, [resetGraph, setNodes, setEdges, showToast]);

  const fitViewTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(
    () => () => {
      if (fitViewTimerRef.current !== null) {
        clearTimeout(fitViewTimerRef.current);
        fitViewTimerRef.current = null;
      }
    },
    []
  );

  const handleAutoLayout = useCallback(() => {
    pushHistory();
    setNodes((nds) => autoLayoutNodes(nds, reactFlow.getEdges()));
    setDirty(true);
    if (fitViewTimerRef.current !== null) {
      clearTimeout(fitViewTimerRef.current);
    }
    fitViewTimerRef.current = setTimeout(() => {
      fitViewTimerRef.current = null;
      void reactFlow.fitView(FIT_VIEW_OPTIONS);
    }, 30);
  }, [pushHistory, reactFlow, setNodes]);

  const applyTemplate = useCallback(
    async (
      templateId: "streaming" | "doubleHop" | "failover" | "adblockDns"
    ) => {
      try {
        const nextPort = 12440 + advancedSetups.length * 2;
        const labelMap: Record<typeof templateId, string> = {
          streaming: "Streaming Unblocker",
          doubleHop: "Double-Hop Privacy",
          failover: "Failover Multi-Sub",
          adblockDns: "Ad-Block + Split DNS",
        };
        const createdSetup = await api.createSetup(
          labelMap[templateId],
          nextPort,
          nextPort + 1
        );
        await refreshSetups();

        pushHistory();
        const uid = () => crypto.randomUUID().slice(0, 8);
        const frameId = `frame-${uid()}`;
        const setupNodeId = `setup-${uid()}`;
        const firstProfileId = profiles[0]?.id ?? "";
        const firstGroup = groups[0]?.group;

        const newNodes: CanvasFlowNode[] = [
          {
            id: frameId,
            type: "lumina_frame",
            position: { x: 64, y: 64 },
            style: { width: 920, height: 320 },
            zIndex: -1,
            data: {
              kind: "frame",
              label: labelMap[templateId],
              note: `SOCKS :${nextPort}`,
              tone: "primary",
              collapsed: false,
            },
          },
          {
            id: setupNodeId,
            type: "lumina_setup",
            parentId: frameId,
            position: { x: 32, y: 64 },
            data: {
              kind: "setup",
              setupId: createdSetup.id,
              label: labelMap[templateId],
              listenHost: "127.0.0.1",
              mixedPort: nextPort,
              httpPort: nextPort + 1,
            },
          },
        ];
        const newEdges: CanvasFlowEdge[] = [];
        const addEdgeObj = (
          source: string,
          sourceHandle: string,
          target: string,
          targetHandle: string,
          kind: "traffic" | "member" = "traffic"
        ) => {
          newEdges.push({
            id: `e-${uid()}`,
            source,
            sourceHandle,
            target,
            targetHandle,
            type: "default",
            animated: false,
            className:
              kind === "member" ? "lumina-edge-member" : "lumina-edge-traffic",
            data: { kind },
          });
        };

        if (templateId === "streaming") {
          const routerId = `router-${uid()}`;
          const grpId = `group-${uid()}`;
          const subId = `sub-${uid()}`;
          const warpId = `warp-${uid()}`;
          newNodes.push(
            {
              id: routerId,
              type: "lumina_router",
              parentId: frameId,
              position: { x: 360, y: 64 },
              data: {
                kind: "router",
                label: "Bypass LAN",
                regionPreset: "bypassLan",
                bypassLan: true,
                rules: [],
                branches: [],
              },
            },
            {
              id: grpId,
              type: "lumina_group",
              parentId: frameId,
              position: { x: 680, y: 64 },
              data: {
                kind: "group",
                groupId: firstGroup?.id ?? null,
                name: firstGroup?.name ?? "Auto Fastest",
                groupKind: firstGroup?.kind ?? "urlTest",
                activeFingerprint: null,
              },
            },
            {
              id: subId,
              type: "lumina_subscription",
              parentId: frameId,
              position: { x: 680, y: 260 },
              data: {
                kind: "subscription",
                profileId: firstProfileId,
                selectionMode: "auto",
                activeNodeId: null,
              },
            },
            {
              id: warpId,
              type: "lumina_warp",
              parentId: frameId,
              position: { x: 1000, y: 64 },
              data: {
                kind: "warp",
                label: "Cloudflare WARP",
                endpointHost: null,
                endpointPort: null,
                mtu: null,
              },
            }
          );
          addEdgeObj(setupNodeId, "out", routerId, "in");
          addEdgeObj(routerId, "default", grpId, "in");
          addEdgeObj(subId, "pool", grpId, "members", "member");
          addEdgeObj(grpId, "next", warpId, "in");
        } else if (templateId === "doubleHop") {
          const grpId = `group-${uid()}`;
          const warpId = `warp-${uid()}`;
          newNodes.push(
            {
              id: grpId,
              type: "lumina_group",
              parentId: frameId,
              position: { x: 360, y: 64 },
              data: {
                kind: "group",
                groupId: firstGroup?.id ?? null,
                name: firstGroup?.name ?? "Entry Group",
                groupKind: firstGroup?.kind ?? "urlTest",
                activeFingerprint: null,
              },
            },
            {
              id: warpId,
              type: "lumina_warp",
              parentId: frameId,
              position: { x: 700, y: 64 },
              data: {
                kind: "warp",
                label: "Exit WARP",
                endpointHost: null,
                endpointPort: null,
                mtu: null,
              },
            }
          );
          addEdgeObj(setupNodeId, "out", grpId, "in");
          addEdgeObj(grpId, "next", warpId, "in");
        } else if (templateId === "failover") {
          const balId = `balancer-${uid()}`;
          const grp1Id = `group-${uid()}`;
          const grp2Id = `group-${uid()}`;
          const sub1Id = `sub-${uid()}`;
          const sub2Id = `sub-${uid()}`;
          newNodes.push(
            {
              id: balId,
              type: "lumina_balancer",
              parentId: frameId,
              position: { x: 360, y: 64 },
              data: {
                kind: "balancer",
                label: "Failover Balancer",
                strategy: "fallback",
                intervalSecs: 180,
                toleranceMs: 50,
              },
            },
            {
              id: grp1Id,
              type: "lumina_group",
              parentId: frameId,
              position: { x: 700, y: 24 },
              data: {
                kind: "group",
                groupId: firstGroup?.id ?? null,
                name: "Primary Pool",
                groupKind: "urlTest",
                activeFingerprint: null,
              },
            },
            {
              id: sub1Id,
              type: "lumina_subscription",
              parentId: frameId,
              position: { x: 1020, y: 24 },
              data: {
                kind: "subscription",
                profileId: profiles[0]?.id ?? "",
                selectionMode: "auto",
                activeNodeId: null,
              },
            },
            {
              id: grp2Id,
              type: "lumina_group",
              parentId: frameId,
              position: { x: 700, y: 260 },
              data: {
                kind: "group",
                groupId: null,
                name: "Backup Pool",
                groupKind: "urlTest",
                activeFingerprint: null,
              },
            },
            {
              id: sub2Id,
              type: "lumina_subscription",
              parentId: frameId,
              position: { x: 1020, y: 260 },
              data: {
                kind: "subscription",
                profileId: profiles[1]?.id ?? profiles[0]?.id ?? "",
                selectionMode: "auto",
                activeNodeId: null,
              },
            }
          );
          addEdgeObj(setupNodeId, "out", balId, "in");
          addEdgeObj(balId, "out", grp1Id, "in");
          addEdgeObj(balId, "out", grp2Id, "in");
          addEdgeObj(sub1Id, "pool", grp1Id, "members", "member");
          addEdgeObj(sub2Id, "pool", grp2Id, "members", "member");
        } else {
          const dnsId = `dns-${uid()}`;
          const routerId = `router-${uid()}`;
          const blockId = `block-${uid()}`;
          const grpId = `group-${uid()}`;
          const subId = `sub-${uid()}`;
          newNodes.push(
            {
              id: dnsId,
              type: "lumina_dns",
              parentId: frameId,
              position: { x: 360, y: 64 },
              data: {
                kind: "dns",
                label: "Fake-IP DNS",
                remoteDns: "https://1.1.1.1/dns-query",
                directDns: "1.1.1.1",
                fakeIp: true,
              },
            },
            {
              id: routerId,
              type: "lumina_router",
              parentId: frameId,
              position: { x: 680, y: 64 },
              data: {
                kind: "router",
                label: "Ad Filter",
                regionPreset: "bypassLan",
                bypassLan: true,
                rules: [
                  {
                    id: `r-${uid()}`,
                    enabled: true,
                    matchType: "domainKeyword",
                    value: "doubleclick",
                    target: "ads",
                    note: "Block ads",
                  },
                ],
                branches: [{ id: "ads", label: "Ads" }],
              },
            },
            {
              id: blockId,
              type: "lumina_block",
              parentId: frameId,
              position: { x: 1000, y: 24 },
              data: {
                kind: "block",
                label: "Sinkhole",
                response: "reject",
              },
            },
            {
              id: grpId,
              type: "lumina_group",
              parentId: frameId,
              position: { x: 1000, y: 240 },
              data: {
                kind: "group",
                groupId: firstGroup?.id ?? null,
                name: firstGroup?.name ?? "Auto Fastest",
                groupKind: firstGroup?.kind ?? "urlTest",
                activeFingerprint: null,
              },
            },
            {
              id: subId,
              type: "lumina_subscription",
              parentId: frameId,
              position: { x: 1000, y: 420 },
              data: {
                kind: "subscription",
                profileId: firstProfileId,
                selectionMode: "auto",
                activeNodeId: null,
              },
            }
          );
          addEdgeObj(setupNodeId, "out", dnsId, "in");
          addEdgeObj(dnsId, "out", routerId, "in");
          addEdgeObj(routerId, "branch:ads", blockId, "in");
          addEdgeObj(routerId, "default", grpId, "in");
          addEdgeObj(subId, "pool", grpId, "members", "member");
        }

        const mergedEdges = [...reactFlow.getEdges(), ...newEdges];
        const mergedNodes = autoLayoutNodes(
          [...reactFlow.getNodes(), ...newNodes],
          mergedEdges
        );
        setNodes(mergedNodes);
        setEdges(mergedEdges);
        setDirty(true);
        showToast(`Added ${labelMap[templateId]} template`, "success");
        setTimeout(() => void reactFlow.fitView(FIT_VIEW_OPTIONS), 40);
      } catch (err) {
        showToast(String(err), "error");
      }
    },
    [
      advancedSetups.length,
      groups,
      profiles,
      pushHistory,
      reactFlow,
      refreshSetups,
      setEdges,
      setNodes,
      showToast,
    ]
  );

  const handleExportJson = useCallback(() => {
    const exported = fromFlowState(
      reactFlow.getNodes(),
      reactFlow.getEdges(),
      graph.version || 1
    );
    const blob = new Blob([JSON.stringify(exported, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "lumina-canvas.json";
    a.click();
    URL.revokeObjectURL(url);
    showToast("Exported canvas JSON", "success");
  }, [graph.version, reactFlow, showToast]);

  const handleImportJson = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const file = e.target.files?.[0];
      e.target.value = "";
      if (!file) return;
      try {
        const text = await file.text();
        const parsed = JSON.parse(text) as {
          version?: number;
          nodes?: unknown[];
          edges?: unknown[];
        };
        if (!Array.isArray(parsed.nodes) || !Array.isArray(parsed.edges)) {
          throw new Error("Invalid canvas JSON: expected nodes and edges arrays");
        }
        pushHistory();
        setNodes(toFlowNodes(parsed.nodes as Parameters<typeof toFlowNodes>[0]));
        setEdges(toFlowEdges(parsed.edges as Parameters<typeof toFlowEdges>[0]));
        setSelectedNodeId(null);
        setDirty(true);
        showToast(`Imported ${parsed.nodes.length} nodes`, "success");
        setTimeout(() => void reactFlow.fitView(FIT_VIEW_OPTIONS), 40);
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), "error");
      }
    },
    [pushHistory, reactFlow, setEdges, setNodes, showToast]
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void handleSave(true);
        return;
      }
      if (!inInput && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) {
          handleRedo();
        } else {
          handleUndo();
        }
        return;
      }
      if (!inInput && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "y") {
        e.preventDefault();
        handleRedo();
        return;
      }
      if (!inInput && e.shiftKey && e.key.toUpperCase() === "A") {
        e.preventDefault();
        setContextMenu((prev) =>
          prev
            ? null
            : {
                screenX: window.innerWidth / 2,
                screenY: window.innerHeight / 2,
              }
        );
      }
      if (e.key === "Escape") {
        setContextMenu(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleSave]);

  const handleNodeDragStop = useCallback(
    (_: unknown, dragged: CanvasFlowNode) => {
      setDirty(true);
      if (dragged.data.kind === "frame") return;

      const curNodes = reactFlow.getNodes();
      const parent = dragged.parentId
        ? curNodes.find((n) => n.id === dragged.parentId)
        : undefined;
      const absX = dragged.position.x + (parent?.position.x ?? 0);
      const absY = dragged.position.y + (parent?.position.y ?? 0);

      const targetFrame = curNodes.find((n) => {
        if (n.data.kind !== "frame" || n.id === dragged.id) return false;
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
    [reactFlow, setNodes]
  );

  const errorCount = graphDiagnostics.filter(
    (d) => d.severity === "error"
  ).length;
  const warningCount = graphDiagnostics.filter(
    (d) => d.severity === "warning"
  ).length;

  const paneBounds = contextMenu ? paneRef.current?.getBoundingClientRect() : undefined;

  return (
    <CanvasProvider value={canvasContextValue}>
      <div className="flex h-full flex-col">
        <PageHeader
          title="Setups"
          description="Wire input endpoints to profiles, groups, routers, and multi-hop chains."
          actions={
            <>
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
                      <AlertCircle className="mr-2 size-4" strokeWidth={1.5} />
                    ) : (
                      <CheckCircle2 className="mr-2 size-4" strokeWidth={1.5} />
                    )}
                    {errorCount > 0
                      ? `${errorCount} error(s)`
                      : warningCount > 0
                        ? `${warningCount} warning(s)`
                        : "Valid"}
                  </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-80 space-y-2">
                  <div className="text-xs font-medium">Graph diagnostics</div>
                  {graphDiagnostics.length === 0 ? (
                    <div className="text-xs text-muted-foreground">
                      All wired paths are valid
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
                variant="outline"
                onClick={() => void addBlock("setup")}
              >
                <Plus className="mr-2 size-4" strokeWidth={1.5} />
                Input
              </Button>

              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button size="sm" variant="outline">
                    <Plus className="mr-2 size-4" strokeWidth={1.5} />
                    Add node
                    <ChevronDown className="ml-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {EXIT_ITEMS.map((item) => (
                    <DropdownMenuItem
                      key={item.kind}
                      onClick={() => void addBlock(item.kind)}
                    >
                      <item.icon className="mr-2 size-4 text-muted-foreground" />
                      {item.label}
                    </DropdownMenuItem>
                  ))}
                  <DropdownMenuItem onClick={() => void addBlock("router")}>
                    <Route className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                    Router (split rules)
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void addBlock("balancer")}>
                    <GitFork className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                    Balancer
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void addBlock("dns")}>
                    <Globe className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                    DNS (Custom / Fake-IP)
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void addBlock("block")}>
                    <Ban className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                    Block / Sinkhole
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void addBlock("frame")}>
                    <Frame className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                    Frame
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>

              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button size="sm" variant="outline">
                    <Sparkles className="mr-2 size-4" strokeWidth={1.5} />
                    Templates
                    <ChevronDown className="ml-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem onClick={() => void applyTemplate("streaming")}>
                    Streaming Unblocker (Router + Sub + WARP)
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void applyTemplate("doubleHop")}>
                    Double-Hop Privacy (Group + WARP)
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void applyTemplate("failover")}>
                    Failover Multi-Sub Balancer
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void applyTemplate("adblockDns")}>
                    Ad-Block + Split DNS (Fake-IP + Sinkhole)
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>

              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button size="sm" variant="outline" aria-label="Canvas JSON actions">
                    <MoreHorizontal className="size-4" strokeWidth={1.5} />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem onClick={handleExportJson}>
                    <Download className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                    Export JSON
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => importInputRef.current?.click()}>
                    <Upload className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                    Import JSON
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>

              <input
                ref={importInputRef}
                type="file"
                accept=".json,application/json"
                className="hidden"
                onChange={(e) => void handleImportJson(e)}
              />

              <Button
                size="sm"
                variant={dirty ? "default" : "secondary"}
                disabled={saving}
                onClick={() => void handleSave(true)}
              >
                <Save className="mr-2 size-4" strokeWidth={1.5} />
                <span>{saving ? "Saving" : "Save & apply"}</span>
                {dirty && !saving ? (
                  <span
                    className="ml-2 size-1.5 rounded-full bg-primary-foreground"
                    aria-label="Unsaved changes"
                  />
                ) : null}
              </Button>
            </>
          }
        />

        <div
          ref={paneRef}
          className="relative flex min-h-0 flex-1 overflow-hidden bg-canvas"
        >
          <div className="relative min-w-0 flex-1">
            <ReactFlow
              nodes={nodes}
              edges={displayEdges}
              nodeTypes={CANVAS_NODE_TYPES}
              defaultEdgeOptions={DEFAULT_EDGE_OPTIONS}
              onNodesChange={onNodesChange}
              onEdgesChange={onEdgesChange}
              onNodesDelete={(deleted) => {
                pushHistory();
                setDirty(true);
                const deletedIds = new Set(deleted.map((d) => d.id));
                const remaining = reactFlow
                  .getNodes()
                  .filter((n) => !deletedIds.has(n.id));
                cleanupDeletedNodes(deleted, remaining);
              }}
              onEdgesDelete={() => {
                pushHistory();
                setDirty(true);
              }}
              onConnect={onConnect}
              isValidConnection={isValidConnection}
              onNodeClick={(_, n) => {
                setSelectedNodeId(n.id);
                setContextMenu(null);
              }}
              onPaneClick={() => {
                setSelectedNodeId(null);
                setContextMenu(null);
              }}
              onPaneContextMenu={(e) => {
                e.preventDefault();
                setContextMenu({ screenX: e.clientX, screenY: e.clientY });
              }}
              onNodeDragStop={handleNodeDragStop}
              onMoveEnd={handleMoveEnd}
              fitView
              fitViewOptions={FIT_VIEW_OPTIONS}
              minZoom={0.5}
              maxZoom={1}
              snapToGrid
              snapGrid={SNAP_GRID}
              deleteKeyCode={DELETE_KEYS}
              proOptions={PRO_OPTIONS}
            >
              <Controls />
              {showMiniMap ? <MiniMap pannable zoomable /> : null}
            </ReactFlow>

            {nodes.length === 0 && advancedSetups.length > 0 ? (
              <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center p-6">
                <div className="pointer-events-auto max-w-sm space-y-3 rounded-xl border border-hairline bg-card p-5 text-center">
                  <div className="font-heading text-sm font-medium text-foreground">
                    Your setups are not on the canvas yet
                  </div>
                  <p className="text-xs leading-relaxed text-muted-foreground">
                    Load your {advancedSetups.length} existing setup(s) onto the
                    node canvas to wire or remove them.
                  </p>
                  <Button
                    size="sm"
                    onClick={() => void handleReset()}
                    disabled={saving}
                  >
                    <RotateCcw className="mr-2 size-4" strokeWidth={1.5} />
                    Load setups onto canvas
                  </Button>
                </div>
              </div>
            ) : null}

            {/* Bottom-right compact utility pill */}
            <div className="absolute right-4 bottom-4 z-10 flex items-center gap-1 rounded-lg border border-hairline bg-card p-1">
              <Button
                size="sm"
                variant="ghost"
                disabled={!canUndo}
                onClick={handleUndo}
                aria-label="Undo"
                title="Undo (Ctrl+Z)"
              >
                <Undo2 className="size-4 text-muted-foreground" strokeWidth={1.5} />
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={!canRedo}
                onClick={handleRedo}
                aria-label="Redo"
                title="Redo (Ctrl+Y)"
              >
                <Redo2 className="size-4 text-muted-foreground" strokeWidth={1.5} />
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void reactFlow.zoomTo(1, { duration: 0 })}
                title="Reset zoom to 100%"
                className="font-mono text-[11px] tabular-nums"
              >
                100%
              </Button>
              <Button size="sm" variant="ghost" onClick={handleAutoLayout}>
                <LayoutGrid className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                Auto-layout
              </Button>
              <Button
                size="sm"
                variant={liveOverlay ? "secondary" : "ghost"}
                onClick={() => setLiveOverlay((v) => !v)}
                aria-label="Toggle live traffic overlay"
                aria-pressed={liveOverlay}
                title="Toggle live traffic overlay"
              >
                <Activity className="size-4 text-muted-foreground" strokeWidth={1.5} />
              </Button>
              <Button
                size="sm"
                variant={showMiniMap ? "secondary" : "ghost"}
                onClick={() => setShowMiniMap((v) => !v)}
                aria-label="Toggle minimap"
                aria-pressed={showMiniMap}
                title="Toggle minimap"
              >
                <MapIcon className="size-4 text-muted-foreground" strokeWidth={1.5} />
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => setConfirmReset(true)}
              >
                <RotateCcw className="mr-2 size-4 text-muted-foreground" strokeWidth={1.5} />
                Reset
              </Button>
            </div>

          {/* Right-click / Shift+A Quick-Add palette */}
          {contextMenu ? (
            <div
              className="absolute z-20 w-56 rounded-lg border border-hairline bg-popover p-1.5 text-popover-foreground shadow-lg"
              style={{
                left: Math.max(
                  16,
                  Math.min(
                    contextMenu.screenX - (paneBounds?.left ?? 0),
                    (paneBounds?.width ?? 800) - 240
                  )
                ),
                top: Math.max(
                  64,
                  Math.min(
                    contextMenu.screenY - (paneBounds?.top ?? 0),
                    (paneBounds?.height ?? 600) - 260
                  )
                ),
              }}
            >
              <div className="flex items-center justify-between px-2 py-1 text-[11px] font-medium text-muted-foreground">
                <span>Add node</span>
                <span className="flex items-center gap-1">
                  <kbd className="rounded border border-hairline bg-muted px-1 py-0.5 font-mono text-[10px]">
                    Shift
                  </kbd>
                  <kbd className="rounded border border-hairline bg-muted px-1 py-0.5 font-mono text-[10px]">
                    A
                  </kbd>
                </span>
              </div>
              {ALL_BLOCK_ITEMS.map((item) => (
                <button
                  key={item.kind}
                  type="button"
                  onClick={() =>
                    void addBlock(item.kind, {
                      x: contextMenu.screenX,
                      y: contextMenu.screenY,
                    })
                  }
                  className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-accent"
                >
                  <item.icon className="size-4 text-muted-foreground" />
                  <span>{item.label}</span>
                </button>
              ))}
            </div>
          ) : null}
        </div>

        {selectedNode ? (
          <NodeInspector
            node={selectedNode}
            nodes={nodes}
            edges={edges}
            onUpdateData={onPatchNodeData}
            onSelectNode={(nid) => setSelectedNodeId(nid)}
            onDisconnectEdge={(eid) => {
              setEdges((eds) => eds.filter((e) => e.id !== eid));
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
            onDuplicate={async (nid) => {
              const orig = reactFlow.getNodes().find((n) => n.id === nid);
              if (!orig) return;
              const copyId = `${orig.data.kind}-${crypto.randomUUID().slice(0, 8)}`;
              let copyData = orig.data;
              if (orig.data.kind === "group") {
                try {
                  const existingNames = new Set(
                    groups.map((g) => g.group.name.trim().toLowerCase())
                  );
                  const base = orig.data.name.trim() || "Group";
                  let candidate = `${base} copy`;
                  let n = 2;
                  while (existingNames.has(candidate.toLowerCase())) {
                    candidate = `${base} copy ${n}`;
                    n += 1;
                  }
                  const created = await createGroup(
                    candidate,
                    orig.data.groupKind,
                    []
                  );
                  const origGroup = orig.data.groupId
                    ? groups.find((g) => g.group.id === orig.data.groupId)
                    : undefined;
                  if (origGroup?.group.auto) {
                    await saveGroupPolicy(created.group.id, origGroup.group.auto);
                  }
                  copyData = {
                    kind: "group",
                    groupId: created.group.id,
                    name: created.group.name,
                    groupKind: created.group.kind,
                    activeFingerprint: created.group.activeFingerprint ?? null,
                  };
                } catch (err) {
                  showToast(String(err), "error");
                  return;
                }
              } else if (orig.data.kind === "setup") {
                try {
                  const idx = advancedSetups.length + 1;
                  const created = await api.createSetup(`Input ${idx}`);
                  await refreshSetups();
                  copyData = {
                    kind: "setup",
                    setupId: created.id,
                    label: created.name,
                    listenHost: created.listenHost,
                    mixedPort: created.mixedPort,
                    httpPort: created.httpPort,
                  };
                } catch (err) {
                  showToast(String(err), "error");
                  return;
                }
              }
              const copy: CanvasFlowNode = {
                ...orig,
                id: copyId,
                selected: false,
                data: copyData,
                position: {
                  x: orig.position.x + 32,
                  y: orig.position.y + 32,
                },
              };
              setNodes((nds) => [...nds, copy]);
              setSelectedNodeId(copyId);
              setDirty(true);
            }}
            onDelete={(nid) => {
              const curNodes = reactFlow.getNodes();
              const target = curNodes.find((n) => n.id === nid);
              const remaining = curNodes.filter((n) => n.id !== nid);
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
              if (target) {
                cleanupDeletedNodes([target], remaining);
              }
            }}
            onClose={() => setSelectedNodeId(null)}
          />
        ) : null}

        <AlertDialog open={confirmReset} onOpenChange={setConfirmReset}>
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>Reset setups canvas?</AlertDialogTitle>
              <AlertDialogDescription>
                This rebuilds the canvas from your current Setups, Groups, and
                Profiles. Unsaved custom chains will be replaced.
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
      </div>
    </CanvasProvider>
  );
}

export function CanvasPage() {
  return (
    <ReactFlowProvider>
      <CanvasWorkspace />
    </ReactFlowProvider>
  );
}
