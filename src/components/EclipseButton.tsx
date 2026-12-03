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
    ? "#10B981"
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

  return (
    <div className="flex flex-col items-center gap-4">
      <button
        type="button"
        disabled={disabled || isTransitioning}
        onClick={onClick}
        aria-label={statusText}
        className="relative group w-44 h-44 rounded-full flex items-center justify-center focus:outline-none cursor-pointer disabled:cursor-not-allowed transition-transform active:scale-[0.97]"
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

          {/* Subtle outer track */}
          <circle
            cx="90"
            cy="90"
            r="82"
            fill="none"
            stroke="currentColor"
            strokeOpacity="0.08"
            strokeWidth="2"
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
              ? "bg-emerald-500/15 border-emerald-400/40 text-emerald-300"
              : isError
                ? "bg-rose-500/12 border-rose-400/35 text-rose-300"
                : "bg-[var(--bg-surface-elevated)] border-[var(--border-subtle)] text-[var(--text-primary)] group-hover:border-indigo-400/40"
          }`}
        >
          <Power
            className={`w-9 h-9 transition-transform duration-300 group-hover:scale-105 ${
              isConnected
                ? "text-emerald-400"
                : isTransitioning
                  ? "text-amber-400"
                  : isError
                    ? "text-rose-400"
                    : "text-[var(--accent)]"
            }`}
          />
        </div>
      </button>

      <div className="text-center space-y-0.5">
        <div
          className={`text-sm font-semibold tracking-tight ${
            isConnected
              ? "text-emerald-400"
              : isError
                ? "text-rose-400"
                : "text-[var(--text-primary)]"
          }`}
        >
          {statusText}
        </div>
      </div>
    </div>
  );
}
