import { useEffect, useRef } from "react";
import { Activity, Clock3, Play, Radio, Square } from "lucide-react";
import { PageBody, PageHeader } from "@/components/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue,
} from "@/components/ui/select";
import {
  Table, TableBody, TableCell, TableHead, TableHeader, TableRow,
} from "@/components/ui/table";
import { HISTORY_LIMIT, SETUP_LIMIT, type ProbeRound, type WebsiteMonitor } from "@/hooks/useWebsiteMonitor";
import type { SetupView, ThemeMode, WebsiteProbe } from "@/types/lumina";

const CHECK_INTERVALS = [15, 30, 60, 120, 300];
const clockFormat = new Intl.DateTimeFormat(undefined, { timeStyle: "medium" });

function clockTime(value: number) {
  return clockFormat.format(value);
}

function intervalLabel(seconds: number) {
  return seconds < 60 ? `${seconds} seconds` : `${seconds / 60} min`;
}

function milliseconds(value?: number | null) {
  return value == null ? "—" : `${Math.round(value)} ms`;
}

interface Sample {
  time: number;
  result: WebsiteProbe;
}

function outcome(result: WebsiteProbe) {
  switch (result.status) {
    case "responding": return `HTTP ${result.statusCode}`;
    case "httpError": return `HTTP ${result.statusCode}`;
    case "disconnected": return "Setup offline";
    case "busy": return "Skipped";
    case "unreachable": return "No response";
  }
}

function setupSamples(rounds: ProbeRound[], setupId: string): Sample[] {
  return rounds.flatMap(({ time, results }) => results[setupId] ? [{ time, result: results[setupId] }] : []);
}

function describeSamples(samples: Sample[]) {
  const measured = samples.filter(({ result }) => result.status !== "busy");
  const latencies = measured.flatMap(({ result }) =>
    result.status === "responding" && result.latencyMs !== null ? [result.latencyMs] : [],
  ).sort((a, b) => a - b);
  const middle = Math.floor(latencies.length / 2);
  const median = latencies.length
    ? latencies.length % 2 ? latencies[middle] : (latencies[middle - 1] + latencies[middle]) / 2
    : null;
  return {
    passed: latencies.length,
    measured: measured.length,
    median,
    p95: latencies.length ? latencies[Math.ceil(latencies.length * 0.95) - 1] : null,
  };
}

function LatencyPlot({
  samples, scale, from, to, interval, label, theme,
}: {
  samples: Sample[];
  scale: number;
  from: number;
  to: number;
  interval: number;
  label: string;
  theme: ThemeMode;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const draw = () => {
      const width = canvas.clientWidth;
      const height = canvas.clientHeight;
      const context = canvas.getContext("2d");
      if (!width || !height || !context) return;
      const ratio = window.devicePixelRatio || 1;
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
      context.scale(ratio, ratio);

      const tokens = getComputedStyle(canvas);
      const grid = tokens.getPropertyValue("--border");
      const muted = tokens.getPropertyValue("--muted-foreground");
      const accent = tokens.getPropertyValue("--chart-1");
      const error = tokens.getPropertyValue("--chart-4");
      const left = 42;
      const right = width - 10;
      const top = 8;
      const bottom = height - 36;
      const x = (time: number) => left + (time - from) / Math.max(1, to - from) * (right - left);
      const y = (latency: number) => bottom - latency / scale * (bottom - top);

      context.font = `11px ${tokens.fontFamily}`;
      context.textBaseline = "middle";
      for (const fraction of [0, 0.5, 1]) {
        const py = y(scale * fraction);
        context.strokeStyle = grid;
        context.beginPath();
        context.moveTo(left, py);
        context.lineTo(right, py);
        context.stroke();
        context.fillStyle = muted;
        context.textAlign = "right";
        context.fillText(`${Math.round(scale * fraction)}`, left - 10, py);
      }
      context.textAlign = "left";
      context.fillText(clockTime(from), left, height - 9);
      if (to > from) {
        context.textAlign = "right";
        context.fillText(clockTime(to), right, height - 9);
      }

      context.strokeStyle = accent;
      context.lineWidth = 2;
      context.beginPath();
      let previous: Sample | undefined;
      for (const sample of samples) {
        const latency = sample.result.latencyMs;
        if (sample.result.status !== "responding" || latency === null) {
          previous = undefined;
          continue;
        }
        if (previous && sample.time - previous.time <= interval * 1750) {
          context.lineTo(x(sample.time), y(latency));
        } else {
          context.moveTo(x(sample.time), y(latency));
        }
        previous = sample;
      }
      context.stroke();

      for (const { time, result } of samples) {
        const px = x(time);
        if (result.status === "responding" && result.latencyMs !== null) {
          context.fillStyle = accent;
          context.beginPath();
          context.arc(px, y(result.latencyMs), 2.4, 0, 2 * Math.PI);
          context.fill();
        } else if (result.status === "httpError" || result.status === "unreachable") {
          const py = result.latencyMs === null ? bottom + 10 : y(result.latencyMs);
          context.strokeStyle = error;
          context.beginPath();
          context.moveTo(px - 3, py - 3);
          context.lineTo(px + 3, py + 3);
          context.moveTo(px + 3, py - 3);
          context.lineTo(px - 3, py + 3);
          context.stroke();
        } else {
          context.fillStyle = muted;
          context.fillRect(px - 2, bottom + 8, 4, 4);
        }
      }
    };
    const resize = new ResizeObserver(draw);
    const colorScheme = window.matchMedia("(prefers-color-scheme: dark)");
    resize.observe(canvas);
    colorScheme.addEventListener("change", draw);
    draw();
    return () => {
      resize.disconnect();
      colorScheme.removeEventListener("change", draw);
    };
  }, [from, interval, samples, scale, theme, to]);

  return (
    <canvas ref={canvasRef} role="img" aria-label={`Response times in milliseconds for ${label}`}
      className="h-32 w-full font-mono tabular-nums" />
  );
}

function EndpointHistory({
  name, samples, scale, from, to, interval, theme,
}: {
  name: string;
  samples: Sample[];
  scale: number;
  from: number;
  to: number;
  interval: number;
  theme: ThemeMode;
}) {
  const latest = samples[samples.length - 1]?.result;
  const summary = describeSamples(samples);
  return (
    <Card className="min-w-0 gap-0 overflow-hidden py-0">
      <div className="grid gap-4 px-4 py-4 sm:px-5 lg:grid-cols-[minmax(14rem,18rem)_minmax(0,1fr)] lg:items-center">
        <div className="flex min-w-0 flex-col gap-3">
          <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
            <h3 className="break-words font-heading text-sm font-semibold">{name}</h3>
            {latest && (
              <Badge variant="outline" className={
                latest.status === "responding" ? "text-success"
                  : latest.status === "unreachable" || latest.status === "httpError" ? "text-destructive"
                  : "text-muted-foreground"
              }>{outcome(latest)}</Badge>
            )}
          </div>
          <dl className="grid grid-cols-4 gap-2 text-xs">
            <div>
              <dt className="text-muted-foreground">Latest</dt>
              <dd className="mt-1 font-mono tabular-nums">{milliseconds(latest?.latencyMs)}</dd>
            </div>
            <div>
              <dt className="text-muted-foreground">Median</dt>
              <dd className="mt-1 font-mono tabular-nums">{milliseconds(summary.median)}</dd>
            </div>
            <div>
              <dt className="text-muted-foreground" title="95th percentile of successful response times">P95</dt>
              <dd className="mt-1 font-mono tabular-nums">{milliseconds(summary.p95)}</dd>
            </div>
            <div>
              <dt className="text-muted-foreground">Success</dt>
              <dd className="mt-1 font-mono tabular-nums">
                {summary.measured ? `${Math.round(summary.passed / summary.measured * 100)}%` : "—"}
              </dd>
            </div>
          </dl>
          <p className="break-words text-xs text-muted-foreground">
            {latest?.error ?? (summary.measured ? `${summary.passed} of ${summary.measured} checks succeeded` : "Waiting for the first check")}
          </p>
        </div>
        {samples.length > 0 && (
          <LatencyPlot samples={samples} scale={scale} from={from} to={to} interval={interval} label={name} theme={theme} />
        )}
      </div>
      {samples.length > 0 && (
        <details className="border-t border-hairline px-4 sm:px-5">
          <summary className="cursor-pointer py-2.5 text-xs font-medium text-muted-foreground">Recent checks</summary>
          <Table className="mb-2">
            <TableHeader>
              <TableRow>
                <TableHead>Time</TableHead>
                <TableHead>Result</TableHead>
                <TableHead className="text-right">Response time</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {samples.slice(-12).reverse().map(({ time, result }) => (
                <TableRow key={time}>
                  <TableCell className="font-mono text-xs">{clockTime(time)}</TableCell>
                  <TableCell className="text-xs" title={result.error ?? undefined}>{outcome(result)}</TableCell>
                  <TableCell className="text-right font-mono text-xs">{milliseconds(result.latencyMs)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </details>
      )}
    </Card>
  );
}

export function MonitoringPage({ monitor, setups, theme }: {
  monitor: WebsiteMonitor;
  setups: SetupView[];
  theme: ThemeMode;
}) {
  const {
    website, setWebsite, interval, setIntervalSeconds, selectedIds, toggleSetup, normalizedUrl,
    run, start, stop, checking, nextCheck, session, error,
  } = monitor;
  const canCheck = Boolean(normalizedUrl && selectedIds.length && !run);
  const rounds = session?.rounds ?? [];
  const highest = Math.max(50, ...rounds.flatMap((round) =>
    Object.values(round.results).map((result) => result.latencyMs ?? 0),
  ));
  const step = 10 ** Math.floor(Math.log10(highest / 2));
  const scale = Math.ceil(highest / (step * 2)) * step * 2;
  const from = rounds[0]?.time ?? 0;
  const to = rounds[rounds.length - 1]?.time ?? from;

  return (
    <div className="flex h-full min-w-0 flex-col">
      <PageHeader title="Monitoring" description="Compare website response times through your Setups." />
      <PageBody>
        <div className="mx-auto flex w-full max-w-6xl flex-col gap-6 px-4 py-6 sm:px-6">
          <Card className="gap-5 py-0">
            <div className="grid gap-5 p-4 sm:p-5 lg:grid-cols-[minmax(0,1fr)_minmax(16rem,23rem)]">
              <form className="flex min-w-0 flex-col gap-4" onSubmit={(event) => {
                event.preventDefault();
                if (canCheck) start(true);
              }}>
                <Field>
                  <FieldLabel htmlFor="monitor-website">Website URL</FieldLabel>
                  <Input id="monitor-website" inputMode="url" autoComplete="off" disabled={Boolean(run)}
                    value={website} onChange={(event) => setWebsite(event.target.value)}
                    placeholder="https://example.com" aria-invalid={Boolean(website.trim() && !normalizedUrl)} />
                </Field>
                <div className="flex flex-wrap items-end gap-3">
                  <Field className="w-full sm:w-36">
                    <FieldLabel htmlFor="monitor-interval">Check every</FieldLabel>
                    <Select value={String(interval)} onValueChange={(value) => setIntervalSeconds(Number(value))} disabled={Boolean(run)}>
                      <SelectTrigger id="monitor-interval" className="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectGroup>
                          {CHECK_INTERVALS.map((seconds) => (
                            <SelectItem value={String(seconds)} key={seconds}>{intervalLabel(seconds)}</SelectItem>
                          ))}
                        </SelectGroup>
                      </SelectContent>
                    </Select>
                  </Field>
                  {run ? (
                    <Button type="button" variant="outline" onClick={stop}>
                      <Square data-icon="inline-start" /> Stop
                    </Button>
                  ) : (
                    <>
                      <Button type="submit" disabled={!canCheck}>
                        <Play data-icon="inline-start" /> Start monitoring
                      </Button>
                      <Button type="button" variant="outline" disabled={!canCheck} onClick={() => start(false)}>
                        Check once
                      </Button>
                    </>
                  )}
                </div>
                <p className="text-xs text-muted-foreground">
                  Checks use HTTP HEAD through each Setup’s current routing. Monitoring continues while this window is open.
                </p>
              </form>
              <fieldset className="flex min-w-0 flex-col gap-2" disabled={Boolean(run)}>
                <legend className="mb-2 text-sm font-medium">Setups to monitor</legend>
                {setups.length === 0 ? (
                  <p className="text-xs text-muted-foreground">Create a Setup to begin monitoring.</p>
                ) : (
                  <div className="max-h-40 overflow-auto rounded-md border border-hairline">
                    {setups.map((setup) => {
                      const checked = selectedIds.includes(setup.id);
                      return (
                        <label key={setup.id} className="flex min-w-0 items-center gap-2.5 border-b border-hairline px-3 py-2 last:border-b-0">
                          <Checkbox
                            checked={checked}
                            onCheckedChange={(value) => toggleSetup(setup.id, value === true)}
                            disabled={Boolean(run) || (!checked && selectedIds.length >= SETUP_LIMIT)}
                          />
                          <span className="min-w-0 flex-1 break-words text-xs font-medium">{setup.name}</span>
                          <span className="shrink-0 text-[11px] text-muted-foreground">
                            {setup.status === "connected" ? "Running" : "Offline"}
                          </span>
                        </label>
                      );
                    })}
                  </div>
                )}
              </fieldset>
              {(checking || nextCheck || error) && (
                <div role="status" className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-xs text-muted-foreground lg:col-span-2">
                  {checking && <span className="inline-flex items-center gap-1.5"><Radio className="size-3.5" aria-hidden="true" /> Checking website…</span>}
                  {nextCheck && <span className="inline-flex items-center gap-1.5"><Clock3 className="size-3.5" aria-hidden="true" /> Next check at {clockTime(nextCheck)}</span>}
                  {error && <span className="break-words text-destructive">{error}</span>}
                </div>
              )}
            </div>
          </Card>

          {session ? (
            <section className="flex min-w-0 flex-col gap-3" aria-label="Website monitoring results">
              <div className="flex min-w-0 flex-wrap items-end justify-between gap-2">
                <div className="min-w-0">
                  <h2 className="font-heading text-base font-semibold">Response history</h2>
                  <p className="break-all text-xs text-muted-foreground">{session.target.url}</p>
                </div>
                <span className="text-xs text-muted-foreground">Last {HISTORY_LIMIT} rounds · shared scale in milliseconds</span>
              </div>
              <p className="text-xs text-muted-foreground">Crosses mark failed requests. Squares mark offline or skipped checks.</p>
              {session.target.endpoints.map((endpoint) => (
                <EndpointHistory key={endpoint.id} name={endpoint.name} samples={setupSamples(rounds, endpoint.id)}
                  scale={scale} from={from} to={to} interval={session.target.interval} theme={theme} />
              ))}
            </section>
          ) : (
            <div className="flex min-h-36 flex-col items-start justify-center gap-2 rounded-lg border border-dashed border-hairline px-5 py-6 text-muted-foreground">
              <Activity className="size-5" aria-hidden="true" />
              <p className="text-sm font-medium text-foreground">No checks yet</p>
              <p className="text-xs">Enter a website and choose the Setups you want to compare.</p>
            </div>
          )}
        </div>
      </PageBody>
    </div>
  );
}
