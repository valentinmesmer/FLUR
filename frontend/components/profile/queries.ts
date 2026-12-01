// SPDX-License-Identifier: MIT
"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { STALE_TIME } from "@/lib/query";
import { queryKeys } from "@/lib/realtime/keys";

export type ResidentView = components["schemas"]["ResidentView"];
export type ResidentPatch = components["schemas"]["ResidentPatch"];

/** Residents of the flat (members may read the list; names only, the API decides the rest). */
export function useResidents(tenantId: string) {
  return useQuery({
    queryKey: queryKeys.residents(tenantId),
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/residents", {
          params: { path: { tenant_id: tenantId } },
        }),
      ),
    staleTime: STALE_TIME.config,
  });
}

/**
 * Resident changes show up in the admin lists and in every module that reads residents, so all of
 * them are refreshed.
 */
function useRefreshAfterChange(tenantId: string) {
  const queryClient = useQueryClient();
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: queryKeys.residents(tenantId) }),
      queryClient.invalidateQueries({ queryKey: queryKeys.allInstances(tenantId) }),
      queryClient.invalidateQueries({ queryKey: [tenantId, "admin"] }),
    ]);
}

/** Nickname and birthday of the resident themself (the API rejects other fields for them). */
export function useUpdateResident(tenantId: string) {
  const refresh = useRefreshAfterChange(tenantId);
  return useMutation({
    mutationFn: async ({ residentId, body }: { residentId: string; body: ResidentPatch }) =>
      unwrap(
        await api.PATCH("/api/v1/tenants/{tenant_id}/residents/{id}", {
          params: { path: { tenant_id: tenantId, id: residentId } },
          body,
        }),
      ),
    onSuccess: () => refresh(),
  });
}
