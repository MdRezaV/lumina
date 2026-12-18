import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"

export interface SelectFieldOption<T extends string> {
  value: T
  label: string
}

interface SelectFieldProps<T extends string> {
  value: T
  onValueChange: (value: T) => void
  options: SelectFieldOption<T>[]
  /** Accessible name for the trigger. */
  ariaLabel?: string
  disabled?: boolean
  id?: string
  className?: string
  placeholder?: string
}

/**
 * A typed wrapper around the shadcn select. The primitive is untyped, so this
 * keeps every option list in the app checked against its own value type.
 */
export function SelectField<T extends string>({
  value,
  onValueChange,
  options,
  ariaLabel,
  disabled,
  id,
  className,
  placeholder,
}: SelectFieldProps<T>) {
  return (
    <Select
      disabled={disabled}
      value={value}
      onValueChange={(next) => onValueChange(next as T)}
    >
      <SelectTrigger id={id} className={className} aria-label={ariaLabel}>
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent>
        <SelectGroup>
          {options.map((option) => (
            <SelectItem key={option.value} value={option.value}>
              {option.label}
            </SelectItem>
          ))}
        </SelectGroup>
      </SelectContent>
    </Select>
  )
}
