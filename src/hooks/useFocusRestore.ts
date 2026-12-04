import { useCallback, useLayoutEffect, useRef } from "react"

/**
 * Puts the focus back on the element that opened a dialog.
 *
 * Radix only restores the focus for a trigger it owns. Our dialogs are
 * opened from a button that lives somewhere else in the tree, so the
 * focus is dropped to the body when they close.
 *
 * The opener is captured in a layout effect: at that point the dialog has
 * been painted but Radix has not moved the focus into it yet.
 */
export function useFocusRestore(open: boolean) {
  const opener = useRef<HTMLElement | null>(null)

  useLayoutEffect(() => {
    if (!open) return
    const active = document.activeElement
    if (active instanceof HTMLElement) opener.current = active
  }, [open])

  return useCallback(() => {
    const target = opener.current
    if (!target) return
    requestAnimationFrame(() => {
      if (target.isConnected) target.focus()
    })
  }, [])
}
