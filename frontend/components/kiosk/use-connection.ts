// SPDX-License-Identifier: MIT
"use client";

import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { api, unwrap } from "@/lib/api/client";
import type { ConnectionState } from "@/lib/realtime/client";

/** How often the kiosk asks the backend whether it is still reachable. */
export const HEARTBEAT_MS = 10_000;

export type Connection = "checking" | "online" | "offline";

/**
 * Whether the kiosk reaches the backend (K6). A heartbeat on `GET /kiosk/me` runs while the page
 * is open; a failed heartbeat or a browser that reports no network means offline, and the next
 * successful heartbeat brings the kiosk back online. A stream that gave up counts as offline
 * until it reconnects.
 */
export function useConnection(stream: ConnectionState): Connection {
  // Starts "online" on the server and in the first client render (no hydration mismatch), then
  // follows the browser.
  const [browserOnline, setBrowserOnline] = useState(true);
  useEffect(() => {
    setBrowserOnline(navigator.onLine);
    const online = () => setBrowserOnline(true);
    const offline = () => setBrowserOnline(false);
    window.addEventListener("online", online);
    window.addEventListener("offline", offline);
    return () => {
      window.removeEventListener("online", online);
      window.removeEventListener("offline", offline);
    };
  }, []);

  const heartbeat = useQuery({
    queryKey: ["kiosk", "heartbeat"],
    queryFn: async () => unwrap(await api.GET("/api/v1/kiosk/me")),
    refetchInterval: HEARTBEAT_MS,
    refetchIntervalInBackground: true,
    staleTime: 0,
  });

  if (!browserOnline || heartbeat.isError || stream === "closed") return "offline";
  return heartbeat.isSuccess ? "online" : "checking";
}
