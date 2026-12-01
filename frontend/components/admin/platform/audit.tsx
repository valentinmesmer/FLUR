// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { useState } from "react";
import { PageHeader } from "@/components/ui";
import { AuditTable } from "../audit-table";
import { usePlatformAudit } from "../queries";
import { usePlatformFormat } from "../use-today";

/** Platform events, newest first (`/admin/audit`). */
export function PlatformAuditView() {
  const t = useTranslations("platform.audit");
  const [page, setPage] = useState(1);
  const query = usePlatformAudit(page);
  const format = usePlatformFormat();
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} description={t("description")} />
      <AuditTable query={query} page={page} onPageChange={setPage} format={format} />
    </div>
  );
}
