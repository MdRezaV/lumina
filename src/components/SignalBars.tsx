interface SignalBarsProps {
  latencyMs?: number | null;
}

export function SignalBars({ latencyMs }: SignalBarsProps) {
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
      ? "bg-emerald-500"
      : bars === 2
        ? "bg-amber-500"
        : bars === 1
          ? "bg-rose-500"
          : "bg-[var(--text-muted)]";

  return (
    <span
      className="inline-flex items-end gap-[2px] h-3"
      aria-hidden="true"
    >
      {[1, 2, 3].map((level) => (
        <span
          key={level}
          className={`w-[3px] rounded-xs transition-colors ${
            level <= bars ? activeColor : "bg-[var(--border-hover)]"
          }`}
          style={{ height: `${level * 3 + 2}px` }}
        />
      ))}
    </span>
  );
}
