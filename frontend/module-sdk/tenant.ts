// SPDX-License-Identifier: MIT
"use client";

import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { getInitials } from "@/components/ui";
import { BFF_PREFIX } from "@/lib/api/client";
import type { ApiError } from "@/lib/api/errors";
import { STALE_TIME } from "@/lib/query";
import { queryKeys } from "@/lib/realtime/keys";
import { type ActorKind, useModuleHost } from "./context";
import { useFormat } from "./hooks";
import { jsonRequest } from "./request";
import type { ApiSchemas } from "./types";

/** A resident of the flat as module code sees it: no dates, no room, no personal data. */
export interface ResidentOption {
  id: string;
  /** Name to show (the resident's display name). */
  displayName: string;
  nickname: string | null;
  initials: string;
}

function tenantUrl(tenantId: string, path: string): string {
  return `${BFF_PREFIX}/v1/tenants/${encodeURIComponent(tenantId)}${path}`;
}

/** Today in the flat's zone as `YYYY-MM-DD` (the `en-CA` locale prints ISO dates). */
function today(timeZone: string): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone }).format(new Date());
}

/** Residents living in the flat today, ordered by entry date; for pickers and name lookups. */
export function useResidents() {
  const { tenantId } = useModuleHost();
  const { timeZone } = useFormat();
  const day = today(timeZone);
  return useQuery<ApiSchemas["ResidentView"][], ApiError, ResidentOption[]>({
    queryKey: [...queryKeys.residents(tenantId), "active", day],
    queryFn: ({ signal }) =>
      jsonRequest("GET", tenantUrl(tenantId, `/residents?active_on=${day}`), undefined, signal),
    staleTime: STALE_TIME.config,
    select: (residents) =>
      residents.map((resident) => ({
        id: resident.id,
        displayName: resident.display_name,
        nickname: resident.nickname ?? null,
        initials: getInitials(resident.display_name),
      })),
  });
}

/**
 * Who is acting right now (the actor principle): every actor may do everything a flat member
 * may, so this is never about permissions. It answers "for whom?" before a module asks.
 */
export interface Actor {
  kind: ActorKind;
  /**
   * The resident the actor is: the one linked to a signed-in user. `null` for a kiosk and for a
   * user without link, whose module has to ask for whom something is meant.
   */
  resident: ResidentOption | null;
  /** The actor manages this flat (tenant or platform admin; a kiosk never does). For what to offer; the API enforces. */
  isAdmin: boolean;
}

function useMembership(enabled: boolean) {
  const { tenantId } = useModuleHost();
  return useQuery({
    queryKey: ["me", "membership", tenantId],
    queryFn: async ({ signal }) => {
      const body = await jsonRequest<ApiSchemas["Me"]>(
        "GET",
        `${BFF_PREFIX}/v1/me`,
        undefined,
        signal,
      );
      const membership = body.memberships.find((m) => m.tenant_id === tenantId);
      return {
        residentId: membership?.resident_id ?? null,
        isAdmin: body.global_admin || membership?.role === "tenant_admin",
      };
    },
    enabled,
    staleTime: STALE_TIME.config,
  });
}

/** The current actor. `data` is `undefined` while loading or failed; a kiosk is known at once. */
export function useActor() {
  const { actorKind } = useModuleHost();
  const kiosk = actorKind === "kiosk";
  const residents = useResidents();
  const membership = useMembership(!kiosk);
  const residentId = membership.data?.residentId ?? null;
  const resident = useMemo(
    () => residents.data?.find((entry) => entry.id === residentId) ?? null,
    [residents.data, residentId],
  );

  if (kiosk) {
    const data: Actor = { kind: "kiosk", resident: null, isAdmin: false };
    return {
      data,
      isPending: false,
      isError: false,
      error: null,
      refetch: () => Promise.resolve(),
    };
  }
  const error = membership.error ?? (residentId !== null ? residents.error : null);
  const pending = !error && (membership.isPending || (residentId !== null && residents.isPending));
  const data: Actor | undefined =
    pending || error || !membership.data
      ? undefined
      : { kind: "user", resident, isAdmin: membership.data.isAdmin };
  return {
    data,
    isPending: pending,
    isError: error != null,
    error,
    refetch: () => Promise.all([membership.refetch(), residents.refetch()]),
  };
}
