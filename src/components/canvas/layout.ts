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

  const collapsedFrames = new Set(
    sorted
      .filter((n) => n.data.kind === "frame" && Boolean(n.data.collapsed))
      .map((n) => n.id)
  );

  return sorted.map((n) => {
    const isCollapsedFrame = n.data.kind === "frame" && Boolean(n.data.collapsed);
    const isHiddenChild = Boolean(n.parentId && collapsedFrames.has(n.parentId));
    return {
      id: n.id,
      type: `lumina_${n.data.kind}`,
      position: { x: n.x, y: n.y },
      data: { ...n.data },
      parentId: n.parentId ?? undefined,
      hidden: isHiddenChild,
      ...(n.data.kind === "frame"
        ? {
            style: {
              width: isCollapsedFrame ? Math.min(n.width ?? 640, 320) : (n.width ?? 640),
              height: isCollapsedFrame ? 56 : (n.height ?? 320),
            },
            zIndex: -1,
          }
        : {}),
    };
  });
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

const COL_GAP = 112;
const ROW_GAP = 48;
const COMPONENT_GAP = 96;
const START_X = 64;
const START_Y = 64;
const GRID_STEP = 16;
const FRAME_PAD_X = 32;
const FRAME_PAD_TOP = 56;
const FRAME_PAD_BOTTOM = 32;

function snap(value: number): number {
  return Math.round(value / GRID_STEP) * GRID_STEP;
}

function getNodeSize(node: CanvasFlowNode): { width: number; height: number } {
  const mw = node.measured?.width;
  const mh = node.measured?.height;
  if (typeof mw === "number" && mw > 0 && typeof mh === "number" && mh > 0) {
    return { width: mw, height: mh };
  }
  const width = 272;
  const data = node.data;
  let height = 220;
  switch (data.kind) {
    case "setup":
      height = 236;
      break;
    case "group":
      height = 280;
      break;
    case "subscription":
      height = 248;
      break;
    case "server":
    case "warp":
    case "block":
      height = 188;
      break;
    case "dns":
      height = 216;
      break;
    case "balancer":
      height = 224;
      break;
    case "router": {
      const branchCount = Array.isArray(data.branches) ? data.branches.length : 0;
      height = 210 + branchCount * 32;
      break;
    }
    case "frame":
      return {
        width:
          typeof node.style?.width === "number" && node.style.width > 0
            ? node.style.width
            : 640,
        height:
          typeof node.style?.height === "number" && node.style.height > 0
            ? node.style.height
            : 320,
      };
  }
  return { width, height };
}

function getHandleRank(node: CanvasFlowNode | undefined, handle?: string | null): number {
  if (!node || !handle) return 0;
  const data = node.data;
  if (data.kind === "router") {
    if (handle === "direct") return 0;
    if (handle === "default") return 1;
    if (handle.startsWith("branch:")) {
      const bid = handle.slice("branch:".length);
      const idx = (data.branches ?? []).findIndex((b) => b.id === bid);
      return 2 + (idx >= 0 ? idx : 99);
    }
    return 100;
  }
  if (handle === "out" || handle === "next") return 0;
  if (handle === "pool" || handle === "member") return 1;
  return 2;
}

/**
 * Sugiyama-style left-to-right DAG auto-layout for canvas nodes.
 * Handles variable node sizes, handle ordering, connected components,
 * cycle-safe layering, right-pull source compaction, and frame wrapping.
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

  if (workNodes.length === 0) {
    return frames;
  }

  const nodeById = new Map<string, CanvasFlowNode>();
  const sizeById = new Map<string, { width: number; height: number }>();
  const frameIds = new Set(frames.map((f) => f.id));
  const frameById = new Map(frames.map((f) => [f.id, f]));

  // Compute global positions (resolving any existing frame parent offsets) for stable tie-breaking
  const globalPos = new Map<string, { x: number; y: number }>();
  for (const n of workNodes) {
    nodeById.set(n.id, n);
    sizeById.set(n.id, getNodeSize(n));
    const parent = n.parentId ? frameById.get(n.parentId) : undefined;
    globalPos.set(n.id, {
      x: n.position.x + (parent?.position.x ?? 0),
      y: n.position.y + (parent?.position.y ?? 0),
    });
  }

  // Build undirected adjacency for weakly connected components
  const undirAdj = new Map<string, Set<string>>();
  for (const n of workNodes) undirAdj.set(n.id, new Set());
  const validEdges: CanvasFlowEdge[] = [];
  for (const e of edges) {
    if (e.source === e.target) continue;
    if (!nodeById.has(e.source) || !nodeById.has(e.target)) continue;
    validEdges.push(e);
    undirAdj.get(e.source)!.add(e.target);
    undirAdj.get(e.target)!.add(e.source);
  }

  const visited = new Set<string>();
  const connectedComponents: CanvasFlowNode[][] = [];
  const isolatedSingletons: CanvasFlowNode[] = [];

  for (const n of workNodes) {
    if (visited.has(n.id)) continue;
    const comp: CanvasFlowNode[] = [];
    const stack = [n.id];
    visited.add(n.id);
    while (stack.length > 0) {
      const cur = stack.pop()!;
      comp.push(nodeById.get(cur)!);
      for (const nb of undirAdj.get(cur) ?? []) {
        if (!visited.has(nb)) {
          visited.add(nb);
          stack.push(nb);
        }
      }
    }
    if (comp.length === 1 && comp[0].data.kind !== "setup") {
      isolatedSingletons.push(comp[0]);
    } else {
      connectedComponents.push(comp);
    }
  }

  // Sort components: setup-containing first, then top-to-bottom by initial Y, X, ID
  const compKey = (comp: CanvasFlowNode[]) => {
    const hasSetup = comp.some((n) => n.data.kind === "setup") ? 0 : 1;
    let minY = Infinity;
    let minX = Infinity;
    for (const n of comp) {
      const p = globalPos.get(n.id)!;
      if (p.y < minY) minY = p.y;
      if (p.x < minX) minX = p.x;
    }
    return { hasSetup, minY, minX, id: comp[0].id };
  };
  connectedComponents.sort((a, b) => {
    const ka = compKey(a);
    const kb = compKey(b);
    return (
      ka.hasSetup - kb.hasSetup ||
      ka.minY - kb.minY ||
      ka.minX - kb.minX ||
      ka.id.localeCompare(kb.id)
    );
  });

  const absPos = new Map<string, { x: number; y: number }>();
  let cursorY = START_Y;

  for (const comp of connectedComponents) {
    const compIds = new Set(comp.map((n) => n.id));
    const compEdges = validEdges.filter(
      (e) => compIds.has(e.source) && compIds.has(e.target)
    );

    const rawOut = new Map<string, CanvasFlowEdge[]>();
    const rawIn = new Map<string, CanvasFlowEdge[]>();
    for (const n of comp) {
      rawOut.set(n.id, []);
      rawIn.set(n.id, []);
    }
    for (const e of compEdges) {
      rawOut.get(e.source)!.push(e);
      rawIn.get(e.target)!.push(e);
    }

    // 1. Cycle-safe DFS to break back-edges
    const dfsState = new Map<string, 0 | 1 | 2>();
    const backEdges = new Set<string>();
    const seeds = [...comp].sort((a, b) => {
      const as = a.data.kind === "setup" ? 0 : 1;
      const bs = b.data.kind === "setup" ? 0 : 1;
      if (as !== bs) return as - bs;
      const ai = rawIn.get(a.id)!.length === 0 ? 0 : 1;
      const bi = rawIn.get(b.id)!.length === 0 ? 0 : 1;
      if (ai !== bi) return ai - bi;
      return globalPos.get(a.id)!.y - globalPos.get(b.id)!.y;
    });

    const dfs = (id: string) => {
      dfsState.set(id, 1);
      const outs = [...(rawOut.get(id) ?? [])].sort(
        (ea, eb) =>
          getHandleRank(nodeById.get(id), ea.sourceHandle) -
          getHandleRank(nodeById.get(id), eb.sourceHandle)
      );
      for (const e of outs) {
        const st = dfsState.get(e.target) ?? 0;
        if (st === 1) {
          backEdges.add(e.id);
        } else if (st === 0) {
          dfs(e.target);
        }
      }
      dfsState.set(id, 2);
    };
    for (const s of seeds) {
      if ((dfsState.get(s.id) ?? 0) === 0) dfs(s.id);
    }

    const dagEdges = compEdges.filter((e) => !backEdges.has(e.id));
    const dagOut = new Map<string, CanvasFlowEdge[]>();
    const dagIn = new Map<string, CanvasFlowEdge[]>();
    const inDeg = new Map<string, number>();
    for (const n of comp) {
      dagOut.set(n.id, []);
      dagIn.set(n.id, []);
      inDeg.set(n.id, 0);
    }
    for (const e of dagEdges) {
      dagOut.get(e.source)!.push(e);
      dagIn.get(e.target)!.push(e);
      inDeg.set(e.target, (inDeg.get(e.target) ?? 0) + 1);
    }

    // 2. Longest-path column assignment
    const colOf = new Map<string, number>();
    const topo: string[] = [];
    const q: string[] = [];
    for (const n of comp) {
      if ((inDeg.get(n.id) ?? 0) === 0) {
        q.push(n.id);
        colOf.set(n.id, 0);
      }
    }
    let qi = 0;
    while (qi < q.length) {
      const cur = q[qi++];
      topo.push(cur);
      const c = colOf.get(cur) ?? 0;
      for (const e of dagOut.get(cur) ?? []) {
        colOf.set(e.target, Math.max(colOf.get(e.target) ?? 0, c + 1));
        const rem = (inDeg.get(e.target) ?? 1) - 1;
        inDeg.set(e.target, rem);
        if (rem === 0) q.push(e.target);
      }
    }
    for (const n of comp) {
      if (!colOf.has(n.id)) colOf.set(n.id, 0);
    }

    // 3. Right-pull compaction for source-only non-setup nodes (e.g. Subscription -> Group)
    for (let i = topo.length - 1; i >= 0; i--) {
      const id = topo[i];
      const node = nodeById.get(id)!;
      if (node.data.kind === "setup") continue;
      const ins = dagIn.get(id) ?? [];
      const outs = dagOut.get(id) ?? [];
      if (ins.length === 0 && outs.length > 0) {
        let minTargetCol = Infinity;
        for (const e of outs) {
          const tc = colOf.get(e.target) ?? 0;
          if (tc < minTargetCol) minTargetCol = tc;
        }
        if (Number.isFinite(minTargetCol) && minTargetCol > 0) {
          colOf.set(id, minTargetCol - 1);
        }
      }
    }

    // Group into columns
    const maxCol = Math.max(0, ...Array.from(colOf.values()));
    const cols: CanvasFlowNode[][] = Array.from({ length: maxCol + 1 }, () => []);
    for (const n of comp) {
      cols[colOf.get(n.id) ?? 0].push(n);
    }

    // Initial ordering per column by previous Y
    for (const col of cols) {
      col.sort((a, b) => globalPos.get(a.id)!.y - globalPos.get(b.id)!.y);
    }

    // 4. Barycenter crossing minimization (4 alternating sweeps)
    const orderInCol = new Map<string, number>();
    const refreshOrder = () => {
      for (const col of cols) {
        col.forEach((n, idx) => orderInCol.set(n.id, idx));
      }
    };
    refreshOrder();

    for (let pass = 0; pass < 4; pass++) {
      const forward = pass % 2 === 0;
      const start = forward ? 1 : maxCol - 1;
      const end = forward ? maxCol + 1 : -1;
      const step = forward ? 1 : -1;

      for (let c = start; c !== end; c += step) {
        const col = cols[c];
        const scores = new Map<string, number>();
        for (const n of col) {
          const neighbors = forward ? dagIn.get(n.id) ?? [] : dagOut.get(n.id) ?? [];
          if (neighbors.length === 0) {
            scores.set(n.id, orderInCol.get(n.id) ?? 0);
            continue;
          }
          let sum = 0;
          for (const e of neighbors) {
            const otherId = forward ? e.source : e.target;
            const otherOrder = orderInCol.get(otherId) ?? 0;
            const rankBias = forward
              ? getHandleRank(nodeById.get(e.source), e.sourceHandle) * 0.15
              : 0;
            sum += otherOrder + rankBias;
          }
          scores.set(n.id, sum / neighbors.length);
        }
        col.sort((a, b) => {
          const sa = scores.get(a.id) ?? 0;
          const sb = scores.get(b.id) ?? 0;
          if (Math.abs(sa - sb) > 1e-4) return sa - sb;
          return (orderInCol.get(a.id) ?? 0) - (orderInCol.get(b.id) ?? 0);
        });
        refreshOrder();
      }
    }

    // 5. Variable-width X coordinates and variable-height Y coordinates
    const colWidths = cols.map((col) =>
      col.reduce((max, n) => Math.max(max, sizeById.get(n.id)!.width), 272)
    );
    const colX: number[] = [];
    let cx = START_X;
    for (let c = 0; c <= maxCol; c++) {
      colX.push(cx);
      cx += colWidths[c] + COL_GAP;
    }

    const colHeights = cols.map((col) => {
      if (col.length === 0) return 0;
      const sumH = col.reduce((s, n) => s + sizeById.get(n.id)!.height, 0);
      return sumH + Math.max(0, col.length - 1) * ROW_GAP;
    });
    const maxColHeight = Math.max(0, ...colHeights);

    const yPos = new Map<string, number>();
    for (let c = 0; c <= maxCol; c++) {
      let cy = (maxColHeight - colHeights[c]) / 2;
      for (const n of cols[c]) {
        yPos.set(n.id, cy);
        cy += sizeById.get(n.id)!.height + ROW_GAP;
      }
    }

    // 2 neighbor-centering passes with strict non-overlap
    for (let pass = 0; pass < 2; pass++) {
      const forward = pass % 2 === 0;
      const start = forward ? 1 : maxCol - 1;
      const end = forward ? maxCol + 1 : -1;
      const step = forward ? 1 : -1;
      for (let c = start; c !== end; c += step) {
        let minTop = -Infinity;
        for (const n of cols[c]) {
          const h = sizeById.get(n.id)!.height;
          const neighbors = forward ? dagIn.get(n.id) ?? [] : dagOut.get(n.id) ?? [];
          let desiredTop = yPos.get(n.id) ?? 0;
          if (neighbors.length > 0) {
            let sumCenter = 0;
            for (const e of neighbors) {
              const otherId = forward ? e.source : e.target;
              const oy = yPos.get(otherId) ?? 0;
              const oh = sizeById.get(otherId)!.height;
              sumCenter += oy + oh / 2;
            }
            desiredTop = sumCenter / neighbors.length - h / 2;
          }
          const placedTop = Math.max(desiredTop, minTop);
          yPos.set(n.id, placedTop);
          minTop = placedTop + h + ROW_GAP;
        }
      }
    }

    // Normalize component top to cursorY and snap to grid
    let compMinY = Infinity;
    for (const n of comp) {
      const y = yPos.get(n.id) ?? 0;
      if (y < compMinY) compMinY = y;
    }
    let compMaxBottom = cursorY;
    for (let c = 0; c <= maxCol; c++) {
      for (const n of cols[c]) {
        const x = snap(colX[c]);
        const y = snap(cursorY + ((yPos.get(n.id) ?? 0) - compMinY));
        absPos.set(n.id, { x, y });
        const bottom = y + sizeById.get(n.id)!.height;
        if (bottom > compMaxBottom) compMaxBottom = bottom;
      }
    }
    cursorY = snap(compMaxBottom + COMPONENT_GAP);
  }

  // 6. Isolated non-setup singletons in a tidy grid below connected components
  if (isolatedSingletons.length > 0) {
    isolatedSingletons.sort((a, b) => a.id.localeCompare(b.id));
    const perRow = 4;
    let rowMaxBottom = cursorY;
    let x = START_X;
    let y = cursorY;
    isolatedSingletons.forEach((n, idx) => {
      if (idx > 0 && idx % perRow === 0) {
        x = START_X;
        y = snap(rowMaxBottom + ROW_GAP);
        rowMaxBottom = y;
      }
      const sz = sizeById.get(n.id)!;
      const sx = snap(x);
      const sy = snap(y);
      absPos.set(n.id, { x: sx, y: sy });
      if (sy + sz.height > rowMaxBottom) rowMaxBottom = sy + sz.height;
      x += sz.width + COL_GAP / 2;
    });
    cursorY = snap(rowMaxBottom + COMPONENT_GAP);
  }

  // 7. Fit Frames around their children (if any), and convert children to frame-relative coords
  const childrenByFrame = new Map<string, CanvasFlowNode[]>();
  for (const n of workNodes) {
    if (n.parentId && frameIds.has(n.parentId)) {
      const list = childrenByFrame.get(n.parentId) ?? [];
      list.push(n);
      childrenByFrame.set(n.parentId, list);
    }
  }

  const laidOutFrames: CanvasFlowNode[] = [];
  const frameNewPos = new Map<string, { x: number; y: number }>();
  let emptyFrameX = START_X;

  for (const frame of frames) {
    const children = childrenByFrame.get(frame.id) ?? [];
    if (children.length > 0) {
      let minX = Infinity;
      let minY = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      for (const child of children) {
        const p = absPos.get(child.id) ?? globalPos.get(child.id)!;
        const sz = sizeById.get(child.id)!;
        if (p.x < minX) minX = p.x;
        if (p.y < minY) minY = p.y;
        if (p.x + sz.width > maxX) maxX = p.x + sz.width;
        if (p.y + sz.height > maxY) maxY = p.y + sz.height;
      }
      const fx = snap(minX - FRAME_PAD_X);
      const fy = snap(minY - FRAME_PAD_TOP);
      const fw = Math.max(280, snap(maxX - fx + FRAME_PAD_X));
      const fh = Math.max(180, snap(maxY - fy + FRAME_PAD_BOTTOM));
      frameNewPos.set(frame.id, { x: fx, y: fy });
      laidOutFrames.push({
        ...frame,
        position: { x: fx, y: fy },
        style: {
          ...frame.style,
          width: fw,
          height: fh,
        },
      });
    } else {
      const sz = getNodeSize(frame);
      const fx = snap(emptyFrameX);
      const fy = snap(cursorY);
      emptyFrameX += sz.width + ROW_GAP;
      frameNewPos.set(frame.id, { x: fx, y: fy });
      laidOutFrames.push({
        ...frame,
        position: { x: fx, y: fy },
      });
    }
  }

  const laidOutWork = workNodes.map((n) => {
    const p = absPos.get(n.id) ?? n.position;
    if (n.parentId && frameIds.has(n.parentId)) {
      const fp = frameNewPos.get(n.parentId)!;
      return {
        ...n,
        position: {
          x: Math.round(p.x - fp.x),
          y: Math.round(p.y - fp.y),
        },
      };
    }
    return {
      ...n,
      parentId: undefined,
      position: p,
    };
  });

  return [...laidOutFrames, ...laidOutWork];
}
