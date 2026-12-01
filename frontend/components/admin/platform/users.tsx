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
  FormField,
  Input,
  PageHeader,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { type AdminUserView, PAGE_SIZE, useAdminUsers, useUpdateUser } from "../queries";
import { tableState } from "../query-view";
import { usePlatformFormat } from "../use-today";

/** Accounts of the platform: search, disable and enable (`/admin/users`). */
export function PlatformUsersView() {
  const t = useTranslations("platform.users");
  const message = useErrorMessage();
  const format = usePlatformFormat();
  const toast = useToast();
  const [search, setSearch] = useState("");
  const [activeSearch, setActiveSearch] = useState("");
  const [page, setPage] = useState(1);
  const query = useAdminUsers(page, activeSearch);
  const update = useUpdateUser();
  const [disabling, setDisabling] = useState<AdminUserView | null>(null);

  const columns: DataTableColumn<AdminUserView>[] = [
    {
      id: "name",
      header: t("columns.name"),
      cell: (row) => <span className="min-w-0 break-all">{row.display_name ?? t("unnamed")}</span>,
    },
    {
      id: "email",
      header: t("columns.email"),
      cell: (row) => <span className="min-w-0 break-all">{row.email ?? "–"}</span>,
    },
    {
      id: "login",
      header: t("columns.lastLogin"),
      cell: (row) => (row.last_login_at ? format.dateTime(row.last_login_at) : t("neverLoggedIn")),
    },
    {
      id: "status",
      header: t("columns.status"),
      cell: (row) =>
        row.disabled_at ? (
          <Badge tone="danger">{t("disabled")}</Badge>
        ) : (
          <Badge tone="neutral">{t("active")}</Badge>
        ),
    },
    {
      id: "actions",
      actions: true,
      header: t("columns.actions"),
      align: "end",
      cell: (row) =>
        row.disabled_at ? (
          <Button
            variant="secondary"
            disabled={update.isPending}
            onClick={() =>
              update.mutate(
                { userId: row.id, disabled: false },
                {
                  onSuccess: () => toast.toast({ title: t("enabled") }),
                  onError: (error) => toast.toast({ title: message(error), tone: "danger" }),
                },
              )
            }
          >
            {t("enable")}
          </Button>
        ) : (
          <Button variant="ghost" onClick={() => setDisabling(row)}>
            {t("disable")}
          </Button>
        ),
    },
  ];

  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} description={t("description")} />
      <search>
        <form
          className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-end"
          onSubmit={(event) => {
            event.preventDefault();
            setPage(1);
            setActiveSearch(search);
          }}
        >
          <FormField label={t("searchLabel")}>
            <Input
              type="search"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
            />
          </FormField>
          <Button type="submit" variant="secondary">
            {t("search")}
          </Button>
        </form>
      </search>
      <DataTable
        label={t("tableLabel")}
        columns={columns}
        getRowId={(row) => row.id}
        emptyMessage={activeSearch ? t("emptySearch") : t("empty")}
        {...tableState(query, (data) => data.items, message)}
        pagination={
          query.data
            ? { page, pageSize: PAGE_SIZE, total: query.data.total, onPageChange: setPage }
            : undefined
        }
      />
      {disabling ? (
        <ConfirmDialog
          open
          onOpenChange={(open) => {
            if (!open) setDisabling(null);
          }}
          destructive
          title={t("disableTitle")}
          description={t("disableDescription")}
          objectName={disabling.display_name ?? disabling.email ?? disabling.id}
          confirmLabel={t("disableConfirm")}
          onConfirm={async () => {
            try {
              await update.mutateAsync({ userId: disabling.id, disabled: true });
              toast.toast({ title: t("disabledDone") });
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
