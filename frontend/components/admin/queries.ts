// SPDX-License-Identifier: MIT
"use client";

import { type QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCurrentTenant } from "@/components/shell/tenant-context";
import { api, unwrap } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { STALE_TIME } from "@/lib/query";
import { ME_QUERY_KEY } from "@/lib/session/me";

export type TenantView = components["schemas"]["TenantView"];
export type TenantUpdate = components["schemas"]["TenantUpdate"];
export type MemberView = components["schemas"]["MemberView"];
export type MemberUpdate = components["schemas"]["MemberUpdate"];
export type InvitationCreate = components["schemas"]["InvitationCreate"];
export type CreatedInvitation = components["schemas"]["CreatedInvitation"];
export type ResidentView = components["schemas"]["ResidentView"];
export type MoveInInput = components["schemas"]["MoveInInput"];
export type MoveOutInput = components["schemas"]["MoveOutInput"];
export type StaysInput = components["schemas"]["StaysInput"];
export type MoveInAgainInput = components["schemas"]["MoveInAgainInput"];
export type ResidentPatch = components["schemas"]["ResidentPatch"];
export type AdminModuleTypeDto = components["schemas"]["AdminModuleTypeDto"];
export type InvitationView = components["schemas"]["InvitationView"];
export type DeviceView = components["schemas"]["DeviceView"];
export type DeviceCreate = components["schemas"]["DeviceCreate"];
export type CreatedDevice = components["schemas"]["CreatedDevice"];
export type PairingCode = components["schemas"]["PairingCode"];
export type AuditEventView = components["schemas"]["AuditEventView"];
export type TenantCreate = components["schemas"]["TenantCreate"];
export type AdminTenantUpdate = components["schemas"]["AdminTenantUpdate"];
export type AdminUserView = components["schemas"]["AdminUserView"];
export type SystemStatus = components["schemas"]["SystemStatus"];

/** Rows per page of every paged admin list (the API caps at 200). */
export const PAGE_SIZE = 25;

/**
 * Admin query keys: `[tenantId, "admin", area]`, so a flat switch never shows another flat's data
 * and one invalidation prefix covers an area.
 */
function adminKey(tenantId: string, area: string) {
  return [tenantId, "admin", area] as const;
}

/** Tenant id of the open flat, used by every tenant-scoped admin query. */
function useTenantId(): string {
  return useCurrentTenant().tenant_id;
}

/** Residency changes touch the resident list and the flat's member links. */
function invalidateResidency(queryClient: QueryClient, tenantId: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "residents") }),
    queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "members") }),
  ]);
}

export function useTenantView() {
  const tenantId = useTenantId();
  return useQuery({
    queryKey: adminKey(tenantId, "tenant"),
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}", { params: { path: { tenant_id: tenantId } } }),
      ),
    staleTime: STALE_TIME.config,
  });
}

export function useUpdateTenant() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: TenantUpdate) =>
      unwrap(
        await api.PATCH("/api/v1/tenants/{tenant_id}", {
          params: { path: { tenant_id: tenantId } },
          body,
        }),
      ),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "tenant") });
      // The flat's name and locale show up in the shell (membership list).
      await queryClient.invalidateQueries({ queryKey: ME_QUERY_KEY });
    },
  });
}

export function useMembers() {
  const tenantId = useTenantId();
  return useQuery({
    queryKey: adminKey(tenantId, "members"),
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/members", {
          params: { path: { tenant_id: tenantId } },
        }),
      ),
    staleTime: STALE_TIME.config,
  });
}

export function useUpdateMember() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ userId, body }: { userId: string; body: MemberUpdate }) =>
      unwrap(
        await api.PATCH("/api/v1/tenants/{tenant_id}/members/{user_id}", {
          params: { path: { tenant_id: tenantId, user_id: userId } },
          body,
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "members") }),
  });
}

export function useRemoveMember() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (userId: string) =>
      unwrap(
        await api.DELETE("/api/v1/tenants/{tenant_id}/members/{user_id}", {
          params: { path: { tenant_id: tenantId, user_id: userId } },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "members") }),
  });
}

/** Who can be invited into a flat; takes the id because platform views have no current flat. */
export function useInvitees(tenantId: string) {
  return useQuery({
    queryKey: adminKey(tenantId, "invitees"),
    queryFn: async () => {
      const path = { tenant_id: tenantId };
      const [residents, members] = await Promise.all([
        api.GET("/api/v1/tenants/{tenant_id}/residents", { params: { path } }),
        api.GET("/api/v1/tenants/{tenant_id}/members", { params: { path } }),
      ]);
      return { residents: unwrap(residents), members: unwrap(members) };
    },
    // Who is free changes with every invitation and move-in: always ask again.
    staleTime: 0,
    gcTime: 0,
  });
}

export function useCreateInvitation(tenantId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: InvitationCreate): Promise<CreatedInvitation> =>
      unwrap(
        await api.POST("/api/v1/tenants/{tenant_id}/invitations", {
          params: { path: { tenant_id: tenantId } },
          body,
        }),
      ),
    // An invitation for a new person also moves them in.
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "invitations") }),
        invalidateResidency(queryClient, tenantId),
      ]),
  });
}

export function useInvitations(page: number) {
  const tenantId = useTenantId();
  return useQuery({
    queryKey: [...adminKey(tenantId, "invitations"), page],
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/invitations", {
          params: { path: { tenant_id: tenantId }, query: { page, page_size: PAGE_SIZE } },
        }),
      ),
    staleTime: STALE_TIME.config,
  });
}

export function useRevokeInvitation() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (invitationId: string) =>
      unwrap(
        await api.DELETE("/api/v1/tenants/{tenant_id}/invitations/{id}", {
          params: { path: { tenant_id: tenantId, id: invitationId } },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "invitations") }),
  });
}

export function useTenantAudit(page: number) {
  const tenantId = useTenantId();
  return useQuery({
    queryKey: [...adminKey(tenantId, "audit"), page],
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/audit", {
          params: { path: { tenant_id: tenantId }, query: { page, page_size: PAGE_SIZE } },
        }),
      ),
    staleTime: STALE_TIME.live,
  });
}

export function useKioskDevices() {
  const tenantId = useTenantId();
  return useQuery({
    queryKey: adminKey(tenantId, "kiosks"),
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/kiosk-devices", {
          params: { path: { tenant_id: tenantId } },
        }),
      ),
    staleTime: STALE_TIME.live,
  });
}

export function useCreateKioskDevice() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: DeviceCreate): Promise<CreatedDevice> =>
      unwrap(
        await api.POST("/api/v1/tenants/{tenant_id}/kiosk-devices", {
          params: { path: { tenant_id: tenantId } },
          body,
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "kiosks") }),
  });
}

export function useNewPairingCode() {
  const tenantId = useTenantId();
  return useMutation({
    mutationFn: async (deviceId: string): Promise<PairingCode> =>
      unwrap(
        await api.POST("/api/v1/tenants/{tenant_id}/kiosk-devices/{id}/pairing-code", {
          params: { path: { tenant_id: tenantId, id: deviceId } },
        }),
      ),
  });
}

export function useRevokeKioskDevice() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (deviceId: string) =>
      unwrap(
        await api.DELETE("/api/v1/tenants/{tenant_id}/kiosk-devices/{id}", {
          params: { path: { tenant_id: tenantId, id: deviceId } },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: adminKey(tenantId, "kiosks") }),
  });
}

export function useResidents() {
  const tenantId = useTenantId();
  return useQuery({
    queryKey: adminKey(tenantId, "residents"),
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/tenants/{tenant_id}/residents", {
          params: { path: { tenant_id: tenantId } },
        }),
      ),
    staleTime: STALE_TIME.config,
  });
}

export function useMoveIn() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: MoveInInput) =>
      unwrap(
        await api.POST("/api/v1/tenants/{tenant_id}/residents/move-in", {
          params: { path: { tenant_id: tenantId } },
          body,
        }),
      ),
    onSuccess: () => invalidateResidency(queryClient, tenantId),
  });
}

export function useMoveInAgain() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ residentId, body }: { residentId: string; body: MoveInAgainInput }) =>
      unwrap(
        await api.POST("/api/v1/tenants/{tenant_id}/residents/{id}/move-in", {
          params: { path: { tenant_id: tenantId, id: residentId } },
          body,
        }),
      ),
    onSuccess: () => invalidateResidency(queryClient, tenantId),
  });
}

export function useMoveOut() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ residentId, body }: { residentId: string; body: MoveOutInput }) =>
      unwrap(
        await api.POST("/api/v1/tenants/{tenant_id}/residents/{id}/move-out", {
          params: { path: { tenant_id: tenantId, id: residentId } },
          body,
        }),
      ),
    onSuccess: () => invalidateResidency(queryClient, tenantId),
  });
}

export function useUpdateStays() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ residentId, body }: { residentId: string; body: StaysInput }) =>
      unwrap(
        await api.PUT("/api/v1/tenants/{tenant_id}/residents/{id}/stays", {
          params: { path: { tenant_id: tenantId, id: residentId } },
          body,
        }),
      ),
    onSuccess: () => invalidateResidency(queryClient, tenantId),
  });
}

export function usePatchResident() {
  const tenantId = useTenantId();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ residentId, body }: { residentId: string; body: ResidentPatch }) =>
      unwrap(
        await api.PATCH("/api/v1/tenants/{tenant_id}/residents/{id}", {
          params: { path: { tenant_id: tenantId, id: residentId } },
          body,
        }),
      ),
    onSuccess: () => invalidateResidency(queryClient, tenantId),
  });
}

/** Platform: module types (global admins). Not tenant-scoped. */
export const PLATFORM_MODULE_TYPES_KEY = ["platform", "module-types"] as const;

export function useAdminModuleTypes() {
  return useQuery({
    queryKey: PLATFORM_MODULE_TYPES_KEY,
    queryFn: async () => unwrap(await api.GET("/api/v1/admin/module-types")),
    staleTime: STALE_TIME.config,
  });
}

export function usePatchModuleType() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ moduleType, enabled }: { moduleType: string; enabled: boolean }) =>
      unwrap(
        await api.PATCH("/api/v1/admin/module-types/{module_type}", {
          params: { path: { module_type: moduleType } },
          body: { enabled },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: PLATFORM_MODULE_TYPES_KEY }),
  });
}

export const PLATFORM_KEY = ["platform"] as const;

export function useAdminTenants(page: number) {
  return useQuery({
    queryKey: [...PLATFORM_KEY, "tenants", page],
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/admin/tenants", {
          params: { query: { page, page_size: PAGE_SIZE } },
        }),
      ),
    staleTime: STALE_TIME.config,
  });
}

export function useCreateTenant() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: TenantCreate): Promise<TenantView> =>
      unwrap(await api.POST("/api/v1/admin/tenants", { body })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [...PLATFORM_KEY, "tenants"] }),
  });
}

export function useUpdateAdminTenant() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ tenantId, body }: { tenantId: string; body: AdminTenantUpdate }) =>
      unwrap(
        await api.PATCH("/api/v1/admin/tenants/{id}", {
          params: { path: { id: tenantId } },
          body,
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [...PLATFORM_KEY, "tenants"] }),
  });
}

export function useAdminUsers(page: number, q: string) {
  return useQuery({
    queryKey: [...PLATFORM_KEY, "users", page, q],
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/admin/users", {
          params: { query: { page, page_size: PAGE_SIZE, q: q.trim() || undefined } },
        }),
      ),
    staleTime: STALE_TIME.live,
  });
}

export function useUpdateUser() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ userId, disabled }: { userId: string; disabled: boolean }) =>
      unwrap(
        await api.PATCH("/api/v1/admin/users/{id}", {
          params: { path: { id: userId } },
          body: { disabled },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [...PLATFORM_KEY, "users"] }),
  });
}

export function usePlatformAudit(page: number) {
  return useQuery({
    queryKey: [...PLATFORM_KEY, "audit", page],
    queryFn: async () =>
      unwrap(
        await api.GET("/api/v1/admin/audit", { params: { query: { page, page_size: PAGE_SIZE } } }),
      ),
    staleTime: STALE_TIME.live,
  });
}

export function useSystemStatus() {
  return useQuery({
    queryKey: [...PLATFORM_KEY, "system"],
    queryFn: async () => unwrap(await api.GET("/api/v1/admin/system")),
    staleTime: STALE_TIME.live,
  });
}
