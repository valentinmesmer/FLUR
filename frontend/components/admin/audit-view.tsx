// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { useState } from "react";
import { PageHeader } from "@/components/ui";
import { AuditTable } from "./audit-table";
import { useTenantAudit } from "./queries";
import { useTenantFormat } from "./use-today";

/** Tenant audit log, newest first (`/t/[slug]/admin/audit`). */
export function TenantAuditView() {
  const t = useTranslations("admin.audit");
  const [page, setPage] = useState(1);
  const query = useTenantAudit(page);
  const format = useTenantFormat();
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} description={t("description")} />
      <AuditTable query={query} page={page} onPageChange={setPage} format={format} />
    </div>
  );
}
