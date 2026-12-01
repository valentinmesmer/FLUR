// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { EmptyState, PageHeader } from "@/components/ui";
import { useCurrentTenant } from "./tenant-context";

export function TenantHome() {
  const t = useTranslations("shell.tenantHome");
  const tenant = useCurrentTenant();
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={tenant.name} />
      <EmptyState message={t("placeholder")} />
    </div>
  );
}
