export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const idx = Math.min(
    units.length - 1,
    Math.max(0, Math.floor(Math.log(bytes) / Math.log(1024)))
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

/**
 * Subscription names arrive decorated: flag emoji, mathematical bold
 * characters, variation selectors and zero-width marks. The visible name
 * drops the decoration so a list of servers reads as text; the raw value
 * stays the accessible name and is what gets copied.
 */
export function displayName(name: string): string {
  const clean = name.normalize("NFKC")
    .replace(/[\u{1F1E6}-\u{1F1FF}]{2}/gu, "")
    .replace(/[\u{1D400}-\u{1D7FF}]/gu, "")
    .replace(/[\u{FE0E}\u{FE0F}]/gu, "")
    .replace(/[\u{200B}-\u{200F}\u{202A}-\u{202E}\u{2066}-\u{2069}]/gu, "")
    .replace(/[ \t]{2,}/g, " ")
    .trim();
  return clean || name.trim() || "Unnamed";
}

export function latencyTone(ms?: number | null): {
  label: string;
  colorClass: string;
  dotClass: string;
} {
  if (ms === undefined || ms === null) {
    return {
      label: "—",
      colorClass: "text-muted-foreground",
      dotClass: "bg-muted-foreground",
    };
  }
  if (ms < 180) {
    return {
      label: `${ms} ms`,
      colorClass: "text-success",
      dotClass: "bg-success",
    };
  }
  if (ms < 450) {
    return {
      label: `${ms} ms`,
      colorClass: "text-warning",
      dotClass: "bg-warning",
    };
  }
  return {
    label: `${ms} ms`,
    colorClass: "text-danger",
    dotClass: "bg-danger",
  };
}

/** Bracket IPv6 literals when a port follows the address. */
export function formatEndpoint(host: string, port: number): string {
  return host.includes(":") && !host.startsWith("[") ? `[${host}]:${port}` : `${host}:${port}`;
}
