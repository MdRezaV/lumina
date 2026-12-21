import { memo, useEffect, useMemo, useRef, useState } from "react"
import type { UIEvent } from "react"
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
import { useLuminaLogs } from "../store/liveStore";
import type { LiveLogEntry } from "../store/liveStore";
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

/** How long the view waits between two automatic scrolls. */
const SCROLL_INTERVAL_MS = 200;

/** How close to the end the view has to be to follow the log again. */
const SCROLL_SLACK_PX = 32;

/**
 * One line of the log. The line and the name of its setup stay the same
 * while the buffer rolls over, so a new line does not draw the whole list
 * again.
 */
const LogRow = memo(function LogRow({
  entry,
  setupName,
}: {
  entry: LiveLogEntry;
  setupName?: string;
}) {
  return (
    <div className="flex flex-col gap-0.5 rounded-md px-2 py-1 transition-colors hover:bg-muted/60 sm:flex-row sm:items-start sm:gap-3 sm:py-0.5">
      <div className="flex shrink-0 items-center gap-2 sm:contents">
        <span className="tabular-nums text-muted-foreground">
          {entry.timestamp}
        </span>
        <span className={`font-medium uppercase ${LEVEL_CLASS[entry.level]}`}>
          {entry.level}
        </span>
        <span className="text-muted-foreground">[{entry.source}]</span>
        {setupName && (
          <span className="text-muted-foreground">{setupName}</span>
        )}
      </div>
      <span className="min-w-0 flex-1 break-all text-foreground">
        {entry.message}
      </span>
    </div>
  );
});

export function LogsPage() {
  const { settings, saveSettings, clearLogs, setups, showToast } = useLumina();
  const logs = useLuminaLogs();
  const filter: LogLevel | "all" = LEVEL_TABS.some(
    (t) => t.id === settings.logLevelFilter,
  )
    ? (settings.logLevelFilter as LogLevel | "all")
    : "all";
  const [query, setQuery] = useState("");
  const [paused, setPaused] = useState(false);
  const bottomRef = useRef<HTMLDivElement>(null);
  // Whether the view follows the log. It stops when the reader scrolls up.
  const atBottomRef = useRef(true);
  const scrollTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const lastScrollAtRef = useRef(0);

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

  const lastSeq = visibleLogs[visibleLogs.length - 1]?.seq ?? 0;

  // The log arrives line by line. Scrolling for every line piles up the
  // animations, so the view follows at most every few hundred milliseconds.
  useEffect(() => {
    if (paused || !atBottomRef.current) return;
    if (scrollTimerRef.current !== null) return;
    const wait = Math.max(
      0,
      SCROLL_INTERVAL_MS - (Date.now() - lastScrollAtRef.current),
    );
    scrollTimerRef.current = setTimeout(() => {
      scrollTimerRef.current = null;
      lastScrollAtRef.current = Date.now();
      bottomRef.current?.scrollIntoView({
        behavior: settings.disableAnimations ? "auto" : "smooth",
      });
    }, wait);
  }, [lastSeq, paused, settings.disableAnimations]);

  useEffect(
    () => () => {
      if (scrollTimerRef.current !== null) {
        clearTimeout(scrollTimerRef.current);
        scrollTimerRef.current = null;
      }
    },
    [],
  );

  const setupNames = useMemo(() => {
    const map = new Map<string, string>();
    for (const s of setups) {
      map.set(s.id, s.name);
    }
    return map;
  }, [setups]);

  const setupName = (setupId: string) =>
    setupNames.get(setupId) ?? setupId;

  const handleScroll = (event: UIEvent<HTMLDivElement>) => {
    const el = event.currentTarget;
    atBottomRef.current =
      el.scrollHeight - el.scrollTop - el.clientHeight <= SCROLL_SLACK_PX;
  };

  const copyAll = async () => {
    const text = visibleLogs
      .map(
        (l) =>
          `[${l.timestamp}] [${l.level.toUpperCase()}] [${l.source}] ${l.message}`,
      )
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      showToast("Logs copied to the clipboard", "success");
    } catch {
      showToast("Could not copy logs to clipboard", "error");
    }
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
              : settings.coreType === "leaf"
                ? "leaf"
                : settings.coreType === "mihomo"
                  ? "mihomo"
                  : settings.coreType === "concord"
                    ? "concord"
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
            <Button type="button" variant="outline" onClick={() => void copyAll()}>
              <Copy data-icon="inline-start" />
              Copy
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => void clearLogs().catch((e) => showToast(String(e), "error"))}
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
              onValueChange={(v) =>
                v &&
                void saveSettings({ logLevelFilter: v }).catch((e) =>
                  showToast(String(e), "error")
                )
              }
              className="flex-wrap"
            >
              {LEVEL_TABS.map((t) => (
                <ToggleGroupItem
                  key={t.id}
                  value={t.id}
                  className="h-8 gap-1.5 px-2.5 text-[13px] font-normal data-[state=on]:border-primary data-[state=on]:bg-primary/5 data-[state=on]:font-medium data-[state=on]:text-foreground"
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
                onScroll={handleScroll}
              >
                {visibleLogs.map((l) => (
                  <LogRow
                    key={l.seq}
                    entry={l}
                    setupName={
                      setups.length > 1 && l.setupId
                        ? setupName(l.setupId)
                        : undefined
                    }
                  />
                ))}
                <div ref={bottomRef} />
              </div>
            )}
          </div>
        </div>
      </PageBody>
    </div>
  );
}
