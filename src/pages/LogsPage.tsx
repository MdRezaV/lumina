import { useEffect, useMemo, useRef, useState } from "react"
import { Copy, Pause, Play, Search, Trash2 } from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { Button } from "../components/ui/button"
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "../components/ui/empty"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "../components/ui/input-group"
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group";
import { useLumina } from "../store/useLuminaStore";
import type { LogLevel } from "../types/lumina";

const LEVEL_TABS: { id: LogLevel | "all"; label: string }[] = [
  { id: "all", label: "All" },
  { id: "info", label: "Info" },
  { id: "warn", label: "Warn" },
  { id: "error", label: "Error" },
  { id: "debug", label: "Debug" },
];

const LEVEL_CLASS: Record<LogLevel, string> = {
  error: "text-danger",
  warn: "text-warning",
  debug: "text-muted-foreground",
  info: "text-success",
};

export function LogsPage() {
  const { logs, settings, saveSettings, clearLogs, setups, showToast } =
    useLumina();
  const filter: LogLevel | "all" = LEVEL_TABS.some(
    (t) => t.id === settings.logLevelFilter,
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

  const setupName = (setupId: string) =>
    setups.find((s) => s.id === setupId)?.name ?? setupId;

  const copyAll = () => {
    const text = visibleLogs
      .map(
        (l) =>
          `[${l.timestamp}] [${l.level.toUpperCase()}] [${l.source}] ${l.message}`,
      )
      .join("\n");
    navigator.clipboard.writeText(text);
    showToast("Logs copied to the clipboard", "success");
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Logs"
        description={`Live ${
          settings.coreType === "xray"
            ? "xray"
            : settings.coreType === "pattCore"
              ? "pattcore"
              : "sing-box"
        } core output and connection diagnostics.`}
        actions={
          <>
            <Button type="button" variant="outline" onClick={() => setPaused((p) => !p)}>
              {paused ? (
                <Play data-icon="inline-start" />
              ) : (
                <Pause data-icon="inline-start" />
              )}
              {paused ? "Resume" : "Pause"}
            </Button>
            <Button type="button" variant="outline" onClick={copyAll}>
              <Copy data-icon="inline-start" />
              Copy
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={clearLogs}
              className="text-danger hover:text-danger"
            >
              <Trash2 data-icon="inline-start" />
              Clear
            </Button>
          </>
        }
      />

      <PageBody className="pb-0">
        <div className="mx-auto flex h-full w-full max-w-6xl flex-col gap-4 px-4 py-5 sm:px-6">
          <div className="flex flex-wrap items-center gap-2">
            <InputGroup className="h-9 min-w-[180px] flex-1">
              <InputGroupAddon align="inline-start">
                <Search
                  className="size-4 text-muted-foreground"
                  strokeWidth={1.6}
                  aria-hidden="true"
                />
              </InputGroupAddon>
              <InputGroupInput
                type="text"
                aria-label="Search logs"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search messages and sources"
              />
            </InputGroup>

            <ToggleGroup
              type="single"
              variant="outline"
              value={filter}
              onValueChange={(v) => v && saveSettings({ ...settings, logLevelFilter: v })}
              className="flex-wrap"
            >
              {LEVEL_TABS.map((t) => (
                <ToggleGroupItem
                  key={t.id}
                  value={t.id}
                  className="h-8 gap-1.5 px-2.5 text-[13px] font-normal data-[state=on]:border-primary/40 data-[state=on]:bg-primary/5 data-[state=on]:font-medium data-[state=on]:text-foreground"
                >
                  {t.label}
                  <span className="font-mono text-[11px] tabular-nums text-muted-foreground">
                    {counts[t.id]}
                  </span>
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          </div>

          <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-hairline bg-card">
            {visibleLogs.length === 0 ? (
              <Empty className="m-auto max-w-sm">
                <EmptyHeader>
                  <EmptyMedia variant="icon">
                    <Search aria-hidden="true" />
                  </EmptyMedia>
                  <EmptyTitle>No log entries</EmptyTitle>
                  <EmptyDescription>
                    Nothing matches the current filter yet. The core writes here
                    as it runs.
                  </EmptyDescription>
                </EmptyHeader>
              </Empty>
            ) : (
              <div
                className="min-h-0 flex-1 overflow-y-auto px-2 py-2 font-mono text-[12px] leading-relaxed"
                tabIndex={0}
                role="region"
                aria-label="Log output"
              >
                {visibleLogs.map((l, idx) => (
                  <div
                    key={`${l.timestamp}-${idx}`}
                    className="flex flex-col gap-0.5 rounded-md px-2 py-1 transition-colors hover:bg-muted/60 sm:flex-row sm:items-start sm:gap-3 sm:py-0.5"
                  >
                    <div className="flex shrink-0 items-center gap-2 sm:contents">
                      <span className="tabular-nums text-muted-foreground">
                        {l.timestamp}
                      </span>
                      <span
                        className={`font-medium uppercase ${LEVEL_CLASS[l.level]}`}
                      >
                        {l.level}
                      </span>
                      <span className="text-muted-foreground">[{l.source}]</span>
                      {setups.length > 1 && l.setupId && (
                        <span className="text-muted-foreground">
                          {setupName(l.setupId)}
                        </span>
                      )}
                    </div>
                    <span className="min-w-0 flex-1 break-all text-foreground">
                      {l.message}
                    </span>
                  </div>
                ))}
              </div>
            )}
            <div ref={bottomRef} />
          </div>
        </div>
      </PageBody>
    </div>
  );
}
