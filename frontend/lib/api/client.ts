// SPDX-License-Identifier: MIT
/**
 * Typed API client. The browser talks only to the BFF (`/api/backend/*`, ADR-011); the generated
 * paths start with `/api/v1`, the BFF exposes them as `/api/backend/v1`.
 */
import createClient from "openapi-fetch";
import { toApiError } from "./errors";
import type { paths } from "./schema";

export const BFF_PREFIX = "/api/backend";

/** `/api/backend/api/v1/me` (client URL) -> `/api/backend/v1/me` (BFF URL). */
export function toBffUrl(url: string): string {
  return url.replace(`${BFF_PREFIX}/api/v1/`, `${BFF_PREFIX}/v1/`);
}

/** Sends the request to the BFF with the same-origin session cookie. */
export async function bffFetch(request: Request): Promise<Response> {
  const hasBody = request.method !== "GET" && request.method !== "HEAD";
  return fetch(toBffUrl(request.url), {
    method: request.method,
    headers: request.headers,
    body: hasBody ? await request.text() : undefined,
    signal: request.signal,
    credentials: "same-origin",
  });
}

export function createApiClient(baseUrl: string = BFF_PREFIX) {
  return createClient<paths>({ baseUrl, fetch: bffFetch });
}

/** Browser singleton; every module and page uses this one. */
export const api = createApiClient(
  typeof window === "undefined"
    ? `http://localhost${BFF_PREFIX}`
    : `${window.location.origin}${BFF_PREFIX}`,
);

/** Unwraps an `openapi-fetch` result: data on success, `ApiError` (problem JSON) otherwise. */
export function unwrap<T>(result: { data?: T; error?: unknown; response: Response }): T {
  if (result.error !== undefined || result.data === undefined) {
    if (result.response.status === 204 && result.error === undefined) return undefined as T;
    throw toApiError(result.response.status, result.error);
  }
  return result.data;
}
