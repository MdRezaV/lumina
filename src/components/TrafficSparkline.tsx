import type { TrafficSample } from "../store/useLuminaStore";

interface TrafficSparklineProps {
  samples: TrafficSample[];
  active: boolean;
}

function buildPath(values: number[], maxVal: number, w: number, h: number): string {
  if (values.length === 0) return "";
  const step = w / Math.max(1, values.length - 1);
  return values
    .map((v, idx) => {
      const x = (idx * step).toFixed(1);
      const norm = maxVal > 0 ? Math.min(1, v / maxVal) : 0;
      const y = (h - 3 - norm * (h - 6)).toFixed(1);
      return `${idx === 0 ? "M" : "L"}${x},${y}`;
    })
    .join(" ");
}

export function TrafficSparkline({ samples, active }: TrafficSparklineProps) {
  const w = 180;
  const h = 34;
  const maxVal = Math.max(
    1024,
    ...samples.map((s) => Math.max(s.down, s.up))
  );

  const downPath = buildPath(
    samples.map((s) => s.down),
    maxVal,
    w,
    h
  );
  const upPath = buildPath(
    samples.map((s) => s.up),
    maxVal,
    w,
    h
  );
  const downArea = downPath ? `${downPath} L${w},${h} L0,${h} Z` : "";

  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      className="w-full h-8 overflow-visible"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="spark-down-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="var(--connected)" stopOpacity="0.28" />
          <stop offset="100%" stopColor="var(--connected)" stopOpacity="0" />
        </linearGradient>
      </defs>

      <line
        x1="0"
        y1={h - 2}
        x2={w}
        y2={h - 2}
        stroke="var(--border-subtle)"
        strokeWidth="1"
      />

      {active && downArea && (
        <path d={downArea} fill="url(#spark-down-fill)" />
      )}

      <path
        d={upPath}
        fill="none"
        stroke="var(--accent)"
        strokeWidth="1.4"
        strokeOpacity={active ? 0.75 : 0.25}
        strokeLinecap="round"
        strokeLinejoin="round"
      />

      <path
        d={downPath}
        fill="none"
        stroke="var(--connected)"
        strokeWidth="1.75"
        strokeOpacity={active ? 0.95 : 0.28}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
