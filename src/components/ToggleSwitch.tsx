interface ToggleSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  description?: string;
}

export function ToggleSwitch({
  checked,
  onChange,
  label,
  description,
}: ToggleSwitchProps) {
  return (
    <div className="flex items-center justify-between gap-4">
      {label ? (
        <div className="min-w-0">
          <div className="text-sm font-normal text-[var(--text-primary)]">
            {label}
          </div>
          {description && (
            <div className="text-[13px] text-[var(--text-muted)] mt-0.5">
              {description}
            </div>
          )}
        </div>
      ) : null}

      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label || "Toggle"}
        onClick={() => onChange(!checked)}
        className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border transition-colors duration-150 cursor-pointer ${
          checked
            ? "bg-[var(--btn-primary-bg)] border-[var(--btn-primary-bg)]"
            : "bg-[var(--bg-raised)] border-[var(--border-strong)]"
        }`}
      >
        <span
          className={`inline-block h-4 w-4 rounded-full transition-transform duration-150 ${
            checked
              ? "translate-x-5 bg-[var(--btn-primary-fg)]"
              : "translate-x-1 bg-[var(--text-secondary)]"
          }`}
        />
      </button>
    </div>
  );
}
