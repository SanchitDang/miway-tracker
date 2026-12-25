import { useCallback, useEffect, useRef, useState } from 'react';

export interface Polled<T> {
  data: T | null;
  /** When `data` arrived, by this device's clock. */
  receivedAt: number | null;
  /** Set while the latest attempt has failed. Older `data` is kept. */
  error: Error | null;
  loading: boolean;
  refresh: () => void;
}

type State<T> = Omit<Polled<T>, 'refresh'>;

/**
 * Loads now, then again `intervalMs` after each answer, so slow requests never
 * pile up. It pauses while the app is in the background and catches up on
 * return. `intervalMs` of `null` retries only after errors.
 *
 * `load` must keep its identity between renders; a new one starts afresh.
 */
export function usePolling<T>(
  load: (signal: AbortSignal) => Promise<T>,
  intervalMs: number | null,
): Polled<T> {
  const [state, setState] = useState<State<T>>({
    data: null,
    receivedAt: null,
    error: null,
    loading: true,
  });
  const run = useRef<() => void>(() => undefined);

  useEffect(() => {
    let timer: number | undefined;
    let current: AbortController | null = null;
    let failed = false;

    const attempt = async () => {
      window.clearTimeout(timer);
      current?.abort();
      const controller = new AbortController();
      current = controller;
      setState((previous) => ({ ...previous, loading: true }));

      let wait = intervalMs;
      try {
        const data = await load(controller.signal);
        if (controller.signal.aborted) return;
        failed = false;
        setState({ data, receivedAt: Date.now(), error: null, loading: false });
      } catch (error) {
        if (controller.signal.aborted) return;
        failed = true;
        const reason = error instanceof Error ? error : new Error(String(error));
        setState((previous) => ({ ...previous, error: reason, loading: false }));
        wait ??= RETRY_MS;
      }
      current = null;
      if (wait !== null && !document.hidden) timer = window.setTimeout(start, wait);
    };
    const start = () => void attempt();

    const onVisibilityChange = () => {
      if (document.hidden) window.clearTimeout(timer);
      else if (current === null && (intervalMs !== null || failed)) start();
    };

    run.current = start;
    start();
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => {
      document.removeEventListener('visibilitychange', onVisibilityChange);
      window.clearTimeout(timer);
      current?.abort();
    };
  }, [load, intervalMs]);

  const refresh = useCallback(() => {
    run.current();
  }, []);
  return { ...state, refresh };
}

const RETRY_MS = 15_000;
