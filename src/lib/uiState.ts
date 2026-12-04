/**
 * The state of the pages that belongs to the interface, not to the proxy:
 * the group that is open, the setup that is being edited, the setup a page
 * is about. It is kept in the browser storage, so it is still there the next
 * time the app starts.
 */
const PREFIX = "lumina.uiState.";

/** Reads a remembered piece of interface state. */
export function loadUiState(key: string): string | null {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage.getItem(PREFIX + key);
  } catch {
    return null;
  }
}

/**
 * Remembers a piece of interface state. A null value forgets it, so the page
 * starts from its default again.
 */
export function saveUiState(key: string, value: string | null): void {
  if (typeof window === "undefined") return;
  try {
    const full = PREFIX + key;
    if (value === null) {
      window.localStorage.removeItem(full);
    } else {
      window.localStorage.setItem(full, value);
    }
  } catch {
    // ignore storage errors
  }
}
