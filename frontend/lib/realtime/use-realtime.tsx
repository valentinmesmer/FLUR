// SPDX-License-Identifier: MIT
"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { type ConnectionState, startRealtime } from "./client";

export interface UseRealtimeOptions {
  /** Defaults to reloading the page (users); kiosks pass a redirect to pairing. */
  onSessionRevoked?: () => void;
}

/**
 * Keeps the tenant's queries fresh while the component is mounted (one `EventSource` per call;
 * mount it once per page). Without a working stream, queries still poll every 60 s
 * (`useInstanceQuery`). Returns the connection state, e.g. for a quiet "offline" hint.
 */
export function useRealtime(
  tenantId: string | undefined,
  { onSessionRevoked }: UseRealtimeOptions = {},
): ConnectionState {
  const queryClient = useQueryClient();
  const [state, setState] = useState<ConnectionState>("connecting");
  const revoked = useRef(onSessionRevoked);
  revoked.current = onSessionRevoked;

  useEffect(() => {
    if (!tenantId || typeof EventSource === "undefined") return;
    return startRealtime({
      tenantId,
      queryClient,
      onStateChange: setState,
      onSessionRevoked: () => (revoked.current ?? (() => window.location.reload()))(),
    });
  }, [tenantId, queryClient]);

  return state;
}
