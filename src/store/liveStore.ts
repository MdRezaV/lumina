import { useSyncExternalStore } from "react";
import type { LogEntry, SpeedTestProgress, TrafficStats } from "../types/lumina";

/** How many log lines the live buffer holds. */
let logBufferSize = 600;

export function setLogBufferSize(nextSize: number): void {
  const clamped = Math.max(100, Math.min(2000, Math.round(nextSize)));
  logBufferSize = clamped;
  if (logsSnapshot.length > clamped) {
    logsSnapshot = logsSnapshot.slice(logsSnapshot.length - clamped);
    logChannel.emit();
  }
}

/**
 * A log line with a number that never changes. The buffer rolls over, so a
 * key built from the position of the line would change on every new line and
 * React would remount the whole list. The number stays with the line.
 */
export interface LiveLogEntry extends LogEntry {
  seq: number;
}

const EMPTY_LOGS: LiveLogEntry[] = [];
const EMPTY_STATS: TrafficStats = {
  upSpeed: 0,
  downSpeed: 0,
  totalUp: 0,
  totalDown: 0,
  uptimeSecs: 0,
};

type Listener = () => void;

/**
 * A tiny store outside React. The live lines and the traffic counters used
 * to live in the state of the provider, so every log line and every second
 * of traffic re-rendered the whole tree. Here only the parts that show them
 * listen.
 */
function createChannel() {
  const listeners = new Set<Listener>();
  return {
    subscribe(listener: Listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    emit() {
      for (const listener of listeners) {
        listener();
      }
    },
  };
}

const logChannel = createChannel();
const statsChannel = createChannel();
const speedProgressChannel = createChannel();

let logsSnapshot: LiveLogEntry[] = EMPTY_LOGS;
let statsSnapshot: TrafficStats = EMPTY_STATS;
let history: TrafficStats[] = [];

export function resetTraffic() {
  if (!history.length && statsSnapshot === EMPTY_STATS) return;
  statsSnapshot = EMPTY_STATS;
  history = [];
  statsChannel.emit();
}

export function useTrafficHistory() {
  return useSyncExternalStore(statsChannel.subscribe, () => history);
}
let speedProgressSnapshot: SpeedTestProgress | null = null;
let nextSeq = 1;

function toLiveEntry(entry: LogEntry): LiveLogEntry {
  const seq = nextSeq;
  nextSeq += 1;
  return { ...entry, seq };
}

export function getLogsSnapshot(): LiveLogEntry[] {
  return logsSnapshot;
}

export function getStatsSnapshot(): TrafficStats {
  return statsSnapshot;
}

/** Replaces the whole buffer, as the bootstrap does. */
export function replaceLogs(entries: LogEntry[]): void {
  const next = entries.slice(-logBufferSize);
  const current = logsSnapshot;
  const same =
    next.length === current.length &&
    next.every(
      (entry, index) =>
        entry.timestamp === current[index].timestamp &&
        entry.level === current[index].level &&
        entry.source === current[index].source &&
        entry.message === current[index].message &&
        entry.setupId === current[index].setupId
    );
  if (same) return;
  logsSnapshot = next.map(toLiveEntry);
  logChannel.emit();
}

/** Appends one line and drops the oldest one when the buffer is full. */
export function pushLog(entry: LogEntry): void {
  const current = logsSnapshot;
  const live = toLiveEntry(entry);
  logsSnapshot =
    current.length >= logBufferSize
      ? [...current.slice(current.length - logBufferSize + 1), live]
      : [...current, live];
  logChannel.emit();
}

/** Empties the buffer. */
export function clearLogBuffer(): void {
  if (logsSnapshot.length === 0) return;
  logsSnapshot = EMPTY_LOGS;
  logChannel.emit();
}

/** Writes the traffic counters. Nothing happens when they did not move. */
export function setLiveStats(next: TrafficStats): void {
  const current = statsSnapshot;
  if (
    current.upSpeed === next.upSpeed &&
    current.downSpeed === next.downSpeed &&
    current.totalUp === next.totalUp &&
    current.totalDown === next.totalDown &&
    current.uptimeSecs === next.uptimeSecs &&
    current.setupId === next.setupId
  ) {
    return;
  }
  // Uptime is session-relative. Keep one measured point per second, even
  // across page changes, without synthesizing samples in an idle timer.
  if (current.setupId !== next.setupId || next.uptimeSecs < current.uptimeSecs ||
      next.totalDown < current.totalDown || next.totalUp < current.totalUp) history = [];
  history = history.filter((s) => s.uptimeSecs < next.uptimeSecs &&
    next.uptimeSecs - s.uptimeSecs <= 60);
  history.push(next);
  statsSnapshot = next;
  statsChannel.emit();
}

/** The live log lines. Only the components that show them re-render. */
export function useLuminaLogs(): LiveLogEntry[] {
  return useSyncExternalStore(
    logChannel.subscribe,
    getLogsSnapshot,
    getLogsSnapshot
  );
}

/** The traffic counters. Only the components that show them re-render. */
export function useLuminaStats(): TrafficStats {
  return useSyncExternalStore(
    statsChannel.subscribe,
    getStatsSnapshot,
    getStatsSnapshot
  );
}

export function getSpeedTestProgressSnapshot(): SpeedTestProgress | null {
  return speedProgressSnapshot;
}

export function setSpeedTestProgress(
  next:
    | SpeedTestProgress
    | null
    | ((prev: SpeedTestProgress | null) => SpeedTestProgress | null)
): void {
  speedProgressSnapshot =
    typeof next === "function" ? next(speedProgressSnapshot) : next;
  speedProgressChannel.emit();
}

export function useSpeedTestProgress(): SpeedTestProgress | null {
  return useSyncExternalStore(
    speedProgressChannel.subscribe,
    getSpeedTestProgressSnapshot,
    getSpeedTestProgressSnapshot
  );
}

/** Clears live logs, stats, and speed-test progress (e.g. on logout or server switch). */
export function resetLiveStore(): void {
  clearLogBuffer();
  resetTraffic();
  setSpeedTestProgress(null);
}
