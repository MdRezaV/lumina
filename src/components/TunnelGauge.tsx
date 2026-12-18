import { memo, useId } from "react";
import { LoaderCircle, Power } from "lucide-react";
import type { ConnectionStatus } from "@/types/lumina";
import { STATUS_LABEL } from "./Status";

// A continuous set of paths converging at the switch. The paths are static,
// independent of the measured traffic trace below the connection control.
export const TunnelLines = memo(function TunnelLines() {
  const id = useId();
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 600 220"
      preserveAspectRatio="none"
      className="pointer-events-none absolute top-0 right-0 h-[150px] w-full @lg:h-full @lg:w-[72%] text-[var(--tunnel-color)]"
    >
      <defs>
        <linearGradient id={id}>
          <stop stopColor="currentColor" stopOpacity="0" />
          <stop offset=".4" stopColor="var(--primary-strong)" stopOpacity=".38" />
          <stop offset=".78" stopColor="currentColor" stopOpacity=".7" />
          <stop offset="1" stopColor="currentColor" stopOpacity=".24" />
        </linearGradient>
      </defs>
      <g fill="none" stroke={`url(#${id})`} strokeWidth=".85">
        {Array.from({ length: 36 }, (_, index) => {
          const t = index / 35;
          return (
            <path
              key={index}
              vectorEffect="non-scaling-stroke"
              d={`M0 ${180 - t * 157} C${110 + t * 46} ${200 - t * 340} ${170 + t * 85} ${-110 + t * 495} 340 ${69 + t * 97}
              S${480 + t * 60} ${120 - t * 73} 600 ${-32 + t * 300}`}
            />
          );
        })}
      </g>
    </svg>
  );
});

export function TunnelGauge({
  status,
  disabled,
  onClick,
}: {
  status: ConnectionStatus;
  disabled?: boolean;
  onClick: () => void;
}) {
  const busy = status === "connecting" || status === "disconnecting";
  const label = busy
    ? STATUS_LABEL[status]
    : status === "connected"
      ? "Disconnect"
      : status === "error"
        ? "Retry"
        : "Connect";
  return (
    <button
      type="button"
      aria-label={`${label} tunnel`}
      aria-busy={busy}
      disabled={busy || disabled}
      onClick={onClick}
      className="tunnel-switch relative flex size-24 shrink-0 flex-col items-center justify-center gap-1.5 rounded-full text-xs font-bold transition-[background,transform] active:scale-95 disabled:cursor-not-allowed @lg:size-28"
    >
      {busy ? (
        <LoaderCircle className="size-7 animate-spin" aria-hidden="true" />
      ) : (
        <Power className="size-7 @lg:size-8" strokeWidth={1.8} aria-hidden="true" />
      )}
      {label}
    </button>
  );
}
