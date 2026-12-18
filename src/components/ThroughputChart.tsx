import { useId, useState } from "react";
import { formatSpeed } from "@/lib/format";
import { useTrafficHistory } from "@/store/liveStore";
import { ArrowDown, ArrowUp } from "lucide-react";
import { Input } from "./ui/input";

const WIDTH = 480;
const HEIGHT = 88;

export function ThroughputChart() {
  const id = useId();
  const samples = useTrafficHistory();
  const [cursor, setCursor] = useState<number | null>(null);
  const latest = samples[samples.length - 1]?.uptimeSecs ?? 0;
  const peak = samples.reduce((max, s) => Math.max(max, s.downSpeed, s.upSpeed), 0);
  const x = (at: number) => WIDTH * (1 - (latest - at) / 60);
  const y = (speed: number) => HEIGHT - 2 - (speed * (HEIGHT - 6)) / Math.max(1024, peak);
  // Snap to a measured sample. Some cores report less than once a second.
  const at = cursor ?? latest;
  const selected =
    samples.length > 1 && peak > 0
      ? samples.reduce((a, b) => (Math.abs(at - a.uptimeSecs) < Math.abs(at - b.uptimeSecs) ? a : b))
      : null;
  const position = selected ? (x(selected.uptimeSecs) / WIDTH) * 100 : 0;
  const age = selected && selected.uptimeSecs !== latest ? `${latest - selected.uptimeSecs}s ago` : "Now";

  return (
    <div className="relative">
      <div className="relative rounded-sm has-focus-visible:ring-2 has-focus-visible:ring-ring">
        <svg
          viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
          preserveAspectRatio="none"
          className="h-[88px] w-full"
          role="img"
          aria-label={`Traffic over the past minute. Peak ${formatSpeed(peak)}`}
        >
          {[0, 1, 2, 3].map((i) => (
            <line
              key={i}
              x1={0}
              x2={WIDTH}
              y1={2 + i * 28}
              y2={2 + i * 28}
              stroke="var(--border)"
              strokeDasharray={i < 3 ? "3 4" : undefined}
            />
          ))}
          {(["downSpeed", "upSpeed"] as const).map((key) => {
            const path = samples
              .map((s, i) => `${i ? "L" : "M"}${x(s.uptimeSecs)} ${y(s[key]).toFixed(2)}`)
              .join(" ");
            const gradient = `${id}-${key}`;
            return (
              <g key={key} className={key === "downSpeed" ? "text-download" : "text-upload"}>
                <defs>
                  <linearGradient id={gradient} x1="0" x2="0" y1="0" y2="1">
                    <stop stopColor="currentColor" stopOpacity=".28" />
                    <stop offset="1" stopColor="currentColor" stopOpacity=".02" />
                  </linearGradient>
                </defs>
                {samples.length > 1 && (
                  <>
                    <path
                      d={`${path} V${HEIGHT} H${x(samples[0].uptimeSecs)} Z`}
                      fill={`url(#${gradient})`}
                    />
                    <path
                      d={path}
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.8"
                      strokeLinejoin="round"
                      vectorEffect="non-scaling-stroke"
                    />
                  </>
                )}
                {samples.length > 0 && (
                  <circle cx={WIDTH - 2} cy={y(samples[samples.length - 1][key])} r="2" fill="currentColor" />
                )}
              </g>
            );
          })}
        </svg>
        {!peak && (
          <span className="absolute inset-0 grid place-items-center text-xs text-muted-foreground">
            {samples.length ? "No traffic this minute" : "Waiting for traffic"}
          </span>
        )}
        {selected && (
          <>
            <Input
              type="range"
              min={0}
              max={samples.length - 1}
              value={samples.indexOf(selected)}
              aria-label="Inspect traffic history"
              aria-valuetext={`${age}, download ${formatSpeed(selected.downSpeed)}, upload ${formatSpeed(selected.upSpeed)}`}
              style={{ width: `${100 - (x(samples[0].uptimeSecs) / WIDTH) * 100}%` }}
              className="absolute inset-y-0 right-0 h-full cursor-crosshair touch-pan-y p-0 opacity-0"
              onFocus={() => setCursor((prev) => prev ?? latest)}
              onBlur={() => setCursor(null)}
              onKeyDown={(event) => {
                if (event.key === "Escape") setCursor(null);
              }}
              onChange={(event) => setCursor(samples[Number(event.target.value)].uptimeSecs)}
              onPointerLeave={() => setCursor(null)}
              onPointerMove={(event) => {
                const rect = event.currentTarget.getBoundingClientRect();
                setCursor(
                  latest -
                    Math.round(
                      ((latest - samples[0].uptimeSecs) * (rect.right - event.clientX)) / rect.width,
                    ),
                );
              }}
            />
            {cursor !== null && (
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-y-0 border-l border-foreground/40"
                style={{ left: `${position}%` }}
              >
                <div
                  className={`absolute top-1 grid gap-0.5 rounded-md border border-hairline bg-popover px-2 py-1 text-xs whitespace-nowrap tabular-nums shadow-sm ${position > 50 ? "right-2" : "left-2"}`}
                >
                  <span className="text-muted-foreground">{age}</span>
                  <span className="flex items-center gap-1 text-download">
                    <ArrowDown className="size-3" />
                    {formatSpeed(selected.downSpeed)}
                  </span>
                  <span className="flex items-center gap-1 text-upload">
                    <ArrowUp className="size-3" />
                    {formatSpeed(selected.upSpeed)}
                  </span>
                </div>
              </div>
            )}
          </>
        )}
      </div>
      <div className="mt-1 flex justify-between text-[11px] tabular-nums text-muted-foreground">
        <span>60s ago</span>
        <span>30s</span>
        <span>Now</span>
      </div>
    </div>
  );
}
