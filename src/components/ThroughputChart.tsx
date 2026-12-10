import { useEffect, useRef, useState } from "react"
import { cn } from "cn"

interface ThroughputChartProps {
  /** Bytes per second. */
  down: number
  up: number
  className?: string
  /** How many samples to keep in the rolling window. */
  window?: number
}

const WIDTH = 240;
const HEIGHT = 64;

function buildPath(values: number[], max: number): string {
  if (values.length === 0) return "";
  if (values.length === 1) {
    const y = HEIGHT - (values[0] / max) * (HEIGHT - 4) - 2;
    return `M 0 ${y.toFixed(2)} L ${WIDTH} ${y.toFixed(2)}`;
  }
  const step = WIDTH / (values.length - 1);
  return values
    .map((value, index) => {
      const x = index * step;
      const y = HEIGHT - (value / max) * (HEIGHT - 4) - 2;
      return `${index === 0 ? "M" : "L"} ${x.toFixed(2)} ${y.toFixed(2)}`;
    })
    .join(" ");
}

/**
 * A live throughput trace. It plots the real speed samples the service
 * streams over its event feed — nothing is simulated.
 */
export function ThroughputChart({
  down,
  up,
  className,
  window: sampleWindow = 48,
}: ThroughputChartProps) {
  const [downSeries, setDownSeries] = useState<number[]>([]);
  const [upSeries, setUpSeries] = useState<number[]>([]);
  // The trace is sampled on a timer, so the newest reading is read through a
  // ref instead of restarting the timer on every change.
  const latest = useRef({ down, up });
  latest.current = { down, up };

  useEffect(() => {
    const timer = setInterval(() => {
      setDownSeries((prev) => [...prev, latest.current.down].slice(-sampleWindow));
      setUpSeries((prev) => [...prev, latest.current.up].slice(-sampleWindow));
    }, 1000);
    return () => clearInterval(timer);
  }, [sampleWindow]);

  const peak = Math.max(
    1024,
    ...downSeries,
    ...upSeries,
  );
  const downPath = buildPath(downSeries, peak);
  const upPath = buildPath(upSeries, peak);
  const areaPath = downPath
    ? `${downPath} L ${WIDTH} ${HEIGHT} L 0 ${HEIGHT} Z`
    : "";

  return (
    <svg
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      preserveAspectRatio="none"
      className={cn("h-16 w-full", className)}
      role="img"
      aria-label="Live traffic throughput"
    >
      {[0.25, 0.5, 0.75].map((ratio) => (
        <line
          key={ratio}
          x1="0"
          x2={WIDTH}
          y1={HEIGHT * ratio}
          y2={HEIGHT * ratio}
          stroke="var(--color-hairline)"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
        />
      ))}

      {areaPath && (
        <path d={areaPath} fill="var(--color-primary-strong)" opacity="0.1" />
      )}
      {downPath && (
        <path
          d={downPath}
          fill="none"
          stroke="var(--color-primary-strong)"
          strokeWidth="1.75"
          strokeLinecap="round"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
      )}
      {upPath && (
        <path
          d={upPath}
          fill="none"
          stroke="var(--color-muted-foreground)"
          strokeWidth="1.25"
          strokeLinecap="round"
          strokeLinejoin="round"
          strokeDasharray="3 3"
          vectorEffect="non-scaling-stroke"
        />
      )}
    </svg>
  );
}
