import { SelectField } from "@/components/SelectField"
import type { SetupView } from "@/types/lumina"

interface SetupPickerProps {
  setups: SetupView[]
  value: string | null
  onValueChange: (setupId: string) => void
  /** The setup that is picked when nothing else is given. */
  fallbackId?: string | null
  className?: string
  id?: string
  ariaLabel?: string
}

/**
 * Picks the setup a page is about. The default setup is the one that comes
 * first, so a page without a choice of its own still has something to show.
 */
export function SetupPicker({
  setups,
  value,
  onValueChange,
  fallbackId,
  className,
  id,
  ariaLabel = "Setup",
}: SetupPickerProps) {
  if (setups.length === 0) return null;

  const selected =
    setups.find((s) => s.id === value)?.id ??
    setups.find((s) => s.id === fallbackId)?.id ??
    setups[0].id;

  return (
    <SelectField
      value={selected}
      onValueChange={onValueChange}
      options={setups.map((setup) => ({
        value: setup.id,
        // The default setup is often called "default": repeating it would
        // read as "Default (default)".
        label:
          setup.default && !/^default$/i.test(setup.name)
            ? `${setup.name} (default)`
            : setup.name,
      }))}
      className={className}
      id={id}
      ariaLabel={ariaLabel}
    />
  )
}
