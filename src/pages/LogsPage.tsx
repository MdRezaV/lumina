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
  const { logs, settings, saveSettings, clearLogs, showToast } = useLumina();
  const filter: LogLevel | "all" = LEVEL_TABS.some(
    (t) => t.id === settings.logLevelFilter
  )
    ? (settings.logLevelFilter as LogLevel | "all")
    : "all";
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
    <div className="h-full flex flex-col p-4 sm:p-6 gap-4 overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-medium tracking-tight text-[var(--text-primary)]">
            Logs
          </h1>
          <p className="text-sm text-[var(--text-secondary)] mt-0.5">
            Live{" "}
            {settings.coreType === "xray"
              ? "xray"
              : settings.coreType === "pattCore"
                ? "pattcore"
                : "sing-box"}{" "}
            core and connection diagnostics
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setPaused((p) => !p)}
            className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
          >
            {paused ? (
              <Play className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            ) : (
              <Pause className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            )}
            <span>{paused ? "Resume" : "Pause"}</span>
          </button>
          <button
            type="button"
            onClick={copyAll}
            className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
          >
            <Copy className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            <span>Copy</span>
          </button>
          <button
            type="button"
            onClick={clearLogs}
            className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium text-[var(--negative)] cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            <span>Clear</span>
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative flex-1 min-w-0 basis-[160px]">
          <Search
            className="w-4 h-4 text-[var(--text-muted)] absolute left-3 top-1/2 -translate-y-1/2"
            strokeWidth={1.5}
            aria-hidden="true"
          />
          <input
            type="text"
            aria-label="Search logs"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search"
            className="surface-input w-full h-10 pl-9 pr-3.5 rounded-lg text-sm placeholder:text-[var(--text-muted)]"
          />
        </div>

        <div className="flex flex-wrap items-center gap-1 p-1 rounded-lg surface-card">
          {LEVEL_TABS.map((t) => {
            const active = filter === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() =>
                  saveSettings({ ...settings, logLevelFilter: t.id })
                }
                className={`h-8 px-3 rounded-md text-[13px] transition-colors duration-150 tabular-nums cursor-pointer ${
                  active
                    ? "surface-raised font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-muted)] interactive-hover hover:text-[var(--text-primary)]"
                }`}
              >
                {t.label} <span>{counts[t.id]}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex-1 surface-card rounded-xl p-4 overflow-y-auto font-mono text-[13px] space-y-1">
        {visibleLogs.length === 0 ? (
          <div className="h-full flex items-center justify-center text-[var(--text-muted)]">
            No log entries
          </div>
        ) : (
          visibleLogs.map((l, idx) => (
            <div
              key={idx}
              className="flex items-start gap-3 leading-relaxed px-2 py-0.5 rounded interactive-hover"
            >
              <span className="text-[var(--text-muted)] shrink-0 tabular-nums">
                {l.timestamp}
              </span>
              <span
                className={`uppercase font-medium shrink-0 w-11 ${
                  l.level === "error"
                    ? "text-[var(--negative)]"
                    : l.level === "warn"
                      ? "text-[var(--warning)]"
                      : l.level === "debug"
                        ? "text-[var(--text-muted)]"
                        : "text-[var(--positive)]"
                }`}
              >
                {l.level}
              </span>
              <span className="text-[var(--text-secondary)] shrink-0">
                [{l.source}]
              </span>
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
