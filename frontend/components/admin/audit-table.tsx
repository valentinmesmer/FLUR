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
  const actorLabel = (role: string) => (t.has(`roles.${role}`) ? t(`roles.${role}`) : role);

  const columns: DataTableColumn<AuditEventView>[] = [
    { id: "time", header: t("columns.time"), cell: (row) => format.dateTime(row.created_at) },
    { id: "actor", header: t("columns.actor"), cell: (row) => actorLabel(row.actor_role) },
    { id: "action", header: t("columns.action"), cell: (row) => actionLabel(row.action) },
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
