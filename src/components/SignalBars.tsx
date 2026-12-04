import { cn } from "cn"

interface SignalBarsProps {
  latencyMs?: number | null
  className?: string
}

/**
 * Three-step signal meter for a measured latency. The bar count and colour
 * carry the same meaning as the numeric label next to it.
 */
export function SignalBars({ latencyMs, className }: SignalBarsProps) {
  const bars =
    latencyMs === undefined || latencyMs === null
      ? 0
      : latencyMs < 180
        ? 3
        : latencyMs < 450
          ? 2
          : 1;

  const activeColor =
    bars === 3
      ? "bg-success"
      : bars === 2
        ? "bg-warning"
        : bars === 1
          ? "bg-danger"
          : "bg-muted-foreground";

  return (
    <span
      className={cn(
        "inline-flex h-3.5 shrink-0 items-end gap-[2px]",
        className,
      )}
      aria-hidden="true"
    >
      {[1, 2, 3].map((level) => (
        <span
          key={level}
          className={cn(
            "w-[3px] rounded-[1px] transition-colors duration-150",
            level <= bars ? activeColor : "bg-hairline-strong",
          )}
          style={{ height: `${level * 4 + 1}px` }}
        />
      ))}
    </span>
  );
}
