import { useEffect, useMemo, useRef, useState } from "react";
import { Copy, Pause, Play, Search, Trash2 } from "lucide-react";
import { useLumina } from "../store/useLuminaStore";
import type { LogLevel } from "../types/lumina";

export function LogsPage() {
  const { logs, clearLogs, showToast } = useLumina();
  const [filter, setFilter] = useState<LogLevel | "all">("all");
  const [query, setQuery] = useState("");
  const [paused, setPaused] = useState(false);
  const bottomRef = useRef<HTMLDivElement>(null);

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
      .map((l) => `[${l.timestamp}] [${l.level.toUpperCase()}] [${l.source}] ${l.message}`)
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
            onClick={() => setPaused((p) => !p)}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl surface-card text-xs font-medium text-[var(--text-primary)] cursor-pointer"
          >
            {paused ? (
              <Play className="w-3.5 h-3.5 text-emerald-400" />
            ) : (
              <Pause className="w-3.5 h-3.5 text-amber-400" />
            )}
            <span>{paused ? "Resume" : "Pause"}</span>
          </button>
          <button
            onClick={copyAll}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl surface-card text-xs font-medium text-[var(--text-primary)] cursor-pointer"
          >
            <Copy className="w-3.5 h-3.5" />
            <span>Copy</span>
          </button>
          <button
            onClick={clearLogs}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl surface-card text-xs font-medium text-rose-400 hover:border-rose-400/40 cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" />
            <span>Clear</span>
          </button>
        </div>
      </div>

      <div className="flex items-center gap-3">
        <div className="relative flex-1">
          <Search className="w-4 h-4 text-[var(--text-muted)] absolute left-3.5 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search log messages..."
            className="w-full pl-9 pr-3.5 py-2 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
          />
        </div>
        <select
          value={filter}
          onChange={(e) => setFilter(e.target.value as LogLevel | "all")}
          className="px-3 py-2 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)]"
        >
          <option value="all">All Levels</option>
          <option value="info">Info</option>
          <option value="warn">Warn</option>
          <option value="error">Error</option>
          <option value="debug">Debug</option>
        </select>
      </div>

      <div className="flex-1 surface-card rounded-2xl p-4 overflow-y-auto font-mono text-[11.5px] space-y-1">
        {visibleLogs.length === 0 ? (
          <div className="h-full flex items-center justify-center text-[var(--text-muted)]">
            No log entries yet.
          </div>
        ) : (
          visibleLogs.map((l, idx) => (
            <div key={idx} className="flex items-start gap-2.5 leading-relaxed">
              <span className="text-[var(--text-muted)] shrink-0 tabular-nums">
                {l.timestamp}
              </span>
              <span
                className={`uppercase font-semibold shrink-0 w-11 ${
                  l.level === "error"
                    ? "text-rose-400"
                    : l.level === "warn"
                      ? "text-amber-400"
                      : l.level === "debug"
                        ? "text-slate-400"
                        : "text-emerald-400"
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
