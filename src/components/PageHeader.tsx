import type { ReactNode, Ref } from "react"
import { cn } from "cn"
import { SidebarTrigger, useSidebar } from "@/components/ui/sidebar"
import { Button } from "@/components/ui/button"

interface PageHeaderProps {
  title: string
  description?: ReactNode
  /** Actions rendered on the trailing edge of the header. */
  actions?: ReactNode
  actionsClassName?: string
  /** A back affordance rendered before the title. */
  onBack?: () => void
  backLabel?: string
  className?: string
}

/**
 * The sticky masthead every page shares: title on the left, the page's
 * primary actions on the right.
 */
export function PageHeader({
  title,
  description,
  actions,
  actionsClassName,
  onBack,
  backLabel = "Back",
  className,
}: PageHeaderProps) {
  const { open, isMobile } = useSidebar();
  return (
    <header
      className={cn(
        "flex min-h-16 shrink-0 flex-wrap items-center justify-between gap-x-3 gap-y-2 border-b border-hairline bg-canvas px-4 py-3 sm:px-6",
        className,
      )}
    >
      <div className="flex min-w-20 sm:min-w-28 flex-1 items-center gap-2">
        {!open && !isMobile && <SidebarTrigger aria-label="Show sidebar" />}
        {onBack && (
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={backLabel}
            title={backLabel}
            onClick={onBack}
            className="mt-0.5 text-muted-foreground hover:text-foreground"
          >
            <svg viewBox="0 0 24 24" className="size-4" fill="none" aria-hidden="true">
              <path
                d="M15 5l-7 7 7 7"
                stroke="currentColor"
                strokeWidth="1.75"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </Button>
        )}
        <div className="min-w-0">
          <h1 className="font-heading text-xl font-bold tracking-tight text-foreground">
            {title}
          </h1>
          {description && (
            <p className="mt-0.5 hidden max-w-2xl break-words text-xs leading-relaxed lg:line-clamp-2 text-muted-foreground">
              {description}
            </p>
          )}
        </div>
      </div>

      {actions && (
        <div className={cn("flex max-w-full flex-wrap items-center gap-1.5 sm:gap-2", actionsClassName)}>
          {actions}
        </div>
      )}
    </header>
  )
}

/** The scrollable body of a page, below the masthead. */
export function PageBody({
  className,
  children,
  ref,
}: {
  className?: string
  children: ReactNode
  ref?: Ref<HTMLDivElement>
}) {
  return (
    <div
      ref={ref}
      className={cn(
        "min-h-0 flex-1 overflow-y-auto overscroll-contain",
        // Room for the mobile bottom bar so the last row of a page is never
        // flush against it.
        "pb-[calc(3.75rem+env(safe-area-inset-bottom))] md:pb-0",
        className,
      )}
    >
      {children}
    </div>
  )
}
