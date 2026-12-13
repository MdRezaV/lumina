import { useEffect, useRef, useState } from "react";
import { useAutosave } from "@/hooks/useAutosave";
import { api } from "@/lib/tauri";
import type { MonitorConfig, MonitorSnapshot, SetupView } from "@/types/lumina";

export const HISTORY_LIMIT = 120;
export const SETUP_LIMIT = 64;

const DEFAULT_CONFIG: MonitorConfig = { url: "", interval: 30, setupIds: [] };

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

export function useWebsiteMonitor(setups: SetupView[], serverUrl: string) {
  const [snapshot, setSnapshot] = useState<MonitorSnapshot | null>(null);
  const [draft, setDraft] = useState<MonitorConfig>(DEFAULT_CONFIG);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const initialized = useRef(false);
  const historyId = useRef<number | undefined>(undefined);
  const requestVersion = useRef(0);
  const currentServer = useRef(serverUrl);
  currentServer.current = serverUrl;

  const { schedule, flush, cancelPending, status: saveStatus } = useAutosave(
    async (config: MonitorConfig) => {
      if (currentServer.current !== serverUrl) return;
      const expected = ++requestVersion.current;
      const next = await api.websiteMonitor("configure", config);
      if (currentServer.current === serverUrl && expected === requestVersion.current) {
        historyId.current = next.historyId;
        setSnapshot(next);
        setError(null);
      }
    },
    (failure) => setError(failure instanceof Error ? failure.message : String(failure)),
  );

  useEffect(() => {
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout> | undefined;
    initialized.current = false;
    historyId.current = undefined;
    setSnapshot(null);
    setError(null);
    const refresh = async () => {
      const version = requestVersion.current;
      try {
        const next = await api.websiteMonitor("get", undefined, controller.signal, historyId.current);
        if (controller.signal.aborted || version !== requestVersion.current) return;
        historyId.current = next.historyId;
        setSnapshot((current) => next.rounds === null && current?.historyId === next.historyId
          ? { ...next, rounds: current.rounds }
          : next);
        if (next.mode !== "idle") setDraft(next.config);
        if (!initialized.current) {
          setDraft(next.config);
          initialized.current = true;
          setError(null);
        }
      } catch (failure) {
        if (!controller.signal.aborted) setError(failure instanceof Error ? failure.message : String(failure));
      } finally {
        if (!controller.signal.aborted) timer = setTimeout(() => void refresh(), 2000);
      }
    };
    void refresh();
    return () => {
      controller.abort();
      clearTimeout(timer);
    };
  }, [serverUrl]);

  const mode = snapshot?.mode ?? "idle";
  const config = mode === "idle" ? draft : snapshot!.config;
  const normalizedUrl = normalizeWebsite(config.url);

  const update = (patch: Partial<MonitorConfig>) => {
    const next = { ...draft, ...patch };
    setDraft(next);
    if (!next.url.trim() || normalizeWebsite(next.url)) {
      schedule({ ...next, url: normalizeWebsite(next.url) ?? "" });
    }
  };

  const runAction = async (action: "start" | "check" | "stop") => {
    setBusy(true);
    setError(null);
    try {
      // The action contains the latest edit. Drop any redundant queued save
      // and wait for a write already on the wire before changing the mode.
      cancelPending();
      await flush();
      if (currentServer.current !== serverUrl) return;
      const expected = ++requestVersion.current;
      const next = await api.websiteMonitor(
        action,
        action === "stop" ? undefined : { ...draft, url: normalizedUrl ?? "" },
      );
      if (currentServer.current === serverUrl && expected === requestVersion.current) {
        historyId.current = next.historyId;
        setSnapshot(next);
        setDraft(next.config);
      }
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setBusy(false);
    }
  };

  const toggleSetup = (id: string, selected: boolean) => {
    update({
      setupIds: selected ? [...new Set([...draft.setupIds, id])].slice(0, SETUP_LIMIT)
        : draft.setupIds.filter((setupId) => setupId !== id),
    });
  };

  const selectRunning = () => update({
    setupIds: setups.filter((setup) => setup.status === "connected").map((setup) => setup.id).slice(0, SETUP_LIMIT),
  });

  return {
    config, normalizedUrl, snapshot, mode, saveStatus, busy, error, update, runAction, toggleSetup, selectRunning,
  };
}
