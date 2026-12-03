import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown } from "lucide-react";

export interface SelectOption<T extends string> {
  value: T;
  label: string;
}

interface SelectProps<T extends string> {
  value: T;
  onChange: (value: T) => void;
  options: SelectOption<T>[];
  ariaLabel: string;
  className?: string;
  variant?: "input" | "ghost";
}

export function Select<T extends string>({
  value,
  onChange,
  options,
  ariaLabel,
  className = "",
  variant = "input",
}: SelectProps<T>) {
  const [open, setOpen] = useState(false);
  const [focusedIdx, setFocusedIdx] = useState(-1);
  const containerRef = useRef<HTMLDivElement>(null);

  const selected = options.find((o) => o.value === value) ?? options[0];

  useEffect(() => {
    if (!open) return;
    const handleOutside = (e: MouseEvent) => {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setFocusedIdx((i) => (i + 1) % options.length);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setFocusedIdx((i) => (i - 1 + options.length) % options.length);
      } else if (e.key === "Enter" && focusedIdx >= 0) {
        e.preventDefault();
        const opt = options[focusedIdx];
        if (opt) {
          onChange(opt.value);
          setOpen(false);
        }
      }
    };
    document.addEventListener("mousedown", handleOutside);
    window.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleOutside);
      window.removeEventListener("keydown", handleKey);
    };
  }, [open, focusedIdx, options, onChange]);

  const toggle = () => {
    setOpen((prev) => {
      const next = !prev;
      if (next) {
        setFocusedIdx(options.findIndex((o) => o.value === value));
      }
      return next;
    });
  };

  const triggerClasses =
    variant === "ghost"
      ? "h-9 px-2.5 rounded-lg text-[15px] font-medium text-[var(--text-primary)] interactive-hover inline-flex items-center gap-1.5 cursor-pointer"
      : "surface-input w-full h-10 px-3.5 rounded-lg text-sm text-[var(--text-primary)] inline-flex items-center justify-between gap-2 cursor-pointer";

  return (
    <div ref={containerRef} className={`relative ${className}`}>
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={ariaLabel}
        onClick={toggle}
        className={triggerClasses}
      >
        <span className="truncate">{selected?.label ?? ""}</span>
        <ChevronDown
          aria-hidden="true"
          strokeWidth={1.5}
          className={`w-3.5 h-3.5 text-[var(--text-muted)] shrink-0 transition-transform duration-150 ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open && (
        <div
          role="listbox"
          aria-label={ariaLabel}
          className="absolute left-0 top-full mt-1 z-40 min-w-full w-max max-w-[calc(100vw-2rem)] sm:max-w-[260px] rounded-xl p-1 bg-[var(--bg-surface)] border border-[var(--border-strong)] shadow-lg"
        >
          {options.map((opt, idx) => {
            const isSelected = opt.value === value;
            const isFocused = idx === focusedIdx;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={isSelected}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
                className={`w-full h-9 px-3 rounded-lg text-sm flex items-center justify-between gap-3 cursor-pointer ${
                  isSelected
                    ? "bg-[var(--bg-raised)] text-[var(--text-primary)] font-medium"
                    : isFocused
                      ? "bg-[var(--bg-hover)] text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] interactive-hover hover:text-[var(--text-primary)]"
                }`}
              >
                <span className="truncate">{opt.label}</span>
                {isSelected && (
                  <Check
                    className="w-3.5 h-3.5 text-[var(--positive)] shrink-0"
                    strokeWidth={2}
                    aria-hidden="true"
                  />
                )}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
