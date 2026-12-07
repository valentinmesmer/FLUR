// SPDX-License-Identifier: MIT
/**
 * Query keys of tenant data: `[tenantId, area, ...]` (frontend-architecture, "Data fetching").
 * Realtime events invalidate by these prefixes, so everything that caches tenant data uses them.
 */
export const queryKeys = {
  /** Module types are platform-wide, not tenant-scoped. */
  moduleTypes: () => ["module-types"] as const,
  tenant: (tenantId: string) => [tenantId, "tenant"] as const,
  instances: (tenantId: string) => [tenantId, "instances"] as const,
  /** All queries of one instance, or only `path` (module routes) when given. */
  instance: (tenantId: string, instanceId: string, path?: string) =>
    path === undefined
      ? ([tenantId, "instance", instanceId] as const)
      : ([tenantId, "instance", instanceId, path] as const),
  /** Every instance of the tenant (all module data). */
  allInstances: (tenantId: string) => [tenantId, "instance"] as const,
  views: (tenantId: string) => [tenantId, "views"] as const,
  view: (tenantId: string, scope: "tenant" | "me", layout: string | null) =>
    [tenantId, "views", scope, layout] as const,
  residents: (tenantId: string) => [tenantId, "residents"] as const,
};
