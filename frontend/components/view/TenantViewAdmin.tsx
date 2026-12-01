// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { useAdminTenant } from "@/components/config-editor/use-admin";
import { EmptyState, PageHeader } from "@/components/ui";
import { useRealtime } from "@/lib/realtime";
import { ViewEditor } from "./ViewEditor";

/** Admin -> View: the tenant view (what the kiosk and members without a personal view see). */
export function TenantViewAdmin() {
  const t = useTranslations("views");
  const forbidden = useTranslations("errors");
  const { tenantId, isAdmin } = useAdminTenant();
  useRealtime(tenantId);
  if (isAdmin === false) return <EmptyState message={forbidden("forbidden")} />;
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("tenant.title")} description={t("tenant.description")} />
      <ViewEditor tenantId={tenantId} kind="tenant" />
    </div>
  );
}
