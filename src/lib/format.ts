export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const idx = Math.min(
    units.length - 1,
    Math.floor(Math.log(bytes) / Math.log(1024))
  );
  const val = bytes / Math.pow(1024, idx);
  return `${val >= 100 ? val.toFixed(0) : val >= 10 ? val.toFixed(1) : val.toFixed(2)} ${units[idx]}`;
}

export function formatSpeed(bytesPerSec: number): string {
  return `${formatBytes(bytesPerSec)}/s`;
}

export function formatDuration(totalSecs: number): string {
  const hrs = Math.floor(totalSecs / 3600);
  const mins = Math.floor((totalSecs % 3600) / 60);
  const secs = totalSecs % 60;
  const pad = (n: number) => n.toString().padStart(2, "0");
  return `${pad(hrs)}:${pad(mins)}:${pad(secs)}`;
}

export function formatRemainingDays(expireUnix?: number | null): string | null {
  if (!expireUnix) return null;
  const diffMs = expireUnix * 1000 - Date.now();
  if (diffMs <= 0) return "Expired";
  const days = Math.ceil(diffMs / (1000 * 60 * 60 * 24));
  return `${days}d left`;
}

export function latencyTone(ms?: number | null): {
  label: string;
  colorClass: string;
  dotClass: string;
} {
  if (ms === undefined || ms === null) {
    return {
      label: "—",
      colorClass: "text-[var(--text-muted)]",
      dotClass: "bg-slate-500/40",
    };
  }
  if (ms < 180) {
    return {
      label: `${ms} ms`,
      colorClass: "text-emerald-400",
      dotClass: "bg-emerald-400",
    };
  }
  if (ms < 450) {
    return {
      label: `${ms} ms`,
      colorClass: "text-amber-400",
      dotClass: "bg-amber-400",
    };
  }
  return {
    label: `${ms} ms`,
    colorClass: "text-rose-400",
    dotClass: "bg-rose-400",
  };
}
