// A slow response must finish before the next poll begins. A wake-up during
// a request queues one follow-up, even if many status events arrive together.
export function visiblePoll(
  read: (current: () => boolean) => Promise<void>,
  interval: () => number,
  immediate = true,
) {
  let stopped = false;
  let pending = false;
  let again = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const current = () => !stopped;

  function schedule(delay: number) {
    clearTimeout(timer);
    if (stopped || document.hidden) return;
    timer = setTimeout(run, delay);
  }
  async function run() {
    if (stopped || document.hidden) return;
    if (pending) {
      again = true;
      return;
    }
    pending = true;
    try {
      await read(current);
    } catch {
      // A transient read failure leaves the last snapshot in place.
    } finally {
      pending = false;
      schedule(again ? 0 : interval());
      again = false;
    }
  }
  const wake = () => schedule(0);
  document.addEventListener("visibilitychange", wake);
  schedule(immediate ? 0 : interval());
  return {
    wake,
    stop() {
      stopped = true;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", wake);
    },
  };
}
