// SPDX-License-Identifier: MIT
import type { QueryKey } from "@tanstack/react-query";
import { queryKeys } from "./keys";

/** Event types of `GET /tenants/{t}/events` (concept: realtime). The payloads are thin (ids only). */
export const EVENT_TYPES = [
  "instance.data_changed",
  "instance.changed",
  "view.changed",
  "residents.changed",
  "session.revoked",
] as const;

export type RealtimeEventType = (typeof EVENT_TYPES)[number];

export function isRealtimeEventType(value: string): value is RealtimeEventType {
  return (EVENT_TYPES as readonly string[]).includes(value);
}

/**
 * Query key prefixes to invalidate for an event. `session.revoked` invalidates nothing (the
 * client reacts with `onSessionRevoked`). A malformed payload falls back to the widest prefix of
 * its type, so a lost id never leaves stale data.
 */
export function invalidationKeys(
  tenantId: string,
  type: RealtimeEventType,
  payload: unknown,
): QueryKey[] {
  const instanceId =
    typeof payload === "object" && payload !== null && "instance_id" in payload
      ? (payload as { instance_id: unknown }).instance_id
      : undefined;
  switch (type) {
    case "instance.data_changed":
      return [
        typeof instanceId === "string"
          ? queryKeys.instance(tenantId, instanceId)
          : queryKeys.allInstances(tenantId),
      ];
    case "instance.changed":
      // Config, name or enabled state changed: the list, the instance, and the views that skip it.
      return [
        queryKeys.instances(tenantId),
        typeof instanceId === "string"
          ? queryKeys.instance(tenantId, instanceId)
          : queryKeys.allInstances(tenantId),
        queryKeys.views(tenantId),
      ];
    case "view.changed":
      return [queryKeys.views(tenantId)];
    case "residents.changed":
      return [queryKeys.residents(tenantId), queryKeys.allInstances(tenantId)];
    case "session.revoked":
      return [];
  }
}

/** URL of the event stream below the BFF. */
export function eventsUrl(tenantId: string): string {
  return `/api/backend/v1/tenants/${encodeURIComponent(tenantId)}/events`;
}
