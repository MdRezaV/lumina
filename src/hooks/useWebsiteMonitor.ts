import { useEffect, useRef, useState } from "react";
import { api } from "@/lib/tauri";
import type { SetupView, WebsiteProbe } from "@/types/lumina";

export const HISTORY_LIMIT = 120;
export const SETUP_LIMIT = 64;

export interface ProbeRound {
  time: number;
  results: Record<string, WebsiteProbe>;
}

interface MonitorTarget {
  url: string;
  interval: number;
  endpoints: { id: string; name: string }[];
}

interface MonitorSession {
  target: MonitorTarget;
  rounds: ProbeRound[];
}

interface ActiveRun {
  target: MonitorTarget;
  repeat: boolean;
}

export function normalizeWebsite(input: string): string | null {
  let value = input.trim();
  if (!value || value.length > 2048 || /\s/.test(value)) return null;
  if (!value.includes("://")) value = `https://${value}`;
  try {
    const url = new URL(value);
    if (!["http:", "https:"].includes(url.protocol) || url.username || url.password) return null;
    url.hash = "";
    return url.href;
  } catch {
    return null;
  }
}

function sameTarget(a: MonitorTarget, b: MonitorTarget) {
  return a.url === b.url && a.interval === b.interval
    && a.endpoints.length === b.endpoints.length
    && a.endpoints.every((endpoint, index) => endpoint.id === b.endpoints[index].id);
}

export function useWebsiteMonitor(setups: SetupView[], serviceKey: string, available: boolean) {
  const [website, setWebsite] = useState("");
  const [interval, setIntervalSeconds] = useState(30);
  const [selection, setSelection] = useState<string[] | null>(null);
  const [run, setRun] = useState<ActiveRun | null>(null);
  const [session, setSession] = useState<MonitorSession | null>(null);
  const [checking, setChecking] = useState(false);
  const [nextCheck, setNextCheck] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const previousService = useRef(serviceKey);
  const selectedIds = (selection ?? setups.filter((setup) => setup.status === "connected").map((setup) => setup.id))
    .filter((id) => setups.some((setup) => setup.id === id))
    .slice(0, SETUP_LIMIT);
  const normalizedUrl = normalizeWebsite(website);

  useEffect(() => {
    if (!available || previousService.current !== serviceKey) {
      setRun(null);
      setChecking(false);
      setNextCheck(null);
    }
    if (previousService.current !== serviceKey) {
      previousService.current = serviceKey;
      setSelection(null);
      setSession(null);
      setError(null);
    }
  }, [available, serviceKey]);

  useEffect(() => {
    if (!run || !available) return;
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const seconds = run.target.interval;
    const ids = run.target.endpoints.map((endpoint) => endpoint.id);

    const check = async () => {
      setChecking(true);
      setNextCheck(null);
      const time = Date.now();
      try {
        const results = await api.probeWebsite(run.target.url, ids, controller.signal);
        if (controller.signal.aborted) return;
        const round = { time, results: Object.fromEntries(results.map((result) => [result.setupId, result])) };
        setSession((current) => {
          if (!current || !sameTarget(current.target, run.target)) return current;
          return { ...current, rounds: [...current.rounds, round].slice(-HISTORY_LIMIT) };
        });
        setError(null);
      } catch (error) {
        if (controller.signal.aborted) return;
        setError(error instanceof Error ? error.message : String(error));
      } finally {
        if (!controller.signal.aborted) setChecking(false);
      }
      if (controller.signal.aborted) return;
      if (!run.repeat) {
        setRun(null);
        return;
      }
      const period = seconds * 1000;
      const delay = period - ((Date.now() - time) % period);
      setNextCheck(Date.now() + delay);
      timer = setTimeout(() => void check(), delay);
    };

    void check();
    return () => {
      controller.abort();
      clearTimeout(timer);
    };
  }, [run, available]);

  const start = (repeat: boolean) => {
    if (!normalizedUrl || !selectedIds.length || run || !available) return;
    const target = {
      url: normalizedUrl,
      interval,
      endpoints: setups.filter((setup) => selectedIds.includes(setup.id)).map(({ id, name }) => ({ id, name })),
    };
    setSession((current) => current && sameTarget(current.target, target)
      ? { ...current, target }
      : { target, rounds: [] });
    setError(null);
    setRun({ target, repeat });
  };

  const stop = () => {
    setRun(null);
    setChecking(false);
    setNextCheck(null);
  };

  const toggleSetup = (id: string, selected: boolean) => {
    setSelection(selected
      ? [...selectedIds, id].slice(0, SETUP_LIMIT)
      : selectedIds.filter((selectedId) => selectedId !== id));
  };

  return {
    website, setWebsite, interval, setIntervalSeconds, selectedIds, toggleSetup,
    normalizedUrl, start, stop, run, checking, nextCheck, session, error,
  };
}

export type WebsiteMonitor = ReturnType<typeof useWebsiteMonitor>;
