import { cn } from "cn"

interface LuminaMarkProps {
  className?: string
  /** Renders the mark as a wordmark next to the glyph. */
  withWordmark?: boolean
}

/**
 * The Lumina glyph: an open aperture ring around a bright core. The open
 * side of the ring reads as a path into the tunnel.
 */
export function LuminaMark({ className, withWordmark = false }: LuminaMarkProps) {
  return (
    <span className={cn("inline-flex items-center gap-2.5", className)}>
      <svg
        viewBox="0 0 32 32"
        className="size-7 shrink-0"
        aria-hidden="true"
        fill="none"
      >
        <circle
          cx="16"
          cy="16"
          r="12.5"
          stroke="currentColor"
          strokeWidth="3"
          opacity="0.28"
        />
        <path
          d="M16 3.5a12.5 12.5 0 0 1 0 25"
          stroke="currentColor"
          strokeWidth="3"
          strokeLinecap="round"
          opacity="0.85"
        />
        <circle cx="16" cy="16" r="5" fill="currentColor" />
      </svg>
      {withWordmark && (
        <span className="font-heading text-[19px] font-extrabold text-foreground tracking-tight">
          Lumina
        </span>
      )}
    </span>
  )
}
