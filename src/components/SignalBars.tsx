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
      ? "bg-[var(--positive)]"
      : bars === 2
        ? "bg-[var(--warning)]"
        : bars === 1
          ? "bg-[var(--negative)]"
          : "bg-[var(--text-muted)]";

  return (
    <span className="inline-flex items-end gap-[2.5px] h-3.5 shrink-0" aria-hidden="true">
      {[1, 2, 3].map((level) => (
        <span
          key={level}
          className={`w-[3.5px] rounded-xs transition-colors duration-150 ${
            level <= bars ? activeColor : "bg-[var(--border-strong)]"
          }`}
          style={{ height: `${level * 4 + 1}px` }}
        />
      ))}
    </span>
  );
}
