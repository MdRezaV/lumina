import type { Edge, Node } from "@xyflow/react";
import type {
  GraphEdge,
  GraphEdgeKind,
  GraphNode,
  GraphNodeData,
  RoutingGraph,
} from "@/types/lumina";

export type CanvasFlowNode = Node<GraphNodeData & Record<string, unknown>, string>;
export type CanvasFlowEdge = Edge<{ kind: GraphEdgeKind }>;

export function toFlowNodes(nodes: GraphNode[]): CanvasFlowNode[] {
  // Frames must come before their children so React Flow resolves parentId cleanly.
  const sorted = [...nodes].sort((a, b) => {
    const af = a.data.kind === "frame" ? 0 : 1;
    const bf = b.data.kind === "frame" ? 0 : 1;
    return af - bf;
  });

  return sorted.map((n) => ({
    id: n.id,
    type: `lumina_${n.data.kind}`,
    position: { x: n.x, y: n.y },
    data: { ...n.data },
    parentId: n.parentId ?? undefined,
    ...(n.data.kind === "frame"
      ? {
          style: {
            width: n.width ?? 640,
            height: n.height ?? 320,
          },
          zIndex: -1,
        }
      : {}),
  }));
}

export function toFlowEdges(edges: GraphEdge[]): CanvasFlowEdge[] {
  return edges.map((e) => ({
    id: e.id,
    source: e.source,
    sourceHandle: e.sourceHandle || undefined,
    target: e.target,
    targetHandle: e.targetHandle || undefined,
    type: "default",
    animated: false,
    className:
      e.kind === "member" ? "lumina-edge-member" : "lumina-edge-traffic",
    data: { kind: e.kind },
  }));
}

export function fromFlowState(
  nodes: CanvasFlowNode[],
  edges: CanvasFlowEdge[],
  version = 1
): RoutingGraph {
  const graphNodes: GraphNode[] = nodes.map((n) => {
    const isFrame = n.type === "lumina_frame" || n.data.kind === "frame";
    const width = isFrame
      ? (typeof n.measured?.width === "number"
          ? n.measured.width
          : typeof n.style?.width === "number"
            ? n.style.width
            : undefined)
      : undefined;
    const height = isFrame
      ? (typeof n.measured?.height === "number"
          ? n.measured.height
          : typeof n.style?.height === "number"
            ? n.style.height
            : undefined)
      : undefined;

    return {
      id: n.id,
      x: Math.round(n.position.x),
      y: Math.round(n.position.y),
      width: width ?? null,
      height: height ?? null,
      parentId: n.parentId ?? null,
      data: n.data as GraphNodeData,
    };
  });

  const graphEdges: GraphEdge[] = edges.map((e) => ({
    id: e.id,
    source: e.source,
    sourceHandle: e.sourceHandle ?? "",
    target: e.target,
    targetHandle: e.targetHandle ?? "",
    kind:
      e.data?.kind ??
      (e.targetHandle === "members" || e.sourceHandle === "pool"
        ? "member"
        : "traffic"),
  }));

  return { version, nodes: graphNodes, edges: graphEdges };
}

/**
 * Simple topological left-to-right auto-layout for non-frame nodes.
 * Frames stay behind and are resized to wrap their children if they have any.
 */
export function autoLayoutNodes(
  nodes: CanvasFlowNode[],
  edges: CanvasFlowEdge[]
): CanvasFlowNode[] {
  const workNodes = nodes.filter(
    (n) => n.type !== "lumina_frame" && n.data.kind !== "frame"
  );
  const frames = nodes.filter(
    (n) => n.type === "lumina_frame" || n.data.kind === "frame"
  );

  const inDegree = new Map<string, number>();
  const adj = new Map<string, string[]>();
  for (const n of workNodes) {
    inDegree.set(n.id, 0);
    adj.set(n.id, []);
  }
  for (const e of edges) {
    if (!inDegree.has(e.source) || !inDegree.has(e.target)) continue;
    adj.get(e.source)!.push(e.target);
    inDegree.set(e.target, (inDegree.get(e.target) ?? 0) + 1);
  }

  const level = new Map<string, number>();
  const queue: string[] = [];
  for (const [id, deg] of inDegree) {
    if (deg === 0) {
      queue.push(id);
      level.set(id, 0);
    }
  }

  let idx = 0;
  while (idx < queue.length) {
    const cur = queue[idx++];
    const curLvl = level.get(cur) ?? 0;
    for (const next of adj.get(cur) ?? []) {
      level.set(next, Math.max(level.get(next) ?? 0, curLvl + 1));
      const nextDeg = (inDegree.get(next) ?? 1) - 1;
      inDegree.set(next, nextDeg);
      if (nextDeg <= 0) {
        queue.push(next);
      }
    }
  }

  for (const n of workNodes) {
    if (!level.has(n.id)) level.set(n.id, 0);
  }

  const byCol = new Map<number, CanvasFlowNode[]>();
  for (const n of workNodes) {
    const col = level.get(n.id) ?? 0;
    if (!byCol.has(col)) byCol.set(col, []);
    byCol.get(col)!.push(n);
  }

  const posMap = new Map<string, { x: number; y: number }>();
  const colSpacing = 288;
  const rowSpacing = 144;
  for (const [col, list] of byCol) {
    list.forEach((n, rowIdx) => {
      posMap.set(n.id, {
        x: 64 + col * colSpacing,
        y: 64 + rowIdx * rowSpacing,
      });
    });
  }

  // Detach frame parenting during global auto-layout so absolute coords are clean
  const laidOutWork = workNodes.map((n) => ({
    ...n,
    parentId: undefined,
    position: posMap.get(n.id) ?? n.position,
  }));

  return [...frames, ...laidOutWork];
}
