// SPDX-License-Identifier: MIT
"use client";

import { MutationCache, QueryCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { ApiError } from "@/lib/api/errors";
import { KIOSK_PAIR_PATH } from "@/lib/kiosk/pairing";
import { STALE_TIME, shouldRetry } from "@/lib/query";

/** K4: a revoked device (401 from the BFF) or a session revoked by the backend goes to pairing. */
export function sendToPairing(): void {
  window.location.assign(KIOSK_PAIR_PATH);
}

function handleError(error: unknown): void {
  if (error instanceof ApiError && error.status === 401) sendToPairing();
}

/**
 * The kiosk's own query client. It differs from the user client in one respect: a 401 means
 * "unpaired", not "log in", so it never redirects to the login page.
 */
export function makeKioskQueryClient(): QueryClient {
  return new QueryClient({
    queryCache: new QueryCache({ onError: handleError }),
    mutationCache: new MutationCache({ onError: handleError }),
    defaultOptions: {
      queries: { staleTime: STALE_TIME.config, retry: shouldRetry, refetchOnWindowFocus: true },
    },
  });
}

export function KioskQueryProvider({ children }: { children: ReactNode }) {
  const [client] = useState(makeKioskQueryClient);
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}
