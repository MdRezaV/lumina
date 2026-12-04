import { Power } from "lucide-react"
import { cn } from "cn"
import { STATUS_LABEL } from "@/components/Status"
import type { ConnectionStatus } from "@/types/lumina"

interface TunnelGaugeProps {
  status: ConnectionStatus
  disabled?: boolean
  onClick: () => void
  className?: string
}

/**
 * The tunnel gauge — the single control that opens or closes the proxy
 * connection. It is drawn as an instrument dial: an engraved tick ring, a
 * state arc, and a machined centre disc.
 */
export function TunnelGauge({
  status,
  disabled,
  onClick,
  className,
}: TunnelGaugeProps) {
  const isConnected = status === "connected";
  const isTransitioning =
    status === "connecting" || status === "disconnecting";
  const isError = status === "error";

  const arcStroke = isConnected
    ? "var(--color-success)"
    : isTransitioning
      ? "var(--color-warning)"
      : isError
        ? "var(--color-danger)"
        : "var(--color-hairline-strong)";

  return (
    <button
      type="button"
      disabled={disabled || isTransitioning}
      onClick={onClick}
      aria-label={isConnected ? "Disconnect the tunnel" : "Open the tunnel"}
      aria-pressed={isConnected}
      className={cn(
        "group relative grid size-[184px] place-items-center rounded-full transition-transform duration-150 active:scale-[0.985] disabled:cursor-not-allowed disabled:active:scale-100 sm:size-[204px]",
        className,
      )}
    >
      <svg
        viewBox="0 0 200 200"
        className="absolute inset-0 size-full"
        aria-hidden="true"
      >
        {/* Engraved tick ring */}
        <circle
          cx="100"
          cy="100"
          r="93"
          fill="none"
          stroke="var(--color-hairline-strong)"
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray="0.5 8.25"
          opacity="0.7"
        />

        {/* State arc */}
        <circle
          cx="100"
          cy="100"
          r="78"
          fill="none"
          stroke={arcStroke}
          strokeWidth={isConnected ? 3 : 2}
          strokeLinecap="round"
          strokeDasharray={isTransitioning ? "92 398" : "490 0"}
          transform="rotate(-90 100 100)"
          className={cn(
            "transition-[stroke,stroke-width] duration-300",
            isTransitioning && "animate-spin-slow",
          )}
        />

        {/* Inner bevel */}
        <circle
          cx="100"
          cy="100"
          r="64"
          fill="none"
          stroke="var(--color-hairline)"
          strokeWidth="1"
        />
      </svg>

      {/* Machined centre disc */}
      <span
        className={cn(
          "relative grid size-[124px] place-items-center rounded-full border bg-card transition-colors duration-300 sm:size-[136px]",
          isConnected
            ? "border-success/45 bg-success-soft"
            : isError
              ? "border-danger/45 bg-danger-soft"
              : isTransitioning
                ? "border-warning/45 bg-warning-soft"
                : "border-hairline group-hover:border-hairline-strong",
        )}
      >
        <Power
          className={cn(
            "size-8 transition-colors duration-300",
            isConnected
              ? "text-success"
              : isTransitioning
                ? "text-warning"
                : isError
                  ? "text-danger"
                  : "text-muted-foreground group-hover:text-foreground",
          )}
          strokeWidth={1.6}
          aria-hidden="true"
        />
      </span>

      <span className="sr-only">{STATUS_LABEL[status]}</span>
    </button>
  );
}
