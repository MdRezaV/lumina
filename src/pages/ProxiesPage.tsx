import { useMemo, useState } from "react";
import { Activity, Check, Loader2, Search, Zap } from "lucide-react";
import { Select } from "../components/Select";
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
        <div className="text-sm font-medium text-[var(--text-primary)]">
          No active profile
        </div>
        <div className="text-xs text-[var(--text-secondary)] max-w-sm">
          Add or select a profile to browse and test servers
        </div>
        <button
          type="button"
          onClick={() => setAddModalOpen(true)}
          className="btn-primary h-9 px-4 rounded-lg text-xs font-medium cursor-pointer"
        >
          Add profile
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
          <h1 className="text-lg font-medium text-[var(--text-primary)]">
            Proxies
          </h1>
          <p className="text-xs text-[var(--text-muted)] font-mono tabular-nums">
            {activeProfile.name} · {nodes.length}/{activeProfile.nodes.length} servers
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={handlePickFastest}
            className="btn-secondary h-8 flex items-center gap-1.5 px-3 rounded-lg text-xs font-medium cursor-pointer"
          >
            <Zap className="w-3.5 h-3.5 text-[var(--text-secondary)]" strokeWidth={1.5} aria-hidden="true" />
            <span>Fastest</span>
          </button>
          <button
            type="button"
            onClick={handleTestAll}
            disabled={testingAll}
            className="btn-primary h-8 flex items-center gap-1.5 px-3 rounded-lg text-xs font-medium disabled:opacity-60 cursor-pointer"
          >
            {testingAll ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
            ) : (
              <Activity className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            )}
            <span>{testingAll ? "Testing" : "Test all"}</span>
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative flex-1 min-w-[200px]">
          <Search
            className="w-4 h-4 text-[var(--text-muted)] absolute left-3 top-1/2 -translate-y-1/2"
            strokeWidth={1.5}
            aria-hidden="true"
          />
          <input
            type="text"
            aria-label="Search servers"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search"
            className="surface-input w-full h-9 pl-9 pr-3 rounded-lg text-xs placeholder:text-[var(--text-muted)]"
          />
        </div>

        <Select<SortBy>
          ariaLabel="Sort proxies"
          value={sortBy}
          onChange={setSortBy}
          className="w-36"
          options={[
            { value: "default", label: "Sort: Default" },
            { value: "latency", label: "Sort: Latency" },
            { value: "name", label: "Sort: Name" },
          ]}
        />
      </div>

      {availableProtocols.length > 1 && (
        <div className="flex flex-wrap items-center gap-1">
          {["all", ...availableProtocols].map((proto) => {
            const active = protocolFilter === proto;
            return (
              <button
                key={proto}
                type="button"
                onClick={() => setProtocolFilter(proto)}
                className={`h-7 px-2.5 rounded-md font-mono text-xs transition-colors duration-150 cursor-pointer ${
                  active
                    ? "surface-raised font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-muted)] interactive-hover hover:text-[var(--text-primary)]"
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
                className={`rounded-xl p-4 flex flex-col justify-between gap-3 cursor-pointer transition-colors duration-150 ${
                  isSelected
                    ? "surface-raised border-[var(--border-strong)]"
                    : "surface-card hover:border-[var(--border-strong)]"
                }`}
              >
                <div className="min-w-0 space-y-1">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13px] font-medium text-[var(--text-primary)] truncate">
                      {node.name}
                    </span>
                    {isSelected && (
                      <Check
                        className="w-3.5 h-3.5 text-[var(--positive)] shrink-0"
                        strokeWidth={2}
                        aria-hidden="true"
                      />
                    )}
                  </div>
                  <div className="font-mono text-xs text-[var(--text-muted)] truncate tabular-nums">
                    {node.server}:{node.port}
                  </div>
                </div>

                <div className="flex items-center justify-between gap-2">
                  <span className="font-mono text-xs text-[var(--text-muted)] truncate">
                    {node.protocol} · {node.transport.network}
                    {node.tls.realityPublicKey ? " · reality" : ""}
                  </span>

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
                    className="h-7 flex items-center gap-1.5 px-2 rounded-md interactive-hover font-mono text-xs tabular-nums cursor-pointer"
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
