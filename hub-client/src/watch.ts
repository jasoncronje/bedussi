// An optional reconnecting watcher for `/v1/events`. Callers that want their
// own policy can use `HubClient.events` directly.

import type { HubClient } from "./client.js";
import { HubForbiddenError, HubUnauthorizedError } from "./errors.js";
import type { HubState } from "./types.js";

export interface WatchStateOptions {
  /** Each new state (on connect and after every change). */
  onState: (state: HubState) => void;
  /** Connected (true) or lost (false); called on changes only. */
  onConnection?: (connected: boolean) => void;
  /** Every failure, before the retry. Fatal ones (401, 403) stop the watcher. */
  onError?: (error: unknown, willRetry: boolean) => void;
  /** Stops the watcher. */
  signal?: AbortSignal;
  /**
   * No byte for this long means the connection is dead (the hub sends a
   * keepalive every 15 s). Default 45 s.
   */
  idleTimeoutMs?: number;
  /** First retry delay, doubling to `maxRetryMs`. Default 1 s. */
  minRetryMs?: number;
  /** Default 30 s. */
  maxRetryMs?: number;
}

/**
 * Follows `/v1/events`, reconnecting with backoff after drops, timeouts and
 * errors. Stops on abort, or on 401/403 (the device must pair again).
 * Resolves when it stops.
 */
export async function watchState(client: HubClient, options: WatchStateOptions): Promise<void> {
  const { onState, onConnection, onError, signal } = options;
  const idleMs = options.idleTimeoutMs ?? 45_000;
  const minRetry = options.minRetryMs ?? 1_000;
  const maxRetry = options.maxRetryMs ?? 30_000;
  let delay = minRetry;
  let connected = false;
  const setConnected = (c: boolean): void => {
    if (c !== connected) {
      connected = c;
      onConnection?.(c);
    }
  };

  while (!signal?.aborted) {
    const attempt = new AbortController();
    const stop = (): void => attempt.abort();
    signal?.addEventListener("abort", stop, { once: true });
    let timer: ReturnType<typeof setTimeout> | undefined;
    let timedOut = false;
    const arm = (): void => {
      if (timer !== undefined) clearTimeout(timer);
      timer = setTimeout(() => {
        timedOut = true;
        attempt.abort();
      }, idleMs);
    };
    try {
      arm();
      for await (const event of client.events(attempt.signal)) {
        arm();
        if (event.type === "state") {
          setConnected(true);
          delay = minRetry;
          onState(event.state);
        }
      }
      if (!signal?.aborted) onError?.(new Error(timedOut ? "events stream went quiet" : "events stream ended"), true);
    } catch (error) {
      if (signal?.aborted) break;
      const fatal = error instanceof HubUnauthorizedError || error instanceof HubForbiddenError;
      onError?.(timedOut ? new Error("events stream went quiet") : error, !fatal);
      if (fatal) {
        setConnected(false);
        return;
      }
    } finally {
      if (timer !== undefined) clearTimeout(timer);
      signal?.removeEventListener("abort", stop);
    }
    setConnected(false);
    if (signal?.aborted) break;
    await sleep(delay, signal);
    delay = Math.min(delay * 2, maxRetry);
  }
  setConnected(false);
}

function sleep(ms: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    const t = setTimeout(done, ms);
    function done(): void {
      clearTimeout(t);
      signal?.removeEventListener("abort", done);
      resolve();
    }
    signal?.addEventListener("abort", done, { once: true });
  });
}
