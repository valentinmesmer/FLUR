// SPDX-License-Identifier: MIT
"use client";

import type { UseQueryResult } from "@tanstack/react-query";
import { useTranslations } from "next-intl";
import { DataTable, type DataTableColumn } from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { auditCatalogKey } from "./domain";
import { type AuditEventView, PAGE_SIZE } from "./queries";
import { tableState } from "./query-view";
import type { useTenantFormat } from "./use-today";

/**
 * One page of audit events (tenant or platform). The caller passes the formatter: a flat's
 * formatter in tenant views, the platform formatter in platform views. Values are never in the log (rule A3).
 */
export function AuditTable({
  query,
  page,
  onPageChange,
  format,
}: {
  query: UseQueryResult<{ items: AuditEventView[]; total: number }, unknown>;
  page: number;
  onPageChange: (page: number) => void;
  format: ReturnType<typeof useTenantFormat>;
}) {
  const t = useTranslations("admin.audit");
  const message = useErrorMessage();

  const actionLabel = (action: string) => {
    const key = `actions.${auditCatalogKey(action)}`;
    return t.has(key) ? t(key) : action;
  };
  const roleLabel = (role: string) => (t.has(`roles.${role}`) ? t(`roles.${role}`) : role);

  // Name first, role below; without a name the role stands alone.
  const twoLines = (main: string, detail: string | null) => (
    <div className="flex flex-col">
      <span>{main}</span>
      {detail ? <span className="text-sm text-text-muted">{detail}</span> : null}
    </div>
  );

  const columns: DataTableColumn<AuditEventView>[] = [
    { id: "time", header: t("columns.time"), cell: (row) => format.dateTime(row.created_at) },
    {
      id: "actor",
      header: t("columns.actor"),
      cell: (row) =>
        row.actor_name
          ? twoLines(row.actor_name, roleLabel(row.actor_role))
          : roleLabel(row.actor_role),
    },
    {
      id: "action",
      header: t("columns.action"),
      cell: (row) =>
        twoLines(
          actionLabel(row.action),
          row.subject_name ? t("subject", { name: row.subject_name }) : null,
        ),
    },
  ];

  return (
    <DataTable
      label={t("tableLabel")}
      columns={columns}
      getRowId={(row) => String(row.id)}
      emptyMessage={t("empty")}
      {...tableState(query, (data) => data.items, message)}
      pagination={
        query.data
          ? { page, pageSize: PAGE_SIZE, total: query.data.total, onPageChange }
          : undefined
      }
    />
  );
}
