// SPDX-License-Identifier: MIT
import { MutationCache, QueryCache, QueryClient } from "@tanstack/react-query";
import { ApiError } from "@/lib/api/errors";

/** Stale times per data class (caching concept, "Frontend"). Transit data uses `refresh_seconds`. */
export const STALE_TIME = {
  /** Module types and other rarely changing reference data: 10 min. */
  static: 10 * 60_000,
  /** Configuration (flat, rooms, residents, instances): 60 s. */
  config: 60_000,
  /** Live data: always stale; SSE invalidation keeps it fresh. */
  live: 0,
} as const;

export const MAX_RETRIES = 2;

/** 4xx answers are final (retrying cannot help); network errors and 5xx retry a few times. */
export function shouldRetry(failureCount: number, error: unknown): boolean {
  if (error instanceof ApiError && error.status >= 400 && error.status < 500) return false;
  return failureCount < MAX_RETRIES;
}

/** The session is gone (refresh failed): go to the IdP. */
function redirectToSignIn(): void {
  if (typeof window === "undefined") return;
  const callbackUrl = encodeURIComponent(window.location.pathname + window.location.search);
  window.location.assign(`/sign-in?callbackUrl=${callbackUrl}`);
}

function handleError(error: unknown): void {
  if (error instanceof ApiError && error.status === 401) redirectToSignIn();
}

export function makeQueryClient(): QueryClient {
  return new QueryClient({
    queryCache: new QueryCache({ onError: handleError }),
    mutationCache: new MutationCache({ onError: handleError }),
    defaultOptions: {
      queries: { staleTime: STALE_TIME.config, retry: shouldRetry, refetchOnWindowFocus: true },
    },
  });
}
