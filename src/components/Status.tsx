import { cn } from "cn"
import { Button } from "@/components/ui/button"
import type { ConnectionStatus } from "@/types/lumina"

export const STATUS_LABEL: Record<ConnectionStatus, string> = {
  connected: "Connected",
  connecting: "Connecting",
  disconnecting: "Disconnecting",
  disconnected: "Disconnected",
  error: "Connection failed",
}

export function statusTone(
  status: ConnectionStatus,
): { dot: string; text: string; chip: string } {
  switch (status) {
    case "connected":
      return {
        dot: "bg-success",
        text: "text-success",
        chip: "bg-success-soft text-success ring-success/25",
      }
    case "connecting":
    case "disconnecting":
      return {
        dot: "bg-warning",
        text: "text-warning",
        chip: "bg-warning-soft text-warning ring-warning/25",
      }
    case "error":
      return {
        dot: "bg-danger",
        text: "text-danger",
        chip: "bg-danger-soft text-danger ring-danger/25",
      }
    default:
      return {
        dot: "bg-idle",
        text: "text-muted-foreground",
        chip: "bg-muted text-muted-foreground ring-border",
      }
  }
}

interface StatusChipProps {
  status: ConnectionStatus
  className?: string
  showLabel?: boolean
}

/** A compact, colour-coded pill for the live tunnel state. */
export function StatusChip({
  status,
  className,
  showLabel = true,
}: StatusChipProps) {
  const tone = statusTone(status);
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[11px] font-medium ring-1 ring-inset",
        tone.chip,
        className,
      )}
    >
      <span className={cn("size-1.5 rounded-full", tone.dot)} aria-hidden="true" />
      {showLabel && <span>{STATUS_LABEL[status]}</span>}
    </span>
  )
}

interface StatusDotProps {
  status: ConnectionStatus
  className?: string
  /** Pulses the dot while the tunnel is in a transitional state. */
  pulse?: boolean
}

export function StatusDot({ status, className, pulse = false }: StatusDotProps) {
  const tone = statusTone(status);
  return (
    <span
      className={cn(
        "inline-block size-2 shrink-0 rounded-full",
        tone.dot,
        pulse &&
          (status === "connecting" || status === "disconnecting") &&
          "animate-pulse",
        className,
      )}
      aria-hidden="true"
    />
  )
}

interface IconButtonProps {
  label: string
  children: React.ReactNode
  className?: string
  onClick?: () => void
  variant?: "ghost" | "outline"
  disabled?: boolean
}

/** Square, hairline icon button used in dense toolbars. */
export function IconButton({
  label,
  children,
  className,
  onClick,
  variant = "ghost",
  disabled,
}: IconButtonProps) {
  return (
    <Button
      type="button"
      variant={variant}
      size="icon-sm"
      aria-label={label}
      title={label}
      onClick={onClick}
      disabled={disabled}
      className={cn("text-muted-foreground hover:text-foreground", className)}
    >
      {children}
    </Button>
  )
}
