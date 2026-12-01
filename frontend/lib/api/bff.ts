// SPDX-License-Identifier: MIT
/** Pure helpers of the BFF proxy (`app/api/backend/[...path]/route.ts`). */

export const SAFE_METHODS = new Set(["GET", "HEAD", "OPTIONS"]);

/** Request headers forwarded to the backend; everything else (cookies, hop-by-hop) is dropped. */
const FORWARDED_REQUEST_HEADERS = [
  "accept",
  "accept-language",
  "content-type",
  "if-none-match",
  "if-match",
  "last-event-id",
];

/** Response headers passed back to the browser. */
const FORWARDED_RESPONSE_HEADERS = [
  "content-type",
  "content-disposition",
  "cache-control",
  "etag",
  "retry-after",
  "x-request-id",
];

/**
 * Maps the catch-all segments to the backend path (`["v1","me"]` -> `/api/v1/me`), or `null`
 * when the path is not allowed: only `^/v1/` is proxied and no segment may climb or escape.
 */
export function backendPath(segments: readonly string[]): string | null {
  if (segments[0] !== "v1" || segments.length < 2) return null;
  for (const segment of segments) {
    if (segment === "" || segment === "." || segment === "..") return null;
    if (/[/\\\0]/.test(segment)) return null;
  }
  return `/api/${segments.map(encodeURIComponent).join("/")}`;
}

/** Requests that change state must come from this site (CSRF); the `Origin` header decides. */
export function isOriginAllowed(
  method: string,
  origin: string | null,
  host: string | null,
): boolean {
  if (SAFE_METHODS.has(method.toUpperCase())) return true;
  if (!origin || !host) return false;
  try {
    return new URL(origin).host === host;
  } catch {
    return false;
  }
}

/** The host the browser used: the proxy's forwarded host, else `Host`. */
export function requestHost(headers: Headers): string | null {
  const forwarded = headers.get("x-forwarded-host")?.split(",")[0]?.trim();
  return forwarded || headers.get("host");
}

export function forwardRequestHeaders(
  incoming: Headers,
  authorization: string | null,
  requestId: string,
): Headers {
  const headers = new Headers();
  for (const name of FORWARDED_REQUEST_HEADERS) {
    const value = incoming.get(name);
    if (value) headers.set(name, value);
  }
  headers.set("x-request-id", incoming.get("x-request-id") || requestId);
  if (authorization) headers.set("authorization", authorization);
  return headers;
}

export function forwardResponseHeaders(upstream: Headers, requestId: string): Headers {
  const headers = new Headers();
  for (const name of FORWARDED_RESPONSE_HEADERS) {
    const value = upstream.get(name);
    if (value) headers.set(name, value);
  }
  if (!headers.has("x-request-id")) headers.set("x-request-id", requestId);
  return headers;
}

export interface BffProblem {
  status: number;
  title: string;
  code: string;
  detail: string;
}

/** RFC 7807 body in the backend's shape, for errors the BFF itself raises. */
export function problemResponse(problem: BffProblem, headers?: Headers): Response {
  const out = new Headers(headers);
  out.set("content-type", "application/problem+json");
  out.set("cache-control", "no-store");
  return new Response(JSON.stringify({ type: "about:blank", ...problem }), {
    status: problem.status,
    headers: out,
  });
}

/** The backend answers within 15 s (503 `request_timeout`); the BFF gives up a bit later. */
export const UPSTREAM_TIMEOUT_MS = 20_000;

export interface UpstreamDeadline {
  /** Aborts when the client goes away or the deadline passes. */
  signal: AbortSignal;
  /** `true` once the deadline (not the client) aborted the call. */
  expired: () => boolean;
  /** Call when the response headers arrived: a running stream (SSE) is never cut. */
  cancel: () => void;
}

/** Limits the wait for the backend's response headers, not the streaming of its body. */
export function upstreamDeadline(
  client: AbortSignal,
  ms: number = UPSTREAM_TIMEOUT_MS,
): UpstreamDeadline {
  const controller = new AbortController();
  let expired = false;
  const timer = setTimeout(() => {
    expired = true;
    controller.abort();
  }, ms);
  const onClientAbort = () => {
    clearTimeout(timer);
    controller.abort(client.reason);
  };
  if (client.aborted) onClientAbort();
  else client.addEventListener("abort", onClientAbort, { once: true });
  return {
    signal: controller.signal,
    expired: () => expired,
    // Only the timer stops: a client that goes away still aborts the upstream call.
    cancel: () => clearTimeout(timer),
  };
}
