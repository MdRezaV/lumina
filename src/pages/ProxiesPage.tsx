import { useMemo, useState } from "react";
import {
  Activity,
  CheckCircle2,
  Loader2,
  Search,
  Zap,
} from "lucide-react";
import { SignalBars } from "../components/SignalBars";
import { latencyTone } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";

type SortBy = "default" | "latency" | "name";

export function ProxiesPage() {
  const {
    activeProfile,
    activeNode,
    selectProxyNode,
    testNodeLatency,
    testAllLatencies,
    setAddModalOpen,
  } = useLumina();

  const [query, setQuery] = useState("");
  const [protocolFilter, setProtocolFilter] = useState<string>("all");
  const [sortBy, setSortBy] = useState<SortBy>("default");
  const [testingAll, setTestingAll] = useState(false);
  const [testingId, setTestingId] = useState<string | null>(null);

  const availableProtocols = useMemo(() => {
    if (!activeProfile) return [];
    const set = new Set(activeProfile.nodes.map((n) => n.protocol));
    return Array.from(set);
  }, [activeProfile]);

  const nodes = useMemo(() => {
    if (!activeProfile) return [];
    const q = query.trim().toLowerCase();
    const filtered = activeProfile.nodes.filter((n) => {
      if (protocolFilter !== "all" && n.protocol !== protocolFilter) {
        return false;
      }
      if (
        q &&
        !n.name.toLowerCase().includes(q) &&
        !n.protocol.toLowerCase().includes(q) &&
        !n.server.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
    if (sortBy === "latency") {
      return [...filtered].sort((a, b) => {
        const la = a.latencyMs ?? Number.MAX_SAFE_INTEGER;
        const lb = b.latencyMs ?? Number.MAX_SAFE_INTEGER;
        return la - lb;
      });
    }
    if (sortBy === "name") {
      return [...filtered].sort((a, b) => a.name.localeCompare(b.name));
    }
    return filtered;
  }, [activeProfile, query, protocolFilter, sortBy]);

  if (!activeProfile) {
    return (
      <div className="h-full flex flex-col items-center justify-center gap-3 p-8 text-center">
        <div className="text-sm font-semibold text-[var(--text-primary)]">
          No Active Profile
        </div>
        <div className="text-xs text-[var(--text-secondary)] max-w-sm">
          Add or select a profile first to browse and test proxy nodes.
        </div>
        <button
          type="button"
          onClick={() => setAddModalOpen(true)}
          className="px-4 py-2 rounded-xl bg-[var(--accent)] text-white text-xs font-semibold cursor-pointer"
        >
          Add Profile
        </button>
      </div>
    );
  }

  const handleTestAll = async () => {
    if (testingAll) return;
    setTestingAll(true);
    try {
      await testAllLatencies(activeProfile.id);
    } finally {
      setTestingAll(false);
    }
  };

  const handlePickFastest = async () => {
    const withLatency = activeProfile.nodes
      .filter((n) => n.latencyMs !== null && n.latencyMs !== undefined)
      .sort((a, b) => (a.latencyMs ?? 99999) - (b.latencyMs ?? 99999));
    if (withLatency.length > 0) {
      await selectProxyNode(activeProfile.id, withLatency[0].id);
    } else {
      await handleTestAll();
    }
  };

  return (
    <div className="h-full flex flex-col p-6 gap-4 overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold text-[var(--text-primary)]">
            Proxies
          </h1>
          <p className="text-xs text-[var(--text-secondary)]">
            {activeProfile.name} • {nodes.length} of {activeProfile.nodes.length} servers
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={handlePickFastest}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl surface-card text-xs font-medium text-[var(--text-primary)] interactive-hover cursor-pointer"
          >
            <Zap className="w-3.5 h-3.5 text-amber-500" aria-hidden="true" />
            <span>Fastest</span>
          </button>
          <button
            type="button"
            onClick={handleTestAll}
            disabled={testingAll}
            className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-[var(--accent)] text-white text-xs font-semibold hover:opacity-95 disabled:opacity-60 cursor-pointer"
          >
            {testingAll ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Activity className="w-3.5 h-3.5" aria-hidden="true" />
            )}
            <span>{testingAll ? "Testing..." : "Test All"}</span>
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2.5">
        <div className="relative flex-1 min-w-[200px]">
          <Search
            className="w-4 h-4 text-[var(--text-muted)] absolute left-3.5 top-1/2 -translate-y-1/2"
            aria-hidden="true"
          />
          <input
            type="text"
            aria-label="Filter proxy servers"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter by name, protocol, or server..."
            className="surface-input w-full pl-9 pr-3.5 py-2 rounded-xl text-xs placeholder:text-[var(--text-muted)] focus:outline-none"
          />
        </div>

        <select
          aria-label="Sort proxies"
          value={sortBy}
          onChange={(e) => setSortBy(e.target.value as SortBy)}
          className="surface-input px-3 py-2 rounded-xl text-xs focus:outline-none"
        >
          <option value="default">Sort: Default</option>
          <option value="latency">Sort: Latency</option>
          <option value="name">Sort: Name</option>
        </select>
      </div>

      {availableProtocols.length > 1 && (
        <div className="flex flex-wrap items-center gap-1.5">
          {["all", ...availableProtocols].map((proto) => {
            const active = protocolFilter === proto;
            return (
              <button
                key={proto}
                type="button"
                onClick={() => setProtocolFilter(proto)}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold uppercase transition-colors cursor-pointer ${
                  active
                    ? "bg-[var(--accent)] text-white"
                    : "bg-[var(--bg-pill)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {proto}
              </button>
            );
          })}
        </div>
      )}

      <div className="flex-1 overflow-y-auto pr-1">
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
          {nodes.map((node) => {
            const isSelected = activeNode?.id === node.id;
            const lat = latencyTone(node.latencyMs);
            const isTesting = testingId === node.id;
            return (
              <div
                key={node.id}
                role="button"
                tabIndex={0}
                aria-pressed={isSelected}
                onClick={() => selectProxyNode(activeProfile.id, node.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    selectProxyNode(activeProfile.id, node.id);
                  }
                }}
                className={`relative surface-card rounded-2xl p-3.5 flex flex-col justify-between gap-3 transition-all cursor-pointer ${
                  isSelected
                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                    : "hover:border-[var(--border-hover)]"
                }`}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      {isSelected && (
                        <CheckCircle2
                          className="w-3.5 h-3.5 text-[var(--accent)] shrink-0"
                          aria-hidden="true"
                        />
                      )}
                      <span className="text-xs font-semibold text-[var(--text-primary)] truncate">
                        {node.name}
                      </span>
                    </div>
                    <div className="text-[11px] text-[var(--text-muted)] truncate mt-0.5 tabular-nums">
                      {node.server}:{node.port}
                    </div>
                  </div>
                </div>

                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5">
                    <span className="uppercase text-[10px] font-semibold px-1.5 py-0.5 rounded bg-[var(--bg-pill)] text-[var(--text-secondary)]">
                      {node.protocol}
                    </span>
                    <span className="uppercase text-[10px] font-medium px-1.5 py-0.5 rounded bg-[var(--bg-pill)] text-[var(--text-muted)]">
                      {node.transport.network}
                    </span>
                    {node.tls.realityPublicKey && (
                      <span className="text-[10px] font-semibold px-1.5 py-0.5 rounded bg-[var(--accent-soft)] text-[var(--accent)]">
                        REALITY
                      </span>
                    )}
                  </div>

                  <button
                    type="button"
                    aria-label={`Test latency for ${node.name}`}
                    onClick={async (e) => {
                      e.stopPropagation();
                      setTestingId(node.id);
                      try {
                        await testNodeLatency(activeProfile.id, node.id);
                      } finally {
                        setTestingId(null);
                      }
                    }}
                    className="flex items-center gap-1.5 px-2 py-1 rounded-lg bg-[var(--bg-pill)] hover:opacity-85 text-[11px] font-medium tabular-nums cursor-pointer"
                  >
                    <SignalBars latencyMs={node.latencyMs} />
                    <span className={lat.colorClass}>
                      {isTesting ? "..." : lat.label}
                    </span>
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
