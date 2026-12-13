import { useEffect, useRef, useState } from "react";
import { api } from "@/lib/tauri";
import type { MonitorBucket, MonitorHistory, MonitorSnapshot } from "@/types/lumina";

function mergeBucket(previous: MonitorBucket, delta: MonitorBucket): MonitorBucket {
  return {
    success: previous.success + delta.success,
    httpErrors: previous.httpErrors + delta.httpErrors,
    unreachable: previous.unreachable + delta.unreachable,
    offline: previous.offline + delta.offline,
    skipped: previous.skipped + delta.skipped,
    checkErrors: previous.checkErrors + delta.checkErrors,
    latencyCount: previous.latencyCount + delta.latencyCount,
    latencyTotalMs: previous.latencyTotalMs + delta.latencyTotalMs,
    minLatencyMs: previous.minLatencyMs === null ? delta.minLatencyMs
      : delta.minLatencyMs === null ? previous.minLatencyMs : Math.min(previous.minLatencyMs, delta.minLatencyMs),
    maxLatencyMs: Math.max(previous.maxLatencyMs ?? 0, delta.maxLatencyMs ?? 0) || null,
    unobservedMs: previous.unobservedMs + delta.unobservedMs,
    lastError: delta.lastError ?? previous.lastError,
  };
}

function mergeHistory(previous: MonitorHistory, delta: MonitorHistory): MonitorHistory {
  const series = { ...previous.series };
  for (const [id, buckets] of Object.entries(delta.series)) {
    if (Object.keys(buckets).length === 0) continue;
    const updated = { ...series[id] };
    for (const [start, bucket] of Object.entries(buckets)) {
      const time = Number(start);
      updated[time] = updated[time] ? mergeBucket(updated[time], bucket) : bucket;
    }
    series[id] = updated;
  }
  return { historyId: delta.historyId, series };
}

export function useMonitorHistory(snapshot: MonitorSnapshot | null, edges: number[], serverUrl: string) {
  const website = snapshot?.config.url;
  const latestId = snapshot?.historyId;
  const key = JSON.stringify([serverUrl, website, snapshot?.config.setupIds, edges]);
  const request = useRef({ edges, key });
  request.current = { edges, key };
  const cache = useRef<{ key: string; value: MonitorHistory } | null>(null);
  const [cached, setCached] = useState(cache.current);
  const [failure, setFailure] = useState<{ key: string; message: string } | null>(null);

  useEffect(() => {
    if (!website || latestId === undefined) return;
    const controller = new AbortController();
    const selectionKey = request.current.key;
    const bounds = request.current.edges;
    const previous = cache.current?.key === selectionKey ? cache.current.value : undefined;
    if (previous?.historyId === latestId) return;

    // The cursor is scoped to these bounds and this Setup selection.
    // Normal polling reads only new rounds, even in a month-long view.
    const canMerge = previous && latestId > previous.historyId;
    let retry: ReturnType<typeof setTimeout> | undefined;
    async function refresh(url: string) {
      try {
        const delta = await api.websiteMonitorHistory(url, bounds, canMerge ? previous.historyId : undefined, controller.signal);
        if (controller.signal.aborted) return;
        const value = canMerge ? mergeHistory(previous, delta) : delta;
        cache.current = { key: selectionKey, value };
        setCached(cache.current);
        setFailure(null);
      } catch (error) {
        if (controller.signal.aborted) return;
        setFailure({ key: selectionKey, message: error instanceof Error ? error.message : String(error) });
        retry = setTimeout(() => void refresh(url), 5000);
      }
    }
    void refresh(website);
    return () => {
      controller.abort();
      clearTimeout(retry);
    };
  }, [key, latestId, website]);

  return {
    history: cached?.key === key ? cached.value : undefined,
    error: failure?.key === key ? failure.message : undefined,
  };
}
