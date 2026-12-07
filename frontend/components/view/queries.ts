// SPDX-License-Identifier: MIT
"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { STALE_TIME } from "@/lib/query";
import { queryKeys } from "@/lib/realtime/keys";
import type { ModuleConfig, ModuleInstance } from "@/module-sdk";

export type ModuleTypeInfo = Omit<
  components["schemas"]["ModuleTypeDto"],
  "config_schema" | "default_config"
> & { config_schema: Record<string, unknown>; default_config: ModuleConfig };
export type InstanceSecret = components["schemas"]["SecretItem"];
export type ViewDto = components["schemas"]["ViewDto"];
export type ViewDocument = components["schemas"]["ViewDocument"];
export type ViewItem = components["schemas"]["ViewItem"];
export type Layout = components["schemas"]["Layout"];
export type KioskSettings = components["schemas"]["KioskSettings"];

/** The flat (for its time zone); `GET /tenants/{t}`. */
export function useTenantInfo(tenantId: string) {
  return useQuery({
    queryKey: queryKeys.tenant(tenantId),
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}", { params: { path: { tenant_id: tenantId } } }),
      ),
    staleTime: STALE_TIME.static,
  });
}

/** Enabled module types with schema and default config; platform-wide, rarely changing. */
export function useModuleTypes() {
  return useQuery({
    queryKey: queryKeys.moduleTypes(),
    queryFn: async () => unwrap(await api.GET("/api/v1/module-types")) as ModuleTypeInfo[],
    staleTime: STALE_TIME.static,
  });
}

/** All instances of the flat, including disabled and unavailable ones. */
export function useInstances(tenantId: string) {
  return useQuery({
    queryKey: queryKeys.instances(tenantId),
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/instances", {
          params: { path: { tenant_id: tenantId } },
        }),
      ) as unknown as ModuleInstance[],
    staleTime: STALE_TIME.config,
  });
}

/**
 * `tenant`: the tenant view (`kiosk` layout; admins, kiosk settings); `me`: the personal view of a
 * layout (`phone`, `desktop`), or the tenant view when there is none.
 */
export function useView(tenantId: string, scope: "tenant" | "me", layout: Layout | null) {
  return useQuery({
    queryKey: queryKeys.view(tenantId, scope, layout),
    queryFn: async () => {
      const params = { params: { path: { tenant_id: tenantId, layout: layout as Layout } } };
      return scope === "tenant"
        ? unwrap(await api.GET("/api/v1/tenants/{tenant_id}/views/tenant/{layout}", params))
        : unwrap(await api.GET("/api/v1/tenants/{tenant_id}/views/me/{layout}", params));
    },
    enabled: layout !== null,
    staleTime: STALE_TIME.config,
  });
}

export interface InstanceInput {
  name?: string;
  enabled?: boolean;
  config?: ModuleConfig;
}

/** The secrets of one instance: every name its module declares, set or not (never values). */
export function useInstanceSecrets(tenantId: string, instanceId: string) {
  return useQuery({
    queryKey: [...queryKeys.instances(tenantId), instanceId, "secrets"] as const,
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/instances/{instance_id}/secrets", {
          params: { path: { tenant_id: tenantId, instance_id: instanceId } },
        }),
      ),
    staleTime: STALE_TIME.config,
  });
}

/** Set, replace or remove one secret of an instance; the value is sent once and never read back. */
export function useInstanceSecretMutations(tenantId: string, instanceId: string) {
  const queryClient = useQueryClient();
  const refresh = () =>
    queryClient.invalidateQueries({
      queryKey: [...queryKeys.instances(tenantId), instanceId, "secrets"],
    });
  const put = useMutation({
    mutationFn: async ({ name, value }: { name: string; value: string }) =>
      unwrap(
        await api.PUT("/api/v1/tenants/{tenant_id}/instances/{instance_id}/secrets/{name}", {
          params: { path: { tenant_id: tenantId, instance_id: instanceId, name } },
          body: { value },
        }),
      ),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: async (name: string) =>
      unwrap(
        await api.DELETE("/api/v1/tenants/{tenant_id}/instances/{instance_id}/secrets/{name}", {
          params: { path: { tenant_id: tenantId, instance_id: instanceId, name } },
        }),
      ),
    onSuccess: refresh,
  });
  return { put, remove };
}

/** Create, update (also `dryRun`), and delete instances; refreshes the lists afterwards. */
export function useInstanceMutations(tenantId: string) {
  const queryClient = useQueryClient();
  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: queryKeys.instances(tenantId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.views(tenantId) });
  };
  const create = useMutation({
    mutationFn: async (input: { module_type: string; name: string }) =>
      unwrap(
        await api.POST("/api/v1/tenants/{tenant_id}/instances", {
          params: { path: { tenant_id: tenantId } },
          body: input,
        }),
      ) as unknown as ModuleInstance,
    onSuccess: refresh,
  });
  const update = useMutation({
    mutationFn: async ({ id, dryRun, ...body }: InstanceInput & { id: string; dryRun?: boolean }) =>
      unwrap(
        await api.PUT("/api/v1/tenants/{tenant_id}/instances/{instance_id}", {
          params: {
            path: { tenant_id: tenantId, instance_id: id },
            query: dryRun ? { dry_run: true } : undefined,
          },
          body: { ...body, config: body.config as Record<string, never> | undefined },
        }),
      ) as unknown as ModuleInstance | { valid: true },
    onSuccess: (_result, variables) => {
      if (!variables.dryRun) refresh();
    },
  });
  const remove = useMutation({
    mutationFn: async (id: string) =>
      unwrap(
        await api.DELETE("/api/v1/tenants/{tenant_id}/instances/{instance_id}", {
          params: { path: { tenant_id: tenantId, instance_id: id } },
        }),
      ),
    onSuccess: refresh,
  });
  return { create, update, remove };
}

/** Result of a dry run: `{valid: true}` instead of an instance. */
export function isDryRunOk(result: unknown): result is { valid: true } {
  return (
    typeof result === "object" && result !== null && (result as { valid?: unknown }).valid === true
  );
}
