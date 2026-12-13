import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Activity, ArrowUpRight, ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { useMonitorHistory } from "@/hooks/useMonitorHistory";
import type { MonitorBucket, MonitorSnapshot, SetupView } from "@/types/lumina";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const RETENTION = 30 * DAY;
const dateFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const weekday = new Intl.DateTimeFormat(undefined, { weekday: "short" });
const localTime = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const fullDate = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const integer = new Intl.NumberFormat();
const percent = new Intl.NumberFormat(undefined, { style: "percent", maximumFractionDigits: 1 });

type Resolution = "weekly" | "daily" | "hourly" | "minutely";
const RESOLUTIONS: { value: Resolution; label: string }[] = [
  { value: "weekly", label: "Weekly" }, { value: "daily", label: "Daily" },
  { value: "hourly", label: "Hourly" }, { value: "minutely", label: "Minutely" },
];
const TONES = {
  healthy: "border-transparent bg-success",
  mixed: "border-transparent bg-success/50",
  degraded: "border-transparent bg-warning/75",
  failed: "border-transparent bg-destructive/75",
  gap: "border-dashed border-muted-foreground/70 bg-muted",
  empty: "border-hairline bg-muted/45",
};
const RESOLUTION_KEY = "lumina.monitoring.resolution";

function savedResolution(): Resolution {
  try {
    const saved = window.localStorage.getItem(RESOLUTION_KEY);
    return RESOLUTIONS.find(({ value }) => value === saved)?.value ?? "daily";
  } catch {
    return "daily";
  }
}

const LEGEND = [
  ["healthy", "All passed"], ["mixed", "Mostly passed"], ["degraded", "Mostly failed"],
  ["failed", "All failed"], ["gap", "No observation"], ["empty", "No checks"],
] as const;

function startOfDay(timestamp: number) {
  return new Date(timestamp).setHours(0, 0, 0, 0);
}

function addDays(timestamp: number, count: number) {
  const date = new Date(timestamp);
  return date.setDate(date.getDate() + count);
}

function mondayOffset(timestamp: number) {
  return (new Date(timestamp).getDay() + 6) % 7;
}

function navigationWindow(resolution: Resolution) {
  return resolution === "minutely" ? 120 * MINUTE : 168 * HOUR;
}

function localInputValue(timestamp: number, withTime: boolean) {
  const date = new Date(timestamp);
  const local = new Date(timestamp - date.getTimezoneOffset() * MINUTE).toISOString();
  return local.slice(0, withTime ? 16 : 10);
}

function bucketEdges(resolution: Resolution, cutoff: number, anchor: number) {
  if (resolution === "hourly" || resolution === "minutely") {
    const step = resolution === "hourly" ? HOUR : MINUTE;
    const clock = new Date(anchor);
    const end = anchor - clock.getMinutes() * (step === HOUR ? MINUTE : 0)
      - clock.getSeconds() * 1000 - clock.getMilliseconds() + step;
    const count = navigationWindow(resolution) / step;
    return Array.from({ length: count + 1 }, (_, i) => end - (count - i) * step);
  }

  const last = startOfDay(anchor);
  const firstDay = startOfDay(cutoff);
  const step = resolution === "weekly" ? 7 : 1;
  let first = resolution === "weekly" ? addDays(firstDay, -mondayOffset(firstDay)) : firstDay;
  const edges = [first];
  while (first <= last) {
    first = addDays(first, step);
    edges.push(first);
  }
  return edges;
}

function measured(bucket: MonitorBucket) {
  return bucket.success + bucket.httpErrors + bucket.unreachable + bucket.offline;
}

function tone(bucket?: MonitorBucket): keyof typeof TONES {
  if (!bucket) return "empty";
  const checks = measured(bucket);
  if (!checks) return "gap";
  if (bucket.success === checks) return "healthy";
  if (bucket.success === 0) return "failed";
  return bucket.success * 2 >= checks ? "mixed" : "degraded";
}

function successRate(bucket: MonitorBucket) {
  const checks = measured(bucket);
  return checks ? percent.format(bucket.success / checks) : "—";
}

function latency(value: number | null) {
  return value === null ? "—" : `${integer.format(value)} ms`;
}

function missedDuration(ms: number) {
  if (ms < MINUTE) return `${Math.max(1, Math.round(ms / 1000))} sec`;
  const minutes = Math.round(ms / MINUTE);
  const hours = Math.floor(minutes / 60);
  return hours ? `${integer.format(hours)} hr${minutes % 60 ? ` ${minutes % 60} min` : ""}` : `${minutes} min`;
}

function Legend() {
  return (
    <ul aria-label="Check activity legend" className="flex flex-wrap gap-x-3 gap-y-1.5 text-xs text-muted-foreground">
      {LEGEND.map(([status, label]) => (
        <li key={status} className="flex items-center gap-1.5">
          <span aria-hidden="true" className={`size-2.5 rounded-xs border ${TONES[status]}`} />
          {label}
        </li>
      ))}
    </ul>
  );
}

function BucketDetails({ start, end, bucket, recent }: { start: number; end: number; bucket?: MonitorBucket; recent: boolean }) {
  const counts = bucket && [
    ["Passed", bucket.success], ["HTTP errors", bucket.httpErrors], ["Unreachable", bucket.unreachable],
    ["Setup offline", bucket.offline], ["Skipped", bucket.skipped], ["Check errors", bucket.checkErrors],
  ].filter(([, count]) => Number(count) > 0);
  return (
    <div className="flex min-w-0 flex-col gap-2 rounded-md bg-field/60 px-3 py-2.5 text-xs">
      <div className="flex flex-wrap justify-between gap-x-4 gap-y-1">
        <p className="font-medium text-foreground">{fullDate.formatRange(start, end)}</p>
        {recent && <span className="text-muted-foreground">In progress</span>}
      </div>
      {bucket ? (
        <>
          <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 sm:grid-cols-4">
            {[
              ["Success rate", successRate(bucket)],
              ["Avg latency", latency(bucket.latencyCount ? bucket.latencyTotalMs / bucket.latencyCount : null)],
              ["Fastest", latency(bucket.minLatencyMs)],
              ["Slowest", latency(bucket.maxLatencyMs)],
            ].map(([label, value]) => (
              <div key={label} className="min-w-0">
                <dt className="text-muted-foreground">{label}</dt>
                <dd className="mt-0.5 font-mono text-sm tabular-nums">{value}</dd>
              </div>
            ))}
          </dl>
          <p className="text-muted-foreground">
            {counts?.map(([label, count]) => `${label} ${integer.format(Number(count))}`).join(" · ")}
            {!!counts?.length && bucket.unobservedMs > 0 && " · "}
            {bucket.unobservedMs > 0 && `Monitoring gap ${missedDuration(bucket.unobservedMs)}`}
          </p>
          {bucket.lastError && (
            <p className="truncate text-muted-foreground" title={bucket.lastError}>Last issue {bucket.lastError}</p>
          )}
        </>
      ) : <p className="text-muted-foreground">No checks recorded in this period.</p>}
    </div>
  );
}

function SetupMatrix({
  name, edges, series, resolution, now,
}: {
  name: string;
  edges: number[];
  series?: Record<number, MonitorBucket>;
  resolution: Resolution;
  now: number;
}) {
  const [chosen, setChosen] = useState<number>();
  const [hovered, setHovered] = useState<number>();
  const viewport = useRef<HTMLDivElement>(null);
  const buttons = useRef(new Map<number, HTMLButtonElement>());
  const starts = edges.slice(0, -1);
  const latest = [...starts].reverse().find((time) => series?.[time]) ?? starts[starts.length - 1];
  const selected = chosen !== undefined && starts.includes(chosen) ? chosen : latest;
  const active = hovered !== undefined && starts.includes(hovered) ? hovered : selected;
  const activeIndex = starts.indexOf(active);
  const weekly = resolution === "weekly";
  const step = weekly ? 1 : 7;
  const padding = resolution === "daily" ? mondayOffset(starts[0]) : 0;

  useEffect(() => {
    if (viewport.current) viewport.current.scrollLeft = viewport.current.scrollWidth;
  }, [starts[0]]);

  function move(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    const moveBy: Record<string, number> = {
      ArrowDown: 1, ArrowUp: -1, ArrowLeft: -step, ArrowRight: step,
      Home: -starts.length, End: starts.length,
    };
    const offset = moveBy[event.key];
    if (offset === undefined) return;
    event.preventDefault();
    buttons.current.get(starts[Math.min(starts.length - 1, Math.max(0, index + offset))])?.focus();
  }

  return (
    <Card className="min-w-0 gap-3 p-4">
      <h3 className="break-words font-heading text-base font-semibold">{name}</h3>
      <div className="grid min-w-0 items-start gap-3 xl:grid-cols-[minmax(0,1fr)_minmax(15rem,0.8fr)]">
      <div ref={viewport} className="min-w-0 overflow-x-auto px-1 pb-1 pt-1">
        <div className="w-max">
        <div className="flex w-full justify-between gap-4 pb-2 text-[11px] text-muted-foreground">
          <span>{resolution === "minutely" ? localTime.format(starts[0]) : dateFormat.format(starts[0])}</span>
          <span>{resolution === "minutely" ? localTime.format(edges[edges.length - 1]) : dateFormat.format(Math.min(now, edges[edges.length - 1] - 1))}</span>
        </div>
        <div className="flex w-max items-start gap-2">
          {resolution === "daily" && (
            <div aria-hidden="true" className="grid grid-rows-7 gap-1.5 text-[10px] leading-[1.125rem] text-muted-foreground">
              {Array.from({ length: 7 }, (_, i) => <span key={i} className="h-4.5">{i % 2 === 0 ? weekday.format(addDays(starts[0], i - padding)) : ""}</span>)}
            </div>
          )}
          <div role="group" aria-label={`Check matrix for ${name}`}
            className="grid grid-flow-col auto-cols-[1.125rem] gap-1.5"
            style={{ gridTemplateRows: `repeat(${step}, 1.125rem)` }}>
            {Array.from({ length: padding }, (_, i) => <span aria-hidden="true" key={i} />)}
            {starts.map((time, index) => {
              const bucket = series?.[time];
              const partialGap = bucket && bucket.unobservedMs > 0 && measured(bucket) > 0;
              const label = [
                fullDate.formatRange(time, edges[index + 1]),
                bucket ? (measured(bucket) ? `${successRate(bucket)} succeeded` : "No observation") : "No checks",
                bucket?.unobservedMs && `monitoring gap ${missedDuration(bucket.unobservedMs)}`,
              ].filter(Boolean).join(", ");
              return (
                <button key={time} type="button" aria-label={label}
                  ref={(button) => { if (button) buttons.current.set(time, button); else buttons.current.delete(time); }}
                  aria-pressed={selected === time} tabIndex={selected === time ? 0 : -1}
                  onClick={() => setChosen(time)}
                  onFocus={() => { setHovered(undefined); setChosen(time); }}
                  onPointerEnter={() => setHovered(time)} onPointerLeave={() => setHovered(undefined)}
                  onKeyDown={(event) => move(event, index)}
                  className={`relative size-4.5 rounded-xs border hover:ring-1 hover:ring-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring aria-pressed:ring-1 aria-pressed:ring-foreground aria-pressed:ring-offset-2 aria-pressed:ring-offset-card ${TONES[tone(bucket)]}`}>
                  {partialGap && <span aria-hidden="true" className="absolute inset-x-0.5 bottom-0.5 border-b border-dashed border-card" />}
                </button>
              );
            })}
          </div>
        </div>
      </div>
      </div>
      <BucketDetails start={active} end={edges[activeIndex + 1]} bucket={series?.[active]} recent={edges[activeIndex + 1] > now} />
      </div>
    </Card>
  );
}

export function MonitoringActivity({
  snapshot, setups, serverUrl,
}: {
  snapshot: MonitorSnapshot | null;
  setups: SetupView[];
  serverUrl: string;
}) {
  const [resolution, setResolution] = useState<Resolution>(savedResolution);
  const [anchor, setAnchor] = useState<number>();
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 15_000);
    return () => clearInterval(timer);
  }, []);
  const cutoff = now - RETENTION;
  const canNavigate = resolution === "hourly" || resolution === "minutely";
  const effectiveAnchor = canNavigate ? Math.max(cutoff, Math.min(now, anchor ?? now)) : now;
  const edges = bucketEdges(resolution, cutoff, effectiveAnchor);
  const { history, error } = useMonitorHistory(snapshot, edges, serverUrl);
  const website = snapshot?.config.url;
  const ids = snapshot?.config.setupIds ?? [];

  function navigate(direction: number) {
    const next = effectiveAnchor + direction * navigationWindow(resolution);
    setAnchor(next >= now ? undefined : Math.max(next, cutoff));
  }

  return (
    <section className="flex min-w-0 flex-col gap-3" aria-label="Website check activity">
      <div className="flex min-w-0 flex-wrap items-end justify-between gap-3">
        <div className="min-w-0">
          <h2 className="font-heading text-lg font-semibold">Check activity</h2>
          {website && <p className="mt-1 flex items-start gap-1 text-xs text-muted-foreground">
            <ArrowUpRight className="size-3.5 shrink-0" aria-hidden="true" /><span className="break-all">{website}</span>
          </p>}
        </div>
        <ToggleGroup type="single" size="sm" variant="outline" spacing={0} value={resolution} aria-label="History resolution"
          onValueChange={(value) => {
            if (value) {
              setResolution(value as Resolution);
              setAnchor(undefined);
              try { window.localStorage.setItem(RESOLUTION_KEY, value); } catch { /* Preferences can be unavailable. */ }
            }
          }}>
          {RESOLUTIONS.map(({ value, label }) => <ToggleGroupItem key={value} value={value} className="px-2.5">{label}</ToggleGroupItem>)}
        </ToggleGroup>
      </div>
      {canNavigate && (
        <div className="flex flex-wrap items-center gap-2">
          <Button type="button" variant="outline" size="icon-sm" aria-label="Previous period"
            disabled={effectiveAnchor <= cutoff} onClick={() => navigate(-1)}><ChevronLeft /></Button>
          <Input type={resolution === "minutely" ? "datetime-local" : "date"} aria-label="Jump to date"
            className="w-auto max-w-full text-xs" min={localInputValue(cutoff, resolution === "minutely")}
            max={localInputValue(now, resolution === "minutely")}
            value={localInputValue(effectiveAnchor, resolution === "minutely")}
            onChange={(event) => {
              const value = event.target.value;
              if (!value) return;
              const timestamp = new Date(resolution === "minutely" ? value : `${value}T23:59:00`).getTime();
              if (Number.isFinite(timestamp)) setAnchor(timestamp >= now ? undefined : Math.max(timestamp, cutoff));
            }} />
          <Button type="button" variant="outline" size="icon-sm" aria-label="Next period"
            disabled={anchor === undefined} onClick={() => navigate(1)}><ChevronRight /></Button>
          <Button type="button" variant="ghost" size="sm" disabled={anchor === undefined} onClick={() => setAnchor(undefined)}>Latest</Button>
        </div>
      )}
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <Legend />
        <span className="text-xs text-muted-foreground">30 days retained · Local time</span>
      </div>
      {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
      {website && ids.length > 0 ? (
        <div aria-busy={!history && !error} className="grid min-w-0 grid-cols-1 items-start gap-3">
          {ids.map((id) => (
            <SetupMatrix key={`${serverUrl}:${website}:${id}:${resolution}`} name={setups.find((setup) => setup.id === id)?.name ?? "Removed Setup"}
              edges={edges} series={history?.series[id]} resolution={resolution} now={now} />
          ))}
        </div>
      ) : (
        <div className="flex min-h-32 flex-col items-start justify-center gap-2 rounded-lg border border-dashed border-hairline px-5 py-6 text-muted-foreground">
          <Activity className="size-5" aria-hidden="true" />
          <p className="text-sm font-medium text-foreground">No check activity yet</p>
          <p className="text-xs">Enter a website and select the Setups you want to compare.</p>
        </div>
      )}
      {website && ids.length > 0 && <p className="text-xs text-muted-foreground">
        Success rate includes checks while the Setup was offline. Skips, check errors, and monitoring gaps are excluded.
      </p>}
    </section>
  );
}
