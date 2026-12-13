import { Check, Clock3, Play, Radio, Square } from "lucide-react";
import { MonitoringActivity } from "@/components/MonitoringActivity";
import { PageBody, PageHeader } from "@/components/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { SETUP_LIMIT, useWebsiteMonitor } from "@/hooks/useWebsiteMonitor";
import { useLumina } from "@/store/useLuminaStore";

const CHECK_INTERVALS = [15, 30, 60, 120, 300];
const clock = new Intl.DateTimeFormat(undefined, { timeStyle: "medium" });

function intervalLabel(seconds: number) {
  return seconds < 60 ? `${seconds} seconds` : `${seconds / 60} min`;
}

export function MonitoringPage() {
  const { setups, serverUrl } = useLumina();
  const {
    config, normalizedUrl, snapshot, mode, saveStatus, busy, error, update, runAction, toggleSetup, selectRunning,
  } = useWebsiteMonitor(setups, serverUrl);
  const locked = mode !== "idle" || busy;
  const canStart = Boolean(snapshot && normalizedUrl && config.setupIds.length && !locked);
  const failure = error ?? snapshot?.error;
  const live = mode === "repeat";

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
                  Checks follow each Setup’s HTTP routing. Monitoring runs with the window closed and resumes when the background service starts.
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

          <MonitoringActivity snapshot={snapshot} setups={setups} serverUrl={serverUrl} />
        </div>
      </PageBody>
    </div>
  );
}
