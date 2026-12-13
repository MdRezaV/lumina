import { useCallback, useEffect, useRef, useState } from "react";

type SaveStatus = "saved" | "saving" | "error";

export function useAutosave<T>(
  save: (value: T) => Promise<void>,
  onError: (error: unknown) => void,
  delay = 300,
  merge?: (pending: T, next: T) => T,
) {
  const [status, setStatus] = useState<SaveStatus>("saved");
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pending = useRef<{ value: T; save: typeof save; onError: typeof onError } | null>(null);
  const writing = useRef<Promise<void> | null>(null);
  const mounted = useRef(true);

  const flush = useCallback(async (): Promise<void> => {
    if (timer.current !== null) {
      clearTimeout(timer.current);
      timer.current = null;
    }
    if (writing.current) {
      await writing.current;
      await flush();
      return;
    }
    const edit = pending.current;
    if (!edit) return;
    pending.current = null;
    let result: SaveStatus = "saved";
    writing.current = Promise.resolve().then(() => edit.save(edit.value)).catch((error: unknown) => {
      result = "error";
      edit.onError(error);
    });
    await writing.current;
    writing.current = null;
    if (pending.current) {
      if (timer.current === null) await flush();
    } else if (mounted.current) {
      setStatus(result);
    }
  }, []);

  const schedule = useCallback((value: T) => {
    const next = merge && pending.current ? merge(pending.current.value, value) : value;
    pending.current = { value: next, save, onError };
    setStatus("saving");
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = setTimeout(() => void flush(), delay);
  }, [delay, flush, merge, onError, save]);

  const cancelPending = useCallback(() => {
    pending.current = null;
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
    if (!writing.current) setStatus("saved");
  }, []);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      void flush();
    };
  }, [flush]);

  return { status, schedule, flush, cancelPending };
}
