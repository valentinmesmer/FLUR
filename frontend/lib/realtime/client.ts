// SPDX-License-Identifier: MIT
import type { QueryClient, QueryKey } from "@tanstack/react-query";
import {
  EVENT_TYPES,
  eventsUrl,
  invalidationKeys,
  isRealtimeEventType,
  type RealtimeEventType,
} from "./events";

export type ConnectionState = "connecting" | "open" | "closed";

/** The part of `EventSource` the client uses (injectable for tests). */
export interface EventSourceLike {
  readyState: number;
  onopen: ((event: Event) => void) | null;
  onerror: ((event: Event) => void) | null;
  addEventListener(type: string, listener: (event: MessageEvent<string>) => void): void;
  close(): void;
}

export interface RealtimeOptions {
  tenantId: string;
  queryClient: QueryClient;
  /** `session.revoked`: a kiosk goes to pairing, a user reloads. */
  onSessionRevoked?: () => void;
  onStateChange?: (state: ConnectionState) => void;
  createEventSource?: (url: string) => EventSourceLike;
  /** Events within this window are coalesced into one invalidation per key. Default 150 ms. */
  debounceMs?: number;
  /** Reconnect delay is `min(maxMs, baseMs * 2^attempt)`, randomised between 50 % and 100 %. */
  reconnect?: { baseMs?: number; maxMs?: number };
  random?: () => number;
}

const EVENT_SOURCE_CLOSED = 2;

/**
 * Connects to the tenant's event stream and turns events into query invalidations (RT1–RT4):
 * debounced, with a jittered exponential reconnect when the browser gives up, and a full
 * invalidation of the tenant's data after every reconnect (events may have been missed).
 * Returns the function that stops everything.
 */
export function startRealtime(options: RealtimeOptions): () => void {
  const {
    tenantId,
    queryClient,
    onSessionRevoked,
    onStateChange,
    createEventSource = (url) => new EventSource(url) as unknown as EventSourceLike,
    debounceMs = 150,
    random = Math.random,
  } = options;
  const baseMs = options.reconnect?.baseMs ?? 1000;
  const maxMs = options.reconnect?.maxMs ?? 30_000;

  let source: EventSourceLike | null = null;
  let stopped = false;
  let attempt = 0;
  let hasConnected = false;
  let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
  let flushTimer: ReturnType<typeof setTimeout> | undefined;
  const pending = new Map<string, QueryKey>();

  const flush = () => {
    flushTimer = undefined;
    const keys = [...pending.values()];
    pending.clear();
    for (const queryKey of keys) void queryClient.invalidateQueries({ queryKey });
  };

  const enqueue = (keys: QueryKey[]) => {
    for (const key of keys) pending.set(JSON.stringify(key), key);
    if (pending.size > 0 && flushTimer === undefined) flushTimer = setTimeout(flush, debounceMs);
  };

  const handle = (type: RealtimeEventType, event: MessageEvent<string>) => {
    let payload: unknown;
    try {
      payload = JSON.parse(event.data);
    } catch {
      payload = undefined;
    }
    if (type === "session.revoked") {
      onSessionRevoked?.();
      return;
    }
    enqueue(invalidationKeys(tenantId, type, payload));
  };

  const connect = () => {
    if (stopped) return;
    onStateChange?.("connecting");
    const current = createEventSource(eventsUrl(tenantId));
    source = current;
    current.onopen = () => {
      attempt = 0;
      onStateChange?.("open");
      // Delivery is best effort: after a gap, re-fetch everything of the tenant.
      if (hasConnected) enqueue([[tenantId]]);
      hasConnected = true;
    };
    current.onerror = () => {
      // While the browser retries itself (CONNECTING) nothing to do; a closed source needs us.
      if (current.readyState !== EVENT_SOURCE_CLOSED || stopped) return;
      current.close();
      onStateChange?.("closed");
      const ceiling = Math.min(maxMs, baseMs * 2 ** attempt);
      attempt += 1;
      reconnectTimer = setTimeout(connect, ceiling * (0.5 + random() / 2));
    };
    for (const type of EVENT_TYPES) {
      current.addEventListener(type, (event) => {
        if (isRealtimeEventType(type)) handle(type, event);
      });
    }
  };

  connect();

  return () => {
    stopped = true;
    clearTimeout(reconnectTimer);
    clearTimeout(flushTimer);
    pending.clear();
    source?.close();
    source = null;
  };
}
