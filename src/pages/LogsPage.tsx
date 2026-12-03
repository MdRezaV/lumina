import { useEffect, useMemo, useRef, useState } from "react";
import { Copy, Pause, Play, Search, Trash2 } from "lucide-react";
import { useLumina } from "../store/useLuminaStore";
import type { LogLevel } from "../types/lumina";

const LEVEL_TABS: { id: LogLevel | "all"; label: string }[] = [
  { id: "all", label: "All" },
  { id: "info", label: "Info" },
  { id: "warn", label: "Warn" },
  { id: "error", label: "Error" },
  { id: "debug", label: "Debug" },
];

export function LogsPage() {
  const { logs, clearLogs, showToast } = useLumina();
  const [filter, setFilter] = useState<LogLevel | "all">("all");
  const [query, setQuery] = useState("");
  const [paused, setPaused] = useState(false);
  const bottomRef = useRef<HTMLDivElement>(null);

  const counts = useMemo(() => {
    const map: Record<LogLevel | "all", number> = {
      all: logs.length,
      info: 0,
      warn: 0,
      error: 0,
      debug: 0,
    };
    for (const l of logs) {
      map[l.level] += 1;
    }
    return map;
  }, [logs]);

  const visibleLogs = useMemo(() => {
    const q = query.trim().toLowerCase();
    return logs.filter((l) => {
      if (filter !== "all" && l.level !== filter) return false;
      if (
        q &&
        !l.message.toLowerCase().includes(q) &&
        !l.source.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [logs, filter, query]);

  useEffect(() => {
    if (!paused) {
      bottomRef.current?.scrollIntoView({ behavior: "smooth" });
    }
  }, [visibleLogs.length, paused]);

  const copyAll = () => {
    const text = visibleLogs
      .map(
        (l) =>
          `[${l.timestamp}] [${l.level.toUpperCase()}] [${l.source}] ${l.message}`
      )
      .join("\n");
    navigator.clipboard.writeText(text);
    showToast("Logs copied to clipboard", "success");
  };

  return (
    <div className="h-full flex flex-col p-6 gap-4 overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold text-[var(--text-primary)]">
            Logs
          </h1>
          <p className="text-xs text-[var(--text-secondary)]">
            Live sing-box core & connection diagnostics
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setPaused((p) => !p)}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl surface-card text-xs font-medium text-[var(--text-primary)] interactive-hover cursor-pointer"
          >
            {paused ? (
              <Play className="w-3.5 h-3.5 text-emerald-500" aria-hidden="true" />
            ) : (
              <Pause className="w-3.5 h-3.5 text-amber-500" aria-hidden="true" />
            )}
            <span>{paused ? "Resume" : "Pause"}</span>
          </button>
          <button
            type="button"
            onClick={copyAll}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl surface-card text-xs font-medium text-[var(--text-primary)] interactive-hover cursor-pointer"
          >
            <Copy className="w-3.5 h-3.5" aria-hidden="true" />
            <span>Copy</span>
          </button>
          <button
            type="button"
            onClick={clearLogs}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl surface-card text-xs font-medium text-rose-500 hover:border-rose-500/40 cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" aria-hidden="true" />
            <span>Clear</span>
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <div className="relative flex-1 min-w-[200px]">
          <Search
            className="w-4 h-4 text-[var(--text-muted)] absolute left-3.5 top-1/2 -translate-y-1/2"
            aria-hidden="true"
          />
          <input
            type="text"
            aria-label="Search log messages"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search log messages..."
            className="surface-input w-full pl-9 pr-3.5 py-2 rounded-xl text-xs placeholder:text-[var(--text-muted)] focus:outline-none"
          />
        </div>

        <div className="flex items-center gap-1 p-1 rounded-xl surface-card">
          {LEVEL_TABS.map((t) => {
            const active = filter === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setFilter(t.id)}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold transition-colors cursor-pointer ${
                  active
                    ? "bg-[var(--accent)] text-white"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {t.label} ({counts[t.id]})
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex-1 surface-card rounded-2xl p-4 overflow-y-auto font-mono text-[11.5px] space-y-1">
        {visibleLogs.length === 0 ? (
          <div className="h-full flex items-center justify-center text-[var(--text-muted)]">
            No log entries yet.
          </div>
        ) : (
          visibleLogs.map((l, idx) => (
            <div
              key={idx}
              className="flex items-start gap-2.5 leading-relaxed px-2 py-0.5 rounded interactive-hover"
            >
              <span className="text-[var(--text-muted)] shrink-0 tabular-nums">
                {l.timestamp}
              </span>
              <span
                className={`uppercase font-semibold shrink-0 w-11 ${
                  l.level === "error"
                    ? "text-rose-500"
                    : l.level === "warn"
                      ? "text-amber-500"
                      : l.level === "debug"
                        ? "text-[var(--text-muted)]"
                        : "text-emerald-500"
                }`}
              >
                {l.level}
              </span>
              <span className="text-[var(--accent)] shrink-0">[{l.source}]</span>
              <span className="text-[var(--text-primary)] break-all">
                {l.message}
              </span>
            </div>
          ))
        )}
        <div ref={bottomRef} />
      </div>
    </div>
  );
}
