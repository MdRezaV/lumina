import type { ProxyNode } from "../types/lumina";
import { displayName, formatEndpoint } from "./format.ts";

/** Match each term against the fields users see, even on decorated subscriptions. */
export function serverMatcher(query: string) {
  const terms = query.trim().normalize("NFKC").toLowerCase().split(/\s+/).filter(Boolean);
  return (node: ProxyNode) => {
    if (!terms.length) return true;
    const label = [
      displayName(node.name),
      node.countryCode,
      node.protocol,
      formatEndpoint(node.server, node.port),
      node.transport.network,
    ]
      .join(" ")
      .toLowerCase();
    return terms.every((term) => label.includes(term));
  };
}
