import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Activity, ArrowUpRight, Check, Clock3, Play, Radio, Square } from "lucide-react";
import { PageBody, PageHeader } from "@/components/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { HISTORY_LIMIT, SETUP_LIMIT, useWebsiteMonitor } from "@/hooks/useWebsiteMonitor";
import { useLumina } from "@/store/useLuminaStore";
import type { MonitorRound, WebsiteProbe } from "@/types/lumina";

const CHECK_INTERVALS = [15, 30, 60, 120, 300];
const ROWS = 7;
const CELLS = Math.ceil(HISTORY_LIMIT / ROWS) * ROWS;
const fullTime = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" });
const clock = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });

const TONES = {
  fast: "border-transparent bg-success",
  steady: "border-transparent bg-success/55",
  slow: "border-transparent bg-success/25",
  failed: "border-transparent bg-destructive/65",
  offline: "border-dashed border-muted-foreground/55 bg-muted",
  empty: "border-hairline bg-muted/50",
};

function resultTone(result?: WebsiteProbe) {
  if (!result || result.status === "busy" || result.status === "disconnected") return "offline";
  if (result.status !== "responding" || result.latencyMs == null) return "failed";
  if (result.latencyMs < 150) return "fast";
  if (result.latencyMs < 500) return "steady";
  return "slow";
}

function resultLabel(result?: WebsiteProbe) {
  if (!result) return "No endpoint result";
  switch (result.status) {
    case "responding":
    case "httpError": return `HTTP ${result.statusCode}`;
    case "disconnected": return "Setup offline";
    case "busy": return "Skipped";
    case "unreachable": return "No response";
  }
}

function duration(value?: number | null) {
  return value == null ? "—" : `${Math.round(value)} ms`;
}

function intervalLabel(seconds: number) {
  return seconds < 60 ? `${seconds} seconds` : `${seconds / 60} min`;
}

interface CheckCell {
  id: number;
  time: number;
  result?: WebsiteProbe;
  error: string | null;
}

function describeChecks(cells: CheckCell[]) {
  const attempted = cells.filter(({ result }) => result && result.status !== "busy").length;
  const latencies = cells.flatMap(({ result }) =>
    result?.status === "responding" && result.latencyMs !== null ? [result.latencyMs] : [],
  ).sort((a, b) => a - b);
  const middle = Math.floor(latencies.length / 2);
  const median = latencies.length
    ? latencies.length % 2 ? latencies[middle] : (latencies[middle - 1] + latencies[middle]) / 2
    : null;
  return { attempted, success: latencies.length, median, p95: latencies[Math.ceil(latencies.length * 0.95) - 1] };
}

function MatrixLegend() {
  const labels = [
    ["fast", "Under 150 ms"], ["steady", "150–499 ms"], ["slow", "500 ms+"],
    ["failed", "Failed"], ["offline", "Offline or skipped"], ["empty", "No check"],
  ] as const;
  return (
    <ul aria-label="Check activity legend" className="flex flex-wrap gap-x-4 gap-y-2 text-[11px] text-muted-foreground">
      {labels.map(([tone, label]) => (
        <li key={tone} className="flex items-center gap-1.5">
          <span aria-hidden="true" className={`size-2.5 rounded-xs border ${TONES[tone]}`} />
          {label}
        </li>
      ))}
    </ul>
  );
}

function CheckMatrix({ name, cells }: { name: string; cells: CheckCell[] }) {
  const [chosenId, setChosenId] = useState<number | null>(null);
  const [hoveredId, setHoveredId] = useState<number | null>(null);
  const viewport = useRef<HTMLDivElement>(null);
  const buttons = useRef(new Map<number, HTMLButtonElement>());
  const latest = cells[cells.length - 1];
  const chosen = cells.find((cell) => cell.id === chosenId) ?? latest;
  const inspected = cells.find((cell) => cell.id === hoveredId) ?? chosen;
  const amount = cells.length;

  useEffect(() => {
    const element = viewport.current;
    if (element && chosenId === null) element.scrollLeft = element.scrollWidth;
  }, [amount, chosenId]);

  const handleKey = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const keyMap: Record<string, number> = {
      ArrowDown: index + 1, ArrowUp: index - 1, ArrowLeft: index - ROWS,
      ArrowRight: index + ROWS, Home: 0, End: cells.length - 1,
    };
    const next = keyMap[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const target = cells[Math.min(cells.length - 1, Math.max(0, next))];
    if (target) {
      setChosenId(target.id);
      buttons.current.get(target.id)?.focus();
    }
  };

  return (
    <div className="min-w-0">
      <div ref={viewport} className="overflow-x-auto px-1 pb-2 pt-1">
        <div role="group" aria-label={`Check matrix for ${name}`} className="grid w-max grid-flow-col grid-rows-7 auto-cols-[1rem] gap-2">
          {Array.from({ length: Math.max(0, CELLS - cells.length) }, (_, index) => (
            <span key={`empty-${index}`} aria-hidden="true"
              className={`size-4 rounded-xs border ${TONES.empty}`} />
          ))}
          {cells.map((cell, index) => {
            const description = [
              fullTime.format(cell.time), resultLabel(cell.result),
              cell.result?.latencyMs != null ? duration(cell.result.latencyMs) : cell.error ?? cell.result?.error,
            ].filter(Boolean).join(", ");
            return (
              <button key={cell.id} type="button"
                ref={(button) => {
                  if (button) buttons.current.set(cell.id, button);
                  else buttons.current.delete(cell.id);
                }}
                title={description} aria-label={description}
                aria-pressed={chosen?.id === cell.id} tabIndex={chosen?.id === cell.id ? 0 : -1}
                onClick={() => setChosenId(cell.id)}
                onFocus={() => {
                  setHoveredId(null);
                  setChosenId(cell.id);
                }}
                onMouseEnter={() => setHoveredId(cell.id)}
                onMouseLeave={() => setHoveredId(null)}
                onKeyDown={(event) => handleKey(event, index)}
                className={`size-4 rounded-xs border hover:ring-1 hover:ring-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring aria-pressed:ring-1 aria-pressed:ring-foreground aria-pressed:ring-offset-2 aria-pressed:ring-offset-card ${TONES[cell.error ? "failed" : resultTone(cell.result)]}`}
              />
            );
          })}
        </div>
      </div>
      <div className="flex max-w-[27rem] flex-wrap justify-between gap-1 px-1 text-[11px] text-muted-foreground">
        <span>{amount > 0 ? clock.format(cells[0].time) : "Older"}</span>
        <span>{latest ? clock.format(latest.time) : "Latest"}</span>
      </div>
      <div className="mt-3 min-h-9 rounded-md bg-field px-3 py-2 text-xs text-muted-foreground">
        {inspected ? (
          <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
            <time className="font-mono tabular-nums">{fullTime.format(inspected.time)}</time>
            <span className="font-medium text-foreground">{resultLabel(inspected.result)}</span>
            {inspected.result?.latencyMs != null && <span>{duration(inspected.result.latencyMs)}</span>}
            {(inspected.result?.error || inspected.error) && <span>{inspected.result?.error ?? inspected.error}</span>}
          </div>
        ) : "Waiting for the first check"}
      </div>
    </div>
  );
}

function EndpointActivity({ id, name, rounds }: { id: string; name: string; rounds: MonitorRound[] }) {
  const cells = rounds.map((round) => ({
    id: round.id, time: round.time, result: round.results.find((result) => result.setupId === id), error: round.error,
  }));
  const summary = describeChecks(cells);
  const latest = cells[cells.length - 1]?.result;
  return (
    <Card className="min-w-0 gap-0 overflow-hidden py-0">
      <div className="flex min-w-0 flex-col gap-5 p-4 sm:p-5">
        <div className="flex min-w-0 flex-col gap-4">
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <h3 className="break-words font-heading text-base font-semibold">{name}</h3>
            {latest && (
              <Badge variant="outline" className={
                latest.status === "responding" ? "text-success"
                  : latest.status === "httpError" || latest.status === "unreachable" ? "text-destructive"
                  : "text-muted-foreground"
              }>{resultLabel(latest)}</Badge>
            )}
          </div>
          <dl className="grid grid-cols-4 gap-2 border-y border-hairline py-3 text-xs sm:gap-4">
            {[
              ["Latest", duration(latest?.latencyMs)],
              ["Median", duration(summary.median)],
              ["P95", duration(summary.p95)],
              ["Success", summary.attempted ? `${Math.round(summary.success / summary.attempted * 100)}%` : "—"],
            ].map(([label, value]) => (
              <div key={label}>
                <dt className="text-muted-foreground">{label}</dt>
                <dd className="mt-1 font-mono text-sm font-medium tabular-nums">{value}</dd>
              </div>
            ))}
          </dl>
          {summary.attempted > 0 && <p className="text-xs text-muted-foreground">{summary.success} of {summary.attempted} checks succeeded</p>}
        </div>
        <CheckMatrix name={name} cells={cells} />
      </div>
    </Card>
  );
}

export function MonitoringPage() {
  const { setups, serverUrl } = useLumina();
  const {
    config, normalizedUrl, snapshot, mode, saveStatus, busy, error, update, runAction, toggleSetup, selectRunning,
  } = useWebsiteMonitor(setups, serverUrl);
  const locked = mode !== "idle" || busy;
  const canStart = Boolean(snapshot && normalizedUrl && config.setupIds.length && !locked);
  const rounds = snapshot?.rounds ?? [];
  const failure = error ?? snapshot?.error;
  const live = mode === "repeat";
  const last = rounds[rounds.length - 1];

  return (
    <div className="flex h-full min-w-0 flex-col">
      <PageHeader title="Monitoring" description="Website availability and response times by Setup."
        actions={<Badge variant="outline" className="gap-1.5 rounded-md px-2.5 py-1 text-xs">
          <span aria-hidden="true" className={`size-1.5 rounded-full ${live ? "bg-success" : "bg-muted-foreground"}`} />
          {live ? "Monitoring" : mode === "once" ? "Checking once" : "Paused"}
        </Badge>}
      />
      <PageBody>
        <div className="mx-auto flex w-full max-w-6xl flex-col gap-7 px-4 py-6 sm:px-6">
          <Card className="gap-0 overflow-hidden py-0">
            <div className="grid min-w-0 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
              <form className="flex min-w-0 flex-col gap-4 border-b border-hairline p-4 sm:p-5 lg:border-r lg:border-b-0"
                onSubmit={(event) => {
                  event.preventDefault();
                  if (canStart) void runAction("start");
                }}>
                <Field>
                  <FieldLabel htmlFor="monitor-website">Website URL</FieldLabel>
                  <Input id="monitor-website" inputMode="url" autoComplete="off" disabled={!snapshot || locked}
                    value={config.url} onChange={(event) => update({ url: event.target.value })}
                    placeholder="https://example.com" aria-invalid={Boolean(config.url.trim() && !normalizedUrl)} />
                </Field>
                <div className="flex flex-wrap items-center gap-2.5">
                  <Select value={String(config.interval)}
                    onValueChange={(value) => update({ interval: Number(value) })}
                    disabled={!snapshot || locked}>
                    <SelectTrigger aria-label="Check interval" className="w-auto min-w-40 max-w-full"><SelectValue /></SelectTrigger>
                    <SelectContent>
                      <SelectGroup>
                        {CHECK_INTERVALS.map((seconds) => (
                          <SelectItem value={String(seconds)} key={seconds}>Every {intervalLabel(seconds)}</SelectItem>
                        ))}
                      </SelectGroup>
                    </SelectContent>
                  </Select>
                  {mode !== "idle" ? (
                    <Button type="button" variant="outline" disabled={busy} onClick={() => void runAction("stop")}>
                      <Square data-icon="inline-start" /> Stop monitoring
                    </Button>
                  ) : (
                    <>
                      <Button type="submit" disabled={!canStart}><Play data-icon="inline-start" /> Start monitoring</Button>
                      <Button type="button" variant="outline" disabled={!canStart}
                        onClick={() => void runAction("check")}>Check once</Button>
                    </>
                  )}
                </div>
                <p className="text-xs leading-relaxed text-muted-foreground">
                  Checks follow each Setup’s HTTP routing and continue in the background when you close Lumina’s window.
                </p>
              </form>
              <div className="flex min-w-0 flex-col gap-2 p-4 sm:p-5">
                <div className="flex items-center justify-between gap-2">
                  <h2 className="text-sm font-medium">Setups <span className="ml-1 text-xs text-muted-foreground">{config.setupIds.length} selected</span></h2>
                  <Button type="button" size="sm" variant="ghost"
                    disabled={!snapshot || locked || !setups.some((setup) => setup.status === "connected")}
                    onClick={selectRunning}>Select running</Button>
                </div>
                {setups.length === 0 ? (
                  <p className="py-2 text-xs text-muted-foreground">Create a Setup to begin monitoring.</p>
                ) : (
                  <div className="max-h-32 overflow-auto rounded-md border border-hairline">
                    {setups.map((setup) => {
                      const checked = config.setupIds.includes(setup.id);
                      return (
                        <label key={setup.id} className="flex min-w-0 items-center gap-2.5 border-b border-hairline px-3 py-2 last:border-b-0">
                          <Checkbox checked={checked} onCheckedChange={(value) => toggleSetup(setup.id, value === true)}
                            disabled={!snapshot || locked || (!checked && config.setupIds.length >= SETUP_LIMIT)} />
                          <span className="min-w-0 flex-1 break-words text-xs font-medium">{setup.name}</span>
                          <span className={`shrink-0 text-[11px] ${setup.status === "connected" ? "text-success" : "text-muted-foreground"}`}>
                            {setup.status === "connected" ? "Running" : "Offline"}
                          </span>
                        </label>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
            <div role="status" className="flex min-h-10 flex-wrap items-center gap-x-4 gap-y-1 border-t border-hairline bg-field/60 px-4 py-2 text-xs text-muted-foreground sm:px-5">
              {snapshot?.checking ? (
                <span className="inline-flex items-center gap-1.5"><Radio className="size-3.5" aria-hidden="true" /> Checking website…</span>
              ) : mode !== "idle" && snapshot?.nextAt ? (
                <span className="inline-flex items-center gap-1.5"><Clock3 className="size-3.5" aria-hidden="true" /> Next check at {clock.format(snapshot.nextAt)}</span>
              ) : snapshot && !failure && (
                <span className="inline-flex items-center gap-1.5">
                  {saveStatus === "saved" && <Check className="size-3.5" aria-hidden="true" />}
                  {saveStatus === "saving" ? "Saving settings…" : saveStatus === "error" ? "Settings could not be saved" : "Settings saved"}
                </span>
              )}
              {!snapshot && !failure && "Loading monitoring settings…"}
              {failure && <span className="break-words text-destructive">{failure}</span>}
            </div>
          </Card>

          <section className="flex min-w-0 flex-col gap-4" aria-label="Website check activity">
            <div className="flex min-w-0 flex-wrap items-end justify-between gap-2">
              <div className="min-w-0">
                <h2 className="font-heading text-lg font-semibold">Check activity</h2>
                {snapshot?.config.url && <div className="mt-1 flex min-w-0 items-start gap-1 text-xs text-muted-foreground">
                  <ArrowUpRight className="size-3.5 shrink-0" aria-hidden="true" />
                  <span className="break-all">{snapshot.config.url}</span>
                </div>}
              </div>
              <span className="text-xs text-muted-foreground">{last ? `Last check ${clock.format(last.time)} · latest ${HISTORY_LIMIT} rounds` : "One square per check"}</span>
            </div>
            <MatrixLegend />
            {snapshot && snapshot.config.setupIds.length > 0 ? (
              <div className="grid min-w-0 grid-cols-1 gap-4 min-[1320px]:grid-cols-2">
                {snapshot.config.setupIds.map((id) => (
                  <EndpointActivity key={id} id={id} name={setups.find((setup) => setup.id === id)?.name ?? "Removed Setup"} rounds={rounds} />
                ))}
              </div>
            ) : (
              <div className="flex min-h-32 flex-col items-start justify-center gap-2 rounded-lg border border-dashed border-hairline px-5 py-6 text-muted-foreground">
                <Activity className="size-5" aria-hidden="true" />
                <p className="text-sm font-medium text-foreground">No check activity yet</p>
                <p className="text-xs">Enter a website and select the Setups you want to compare.</p>
              </div>
            )}
          </section>
        </div>
      </PageBody>
    </div>
  );
}
