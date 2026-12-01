// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { useState } from "react";
import {
  Badge,
  Button,
  ConfirmDialog,
  DataTable,
  type DataTableColumn,
  PageHeader,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { type AdminModuleTypeDto, useAdminModuleTypes, usePatchModuleType } from "../queries";
import { QueryView } from "../query-view";

/** Platform-wide module types: enable and disable (`/admin/module-types`). */
export function ModuleTypesView() {
  const t = useTranslations("platform.modules");
  const types = useAdminModuleTypes();
  const [disabling, setDisabling] = useState<AdminModuleTypeDto | null>(null);
  const patch = usePatchModuleType();
  const toast = useToast();
  const message = useErrorMessage();

  const columns: DataTableColumn<AdminModuleTypeDto>[] = [
    {
      id: "type",
      header: t("columns.type"),
      cell: (row) => <span className="font-semibold">{row.module_type}</span>,
    },
    {
      id: "state",
      header: t("columns.state"),
      cell: (row) => {
        if (!row.compiled_in) return <Badge tone="warning">{t("notCompiled")}</Badge>;
        return row.enabled ? (
          <Badge tone="neutral">{t("enabled")}</Badge>
        ) : (
          <Badge tone="danger">{t("disabled")}</Badge>
        );
      },
    },
    {
      id: "version",
      header: t("columns.version"),
      cell: (row) =>
        row.config_version === null || row.config_version === undefined ? "–" : row.config_version,
    },
    {
      id: "actions",
      actions: true,
      header: t("columns.actions"),
      align: "end",
      cell: (row) =>
        row.compiled_in ? (
          <Button
            variant="secondary"
            disabled={patch.isPending}
            onClick={() => {
              if (row.enabled) setDisabling(row);
              else
                patch.mutate(
                  { moduleType: row.module_type, enabled: true },
                  { onSuccess: () => toast.toast({ title: t("updated") }) },
                );
            }}
          >
            {row.enabled ? t("disable") : t("enable")}
          </Button>
        ) : null,
    },
  ];

  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} description={t("description")} />
      <QueryView query={types}>
        {(rows) => (
          <DataTable
            label={t("tableLabel")}
            columns={columns}
            rows={rows}
            getRowId={(row) => row.module_type}
            emptyMessage={t("empty")}
            errorMessage=""
          />
        )}
      </QueryView>
      {disabling ? (
        <ConfirmDialog
          open
          onOpenChange={(open) => {
            if (!open) setDisabling(null);
          }}
          destructive
          title={t("disableTitle")}
          description={t("disableDescription")}
          objectName={disabling.module_type}
          confirmLabel={t("disableConfirm")}
          onConfirm={async () => {
            try {
              await patch.mutateAsync({ moduleType: disabling.module_type, enabled: false });
              toast.toast({ title: t("updated") });
            } catch (error) {
              toast.toast({ title: message(error), tone: "danger" });
              throw error;
            }
          }}
        />
      ) : null}
    </div>
  );
}
