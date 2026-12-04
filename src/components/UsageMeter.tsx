import { cn } from "cn"
import { Progress } from "@/components/ui/progress"

interface UsageMeterProps {
  used: number
  total: number
  formatBytes: (n: number) => string
  className?: string
}

/** A quota bar for a subscription's data allowance. */
export function UsageMeter({
  used,
  total,
  formatBytes,
  className,
}: UsageMeterProps) {
  const pct = total > 0 ? Math.min(100, (used / total) * 100) : 0;

  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <Progress
        value={pct}
        className="h-1.5"
        aria-label="Subscription data used"
        aria-valuetext={`${pct.toFixed(0)} percent of ${formatBytes(total)} used`}
      />
      <div className="flex items-center justify-between gap-2 text-[11px] tabular-nums text-muted-foreground">
        <span>
          {formatBytes(used)} used · {pct.toFixed(0)}%
        </span>
        <span>{formatBytes(total)}</span>
      </div>
    </div>
  );
}
