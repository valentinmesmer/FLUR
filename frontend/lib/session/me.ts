// SPDX-License-Identifier: MIT
"use client";

import { useQuery } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { STALE_TIME } from "@/lib/query";

export type Me = components["schemas"]["Me"];
export type Membership = components["schemas"]["MeMembership"];

/** Not tenant-scoped, so the key has no tenant id. */
export const ME_QUERY_KEY = ["me"] as const;

export function useMe() {
  return useQuery({
    queryKey: ME_QUERY_KEY,
    queryFn: async () => unwrap(await api.GET("/api/v1/me")),
    staleTime: STALE_TIME.config,
  });
}

/** May the caller administer this flat? Global admins reach every flat's admin area. */
export function canAdminister(me: Me, membership: Membership | undefined): boolean {
  return me.global_admin || membership?.role === "tenant_admin";
}
