import { Power } from "lucide-react";
import type { ConnectionStatus } from "../types/lumina";

interface EclipseButtonProps {
  status: ConnectionStatus;
  disabled?: boolean;
  onClick: () => void;
}

export function EclipseButton({
  status,
  disabled,
  onClick,
}: EclipseButtonProps) {
  const isConnected = status === "connected";
  const isTransitioning =
    status === "connecting" || status === "disconnecting";
  const isError = status === "error";

  const ringStroke = isConnected
    ? "var(--positive)"
    : isTransitioning
      ? "var(--warning)"
      : isError
        ? "var(--negative)"
        : "var(--border-strong)";

  const statusText =
    status === "connected"
      ? "Connected"
      : status === "connecting"
        ? "Connecting"
        : status === "disconnecting"
          ? "Disconnecting"
          : status === "error"
            ? "Connection failed"
            : "Disconnected";

  const subtitleText =
    status === "connected"
      ? "Tunnel active"
      : status === "connecting"
        ? "Establishing route"
        : status === "disconnecting"
          ? "Closing tunnel"
          : status === "error"
            ? "Check logs or node settings"
            : disabled
              ? "Add a profile and core to start"
              : "Click to connect";

  return (
    <div className="flex flex-col items-center gap-4">
      <button
        type="button"
        disabled={disabled || isTransitioning}
        onClick={onClick}
        aria-label={statusText}
        aria-pressed={isConnected}
        className="relative group w-48 h-48 rounded-full flex items-center justify-center cursor-pointer disabled:cursor-not-allowed transition-transform duration-150 active:scale-[0.98]"
      >
        <svg
          viewBox="0 0 160 160"
          className={`absolute inset-0 w-full h-full ${
            isTransitioning ? "animate-spin-slow" : ""
          }`}
          aria-hidden="true"
        >
          {/* Outer engraved hairline ticks */}
          <circle
            cx="80"
            cy="80"
            r="76"
            fill="none"
            stroke="var(--border-hairline)"
            strokeWidth="1"
            strokeDasharray="2 6"
          />

          {/* Primary circuit ring */}
          <circle
            cx="80"
            cy="80"
            r="68"
            fill="none"
            stroke={ringStroke}
            strokeWidth={isConnected ? "2.5" : "1.5"}
            strokeLinecap="round"
            strokeDasharray={isTransitioning ? "110 320" : "428 0"}
            style={{
              transition: "stroke 200ms var(--ease-out), stroke-width 200ms var(--ease-out)",
            }}
          />
        </svg>

        {/* Mechanical center disc */}
        <div
          className={`relative z-10 w-32 h-32 rounded-full flex items-center justify-center border transition-colors duration-150 ${
            isConnected
              ? "bg-[var(--positive-soft)] border-[var(--positive)]"
              : isError
                ? "bg-[var(--negative-soft)] border-[var(--negative)]"
                : "surface-raised group-hover:border-[var(--border-strong)]"
          }`}
        >
          <Power
            aria-hidden="true"
            strokeWidth={1.5}
            className={`w-8 h-8 transition-colors duration-150 ${
              isConnected
                ? "text-[var(--positive)]"
                : isTransitioning
                  ? "text-[var(--warning)]"
                  : isError
                    ? "text-[var(--negative)]"
                    : "text-[var(--text-primary)]"
            }`}
          />
        </div>
      </button>

      <div className="text-center space-y-1">
        <div
          className={`text-base font-medium ${
            isConnected
              ? "text-[var(--positive)]"
              : isError
                ? "text-[var(--negative)]"
                : "text-[var(--text-primary)]"
          }`}
        >
          {statusText}
        </div>
        <div className="text-sm text-[var(--text-muted)]">{subtitleText}</div>
      </div>
    </div>
  );
}
