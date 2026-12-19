import type { CoreType, ProxyNode, ProxySortBy } from "../types/lumina";
import { displayName } from "./format.ts";

type SortColumn = "name" | "protocol" | "speed" | "latency";
export type ServerOrder = "default" | `${SortColumn}-${"asc" | "desc"}`;

export const orderOptions: { value: ServerOrder; label: string }[] = [
  { value: "default", label: "Original order" },
  { value: "name-asc", label: "Server A–Z" },
  { value: "name-desc", label: "Server Z–A" },
  { value: "protocol-asc", label: "Protocol A–Z" },
  { value: "protocol-desc", label: "Protocol Z–A" },
  { value: "speed-desc", label: "Highest speed" },
  { value: "speed-asc", label: "Lowest speed" },
  { value: "latency-asc", label: "Lowest latency" },
  { value: "latency-desc", label: "Highest latency" },
];

export function nextOrder(column: SortColumn, current: ServerOrder): ServerOrder {
  if (current === `${column}-asc`) return `${column}-desc`;
  if (current === `${column}-desc`) return `${column}-asc`;
  return column === "speed" ? "speed-desc" : `${column}-asc`;
}

export function initialOrder(preference: ProxySortBy, saved: string | null): ServerOrder {
  // Keep the extra sort choices local. Older services accept only the original
  // default sort keys and reject settings containing a direction or protocol.
  const option = orderOptions.find(({ value }) => saved === `${preference}/${value}`);
  return option?.value ?? (preference === "default" ? "default" : nextOrder(preference, "default"));
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export function sortServers(nodes: ProxyNode[], order: ServerOrder): ProxyNode[] {
  if (order === "default") return nodes;
  const direction = order.endsWith("-asc") ? 1 : -1;
  if (order.startsWith("name-") || order.startsWith("protocol-")) {
    // Normalize once per server, not on every comparator call.
    const key = order.startsWith("name-")
      ? (node: ProxyNode) => displayName(node.name)
      : (node: ProxyNode) => node.protocol;
    return nodes
      .map((node) => ({ node, key: key(node) }))
      .sort((a, b) => direction * collator.compare(a.key, b.key))
      .map(({ node }) => node);
  }
  const read = order.startsWith("speed-")
    ? (node: ProxyNode) => node.speedMbps ?? node.uploadMbps
    : (node: ProxyNode) => node.latencyMs;
  return [...nodes].sort((a, b) => {
    const left = read(a);
    const right = read(b);
    // Untested rows stay at the bottom in both directions. Zero is a reading.
    if (left == null) return right == null ? 0 : 1;
    if (right == null) return -1;
    return direction * (left - right);
  });
}

// Mirrors is_xray_supported in the shared Xray/PattCore config generator.
export function requiresSingBox(node: ProxyNode, core: CoreType): boolean {
  return core !== "singBox" && (node.protocol === "hysteria2" || node.protocol === "tuic");
}

// Display order must not move a slow server into the active set or change
// the pool used by Fastest. Match the core's error/latency priority.
export function splitServers(nodes: ProxyNode[], limit: number, core: CoreType) {
  if (limit <= 0 || nodes.length <= limit) return { activeList: nodes, restingList: [] };
  const ranked = [...nodes].sort(
    (a, b) =>
      Number(requiresSingBox(a, core)) - Number(requiresSingBox(b, core)) ||
      Number(a.lastError != null) - Number(b.lastError != null) ||
      (a.latencyMs ?? Infinity) - (b.latencyMs ?? Infinity),
  );
  const active = new Set(ranked.slice(0, limit));
  return {
    activeList: nodes.filter((n) => active.has(n)),
    restingList: nodes.filter((n) => !active.has(n)),
  };
}

export function selectionFailure(error: unknown, status?: number): string {
  const message = (error instanceof Error ? error.message : String(error))
    .replace(/^api\s*error\s*:?\s*/i, "")
    .trim();
  if (
    /failed to fetch|load failed|networkerror|network request failed|failed to reach luminad/i.test(message)
  )
    return "Lost contact with the service. Check the selected server after reconnecting.";
  if (!message || /^request failed \(\d+\)$/i.test(message)) {
    const code = status && status >= 400 ? ` (HTTP ${status})` : "";
    return `The service did not confirm the switch${code}. Check the core logs and try again.`;
  }
  return message;
}
