// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { useCurrentTenant } from "@/components/shell/tenant-context";
import { EmptyState } from "@/components/ui";
import { canAdminister, useMe } from "@/lib/session/me";

/**
 * Pages of the flat administration; the sections are in the shell navigation (sidebar, chip strip
 * on the phone). Renders the pages only for flat admins and global admins; the API enforces the
 * same rule.
 */
export function TenantAdminLayout({ children }: { slug: string; children: ReactNode }) {
  const t = useTranslations("admin.layout");
  const membership = useCurrentTenant();
  const { data: me } = useMe();
  if (!me) return null;
  if (!canAdminister(me, membership)) {
    return <EmptyState message={t("forbidden")} />;
  }
  return <div className="flex min-w-0 flex-col gap-4">{children}</div>;
}
