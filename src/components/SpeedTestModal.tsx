import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp, ArrowUpDown, Gauge, X } from "lucide-react";
import type { SpeedTestDirection } from "../types/lumina";

interface SpeedTestModalProps {
  open: boolean;
  totalAvailable: number;
  initialDirection: SpeedTestDirection;
  initialSizeMb: number;
  initialLimit: number;
  onClose: () => void;
  onStart: (
    direction: SpeedTestDirection,
    sizeMb: number,
    limit: number
  ) => void;
}

const SIZES = [1, 5, 10, 50];
const LIMITS = [5, 10, 20, 50];

export function SpeedTestModal({
  open,
  totalAvailable,
  initialDirection,
  initialSizeMb,
  initialLimit,
  onClose,
  onStart,
}: SpeedTestModalProps) {
  const [direction, setDirection] =
    useState<SpeedTestDirection>(initialDirection);
  const [sizeMb, setSizeMb] = useState<number>(initialSizeMb);
  const [limit, setLimit] = useState<number>(initialLimit);

  useEffect(() => {
    if (!open) return;
    setDirection(initialDirection);
    setSizeMb(initialSizeMb);
    setLimit(initialLimit);
  }, [open, initialDirection, initialSizeMb, initialLimit]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const effectiveLimit =
    limit <= 0 || limit >= totalAvailable ? 0 : limit;
  const testedCount =
    effectiveLimit > 0 ? effectiveLimit : totalAvailable;
  const multiplier = direction === "both" ? 2 : 1;
  const totalMb = testedCount * sizeMb * multiplier;
  const isHeavy = totalMb >= 500;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="speed-test-title"
        className="surface-card w-full max-w-md rounded-2xl overflow-hidden"
      >
        <div className="flex items-center justify-between px-5 py-4 border-b border-[var(--border-hairline)]">
          <div className="flex items-center gap-2">
            <Gauge
              className="w-4 h-4 text-[var(--text-secondary)]"
              strokeWidth={1.5}
              aria-hidden="true"
            />
            <h2
              id="speed-test-title"
              className="text-base font-medium text-[var(--text-primary)]"
            >
              Speed test
            </h2>
          </div>
          <button
            type="button"
            aria-label="Close modal"
            onClick={onClose}
            className="p-1.5 rounded-lg text-[var(--text-muted)] interactive-hover hover:text-[var(--text-primary)] cursor-pointer"
          >
            <X className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          {/* Direction */}
          <div className="space-y-1.5">
            <div className="text-xs font-medium text-[var(--text-secondary)]">
              What to test
            </div>
            <div className="grid grid-cols-3 gap-1 p-1 rounded-xl bg-[var(--bg-app)] border border-[var(--border-hairline)]">
              {(
                [
                  { id: "download" as const, label: "Download", icon: ArrowDown },
                  { id: "upload" as const, label: "Upload", icon: ArrowUp },
                  { id: "both" as const, label: "Both", icon: ArrowUpDown },
                ] as const
              ).map((item) => {
                const Icon = item.icon;
                const active = direction === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => setDirection(item.id)}
                    className={`h-8 flex items-center justify-center gap-1.5 rounded-lg text-xs cursor-pointer ${
                      active
                        ? "surface-raised font-medium text-[var(--text-primary)]"
                        : "text-[var(--text-secondary)] interactive-hover"
                    }`}
                  >
                    <Icon className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                    <span>{item.label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Size per server */}
          <div className="space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium text-[var(--text-secondary)]">
                Data per server
              </span>
              <span className="text-xs text-[var(--text-muted)]">
                Larger gives steadier results
              </span>
            </div>
            <div className="grid grid-cols-4 gap-1 p-1 rounded-xl bg-[var(--bg-app)] border border-[var(--border-hairline)]">
              {SIZES.map((s) => {
                const active = sizeMb === s;
                return (
                  <button
                    key={s}
                    type="button"
                    onClick={() => setSizeMb(s)}
                    className={`h-8 rounded-lg font-mono text-xs tabular-nums cursor-pointer ${
                      active
                        ? "surface-raised font-medium text-[var(--text-primary)]"
                        : "text-[var(--text-secondary)] interactive-hover"
                    }`}
                  >
                    {s} MB
                  </button>
                );
              })}
            </div>
          </div>

          {/* How many servers */}
          {totalAvailable > 1 && (
            <div className="space-y-1.5">
              <div className="flex items-center justify-between">
                <span className="text-xs font-medium text-[var(--text-secondary)]">
                  Servers to test
                </span>
                <span className="font-mono text-xs text-[var(--text-muted)] tabular-nums">
                  {totalAvailable} shown
                </span>
              </div>
              <div className="flex flex-wrap gap-1 p-1 rounded-xl bg-[var(--bg-app)] border border-[var(--border-hairline)]">
                {LIMITS.filter((n) => n < totalAvailable).map((n) => {
                  const active = effectiveLimit === n;
                  return (
                    <button
                      key={n}
                      type="button"
                      onClick={() => setLimit(n)}
                      className={`flex-1 min-w-[44px] h-8 rounded-lg font-mono text-xs tabular-nums cursor-pointer ${
                        active
                          ? "surface-raised font-medium text-[var(--text-primary)]"
                          : "text-[var(--text-secondary)] interactive-hover"
                      }`}
                    >
                      {n}
                    </button>
                  );
                })}
                <button
                  type="button"
                  onClick={() => setLimit(0)}
                  className={`flex-1 min-w-[64px] h-8 px-2 rounded-lg font-mono text-xs tabular-nums cursor-pointer ${
                    effectiveLimit === 0
                      ? "surface-raised font-medium text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] interactive-hover"
                  }`}
                >
                  All ({totalAvailable})
                </button>
              </div>
            </div>
          )}

          {/* Estimated data usage */}
          <div className="surface-raised rounded-xl px-4 py-3 flex items-center justify-between">
            <span className="text-xs text-[var(--text-secondary)]">
              Estimated data
            </span>
            <span
              className={`font-mono text-xs font-medium tabular-nums ${
                isHeavy ? "text-[var(--warning)]" : "text-[var(--text-primary)]"
              }`}
            >
              {testedCount} × {sizeMb} MB{multiplier === 2 ? " × 2" : ""} ={" "}
              {totalMb} MB
            </span>
          </div>

          <div className="flex items-center justify-end gap-2 pt-1">
            <button
              type="button"
              onClick={onClose}
              className="h-9 px-4 rounded-lg text-xs font-medium text-[var(--text-secondary)] interactive-hover cursor-pointer"
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={() => {
                onStart(direction, sizeMb, effectiveLimit);
                onClose();
              }}
              className="btn-primary h-9 px-4 rounded-lg text-xs font-medium cursor-pointer"
            >
              Start test
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
