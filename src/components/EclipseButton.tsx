import { Power } from "lucide-react";
import type { ConnectionStatus } from "../types/lumina";

interface EclipseButtonProps {
  status: ConnectionStatus;
  disabled?: boolean;
  onClick: () => void;
  trafficActivity?: number;
}

export function EclipseButton({
  status,
  disabled,
  onClick,
  trafficActivity = 0,
}: EclipseButtonProps) {
  const isConnected = status === "connected";
  const isTransitioning =
    status === "connecting" || status === "disconnecting";
  const isError = status === "error";

  const ringColor = isConnected
    ? "#22C55E"
    : isTransitioning
      ? "#F59E0B"
      : isError
        ? "#F43F5E"
        : "#5B7CFA";

  const glowIntensity = isConnected
    ? 0.28 + Math.min(0.32, trafficActivity * 0.32)
    : isTransitioning
      ? 0.24
      : 0.14;

  const statusText =
    status === "connected"
      ? "Connected"
      : status === "connecting"
        ? "Connecting..."
        : status === "disconnecting"
          ? "Disconnecting..."
          : status === "error"
            ? "Connection Failed"
            : "Tap to Connect";

  const subtitleText =
    status === "connected"
      ? "Tunnel active & protected"
      : status === "connecting"
        ? "Establishing secure route"
        : status === "disconnecting"
          ? "Closing active tunnel"
          : status === "error"
            ? "Check logs or node settings"
            : disabled
              ? "Add a profile and core to start"
              : "Ready to connect";

  return (
    <div className="flex flex-col items-center gap-3.5">
      <button
        type="button"
        disabled={disabled || isTransitioning}
        onClick={onClick}
        aria-label={statusText}
        aria-pressed={isConnected}
        className="relative group w-44 h-44 rounded-full flex items-center justify-center cursor-pointer disabled:cursor-not-allowed transition-transform duration-150 active:scale-[0.97]"
      >
        {/* Outer eclipse corona glow */}
        <div
          className="absolute inset-0 rounded-full blur-2xl transition-all duration-700 pointer-events-none"
          style={{
            background: `radial-gradient(circle, ${ringColor} 0%, transparent 72%)`,
            opacity: glowIntensity,
          }}
        />

        {/* SVG eclipse rings */}
        <svg
          viewBox="0 0 180 180"
          className={`absolute inset-0 w-full h-full ${
            isTransitioning ? "animate-spin-slow" : ""
          }`}
          aria-hidden="true"
        >
          <defs>
            <linearGradient
              id="eclipse-stroke"
              x1="0%"
              y1="0%"
              x2="100%"
              y2="100%"
            >
              <stop offset="0%" stopColor={ringColor} stopOpacity="0.95" />
              <stop
                offset="100%"
                stopColor={isConnected ? "#22D3EE" : "#818CF8"}
                stopOpacity="0.45"
              />
            </linearGradient>
          </defs>

          {/* Outer compass track */}
          <circle
            cx="90"
            cy="90"
            r="83"
            fill="none"
            stroke="currentColor"
            strokeOpacity="0.1"
            strokeWidth="1.5"
            strokeDasharray="3 5"
          />

          {/* Primary eclipse arc */}
          <circle
            cx="90"
            cy="90"
            r="74"
            fill="none"
            stroke="url(#eclipse-stroke)"
            strokeWidth={isConnected ? "4.5" : "3"}
            strokeLinecap="round"
            strokeDasharray={isTransitioning ? "130 340" : "465 0"}
            className="transition-all duration-500"
          />
        </svg>

        {/* Inner disc */}
        <div
          className={`relative z-10 w-32 h-32 rounded-full flex flex-col items-center justify-center border transition-all duration-300 shadow-xl ${
            isConnected
              ? "bg-emerald-500/15 border-emerald-500/45"
              : isError
                ? "bg-rose-500/12 border-rose-500/40"
                : "bg-[var(--bg-surface-elevated)] border-[var(--border-subtle)] group-hover:border-[var(--accent)]"
          }`}
        >
          <Power
            aria-hidden="true"
            className={`w-9 h-9 transition-transform duration-200 group-hover:scale-105 ${
              isConnected
                ? "text-emerald-500"
                : isTransitioning
                  ? "text-amber-500"
                  : isError
                    ? "text-rose-500"
                    : "text-[var(--accent)]"
            }`}
          />
        </div>
      </button>

      <div className="text-center space-y-0.5">
        <div
          className={`text-sm font-semibold tracking-tight ${
            isConnected
              ? "text-emerald-500"
              : isError
                ? "text-rose-500"
                : "text-[var(--text-primary)]"
          }`}
        >
          {statusText}
        </div>
        <div className="text-xs text-[var(--text-muted)]">{subtitleText}</div>
      </div>
    </div>
  );
}
