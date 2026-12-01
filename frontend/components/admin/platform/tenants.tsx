// SPDX-License-Identifier: MIT
"use client";

import { Archive, ArchiveRestore, Pencil, UserPlus } from "lucide-react";
import { useTranslations } from "next-intl";
import { type FormEvent, useId, useState } from "react";
import { InviteMemberDialog } from "@/components/admin/invite-member-dialog";
import {
  Badge,
  Button,
  ConfirmDialog,
  DataTable,
  type DataTableColumn,
  Dialog,
  FormField,
  Icon,
  IconButton,
  Input,
  PageHeader,
  Select,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { slugify, timeZoneOptions } from "../domain";
import {
  type AdminTenantUpdate,
  PAGE_SIZE,
  type TenantView,
  useAdminTenants,
  useCreateTenant,
  useUpdateAdminTenant,
} from "../queries";
import { tableState } from "../query-view";
import { usePlatformFormat } from "../use-today";

/** Flats of the platform: create (then invite its admin), edit, archive and restore. */
export function PlatformTenantsView() {
  const t = useTranslations("platform.tenants");
  const message = useErrorMessage();
  const format = usePlatformFormat();
  const [page, setPage] = useState(1);
  const query = useAdminTenants(page);
  const update = useUpdateAdminTenant();
  const toast = useToast();
  const [inviting, setInviting] = useState<TenantView | null>(null);
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<TenantView | null>(null);
  const [archiving, setArchiving] = useState<TenantView | null>(null);

  const columns: DataTableColumn<TenantView>[] = [
    {
      id: "name",
      header: t("columns.name"),
      cell: (row) => <span className="font-semibold">{row.name}</span>,
    },
    { id: "slug", header: t("columns.slug"), cell: (row) => row.slug },
    { id: "timezone", header: t("columns.timezone"), cell: (row) => row.timezone },
    {
      id: "status",
      header: t("columns.status"),
      cell: (row) =>
        row.archived_at ? (
          <Badge tone="warning">{t("archived")}</Badge>
        ) : (
          <Badge tone="neutral">{t("active")}</Badge>
        ),
    },
    { id: "created", header: t("columns.created"), cell: (row) => format.date(row.created_at) },
    {
      id: "actions",
      actions: true,
      header: t("columns.actions"),
      align: "end",
      cell: (row) => (
        <div className="flex justify-end gap-1">
          {row.archived_at ? null : (
            <IconButton label={t("inviteAdmin")} onClick={() => setInviting(row)}>
              <Icon icon={UserPlus} />
            </IconButton>
          )}
          <IconButton label={t("edit")} onClick={() => setEditing(row)}>
            <Icon icon={Pencil} />
          </IconButton>
          {row.archived_at ? (
            <IconButton
              label={t("restore")}
              onClick={() =>
                update.mutate(
                  { tenantId: row.id, body: { archived: false } },
                  {
                    onSuccess: () => toast.toast({ title: t("restored") }),
                    onError: (error) => toast.toast({ title: message(error), tone: "danger" }),
                  },
                )
              }
            >
              <Icon icon={ArchiveRestore} />
            </IconButton>
          ) : (
            <IconButton label={t("archive")} onClick={() => setArchiving(row)}>
              <Icon icon={Archive} />
            </IconButton>
          )}
        </div>
      ),
    },
  ];

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("title")}
        description={t("description")}
        actions={
          <Button variant="primary" onClick={() => setCreating(true)}>
            {t("add")}
          </Button>
        }
      />
      <DataTable
        label={t("tableLabel")}
        columns={columns}
        getRowId={(row) => row.id}
        emptyMessage={t("empty")}
        {...tableState(query, (data) => data.items, message)}
        pagination={
          query.data
            ? { page, pageSize: PAGE_SIZE, total: query.data.total, onPageChange: setPage }
            : undefined
        }
      />
      {creating ? (
        <CreateTenantDialog
          onClose={() => setCreating(false)}
          onCreated={(result) => {
            setCreating(false);
            setInviting(result);
          }}
        />
      ) : null}
      {inviting ? (
        <InviteMemberDialog
          key={inviting.id}
          open
          onOpenChange={(open) => {
            if (!open) setInviting(null);
          }}
          tenantId={inviting.id}
          timeZone={inviting.timezone}
          flatName={inviting.name}
          fixedRole="tenant_admin"
        />
      ) : null}
      {editing ? (
        <EditTenantDialog key={editing.id} tenant={editing} onClose={() => setEditing(null)} />
      ) : null}
      {archiving ? (
        <ArchiveTenantDialog tenant={archiving} onClose={() => setArchiving(null)} />
      ) : null}
    </div>
  );
}

function CreateTenantDialog({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (created: TenantView) => void;
}) {
  const formId = useId();
  const t = useTranslations("platform.tenants");
  const message = useErrorMessage();
  const create = useCreateTenant();
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [timezone, setTimezone] = useState("Europe/Berlin");
  const addressSlug = slugify(address);
  const addressInvalid = address.trim() !== "" && addressSlug.length < 3;

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // One address may hold several flats, so the URL key gets a random suffix; the unique
    // constraint on `tenant.slug` still guards the rare collision.
    const suffix = Math.random().toString(36).slice(2, 8).padEnd(6, "0");
    const slug = `${addressSlug.slice(0, 33).replace(/-+$/, "")}-${suffix}`;
    create.mutate({ name: name.trim(), slug, timezone, locale: "de" }, { onSuccess: onCreated });
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("addTitle")}
      description={t("addDescription")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={create.isPending || !name.trim() || addressSlug.length < 3}
          >
            {t("create")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("nameLabel")} required>
          <Input value={name} onChange={(e) => setName(e.target.value)} required maxLength={120} />
        </FormField>
        <FormField
          label={t("addressLabel")}
          required
          help={t("addressHelp")}
          error={addressInvalid ? t("addressInvalid") : undefined}
        >
          <Input
            value={address}
            onChange={(e) => setAddress(e.target.value)}
            required
            maxLength={120}
          />
        </FormField>
        <FormField label={t("timezoneLabel")} required>
          <Select
            value={timezone}
            onValueChange={setTimezone}
            options={timeZoneOptions().map((zone) => ({ value: zone, label: zone }))}
          />
        </FormField>
        {create.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {message(create.error)}
          </p>
        ) : null}
      </form>
    </Dialog>
  );
}

function EditTenantDialog({ tenant, onClose }: { tenant: TenantView; onClose: () => void }) {
  const formId = useId();
  const t = useTranslations("platform.tenants");
  const message = useErrorMessage();
  const toast = useToast();
  const update = useUpdateAdminTenant();
  const [name, setName] = useState(tenant.name);
  const [timezone, setTimezone] = useState(tenant.timezone);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const body: AdminTenantUpdate = { name: name.trim(), timezone };
    update.mutate(
      { tenantId: tenant.id, body },
      {
        onSuccess: () => {
          toast.toast({ title: t("updated") });
          onClose();
        },
      },
    );
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("editTitle")}
      description={tenant.slug}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={update.isPending || !name.trim()}
          >
            {t("save")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("nameLabel")} required>
          <Input value={name} onChange={(e) => setName(e.target.value)} required maxLength={120} />
        </FormField>
        <FormField label={t("timezoneLabel")} required>
          <Select
            value={timezone}
            onValueChange={setTimezone}
            options={timeZoneOptions(tenant.timezone).map((zone) => ({ value: zone, label: zone }))}
          />
        </FormField>
        {update.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {message(update.error)}
          </p>
        ) : null}
      </form>
    </Dialog>
  );
}

function ArchiveTenantDialog({ tenant, onClose }: { tenant: TenantView; onClose: () => void }) {
  const t = useTranslations("platform.tenants");
  const message = useErrorMessage();
  const toast = useToast();
  const update = useUpdateAdminTenant();
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      destructive
      title={t("archiveTitle")}
      description={t("archiveDescription")}
      objectName={tenant.name}
      confirmLabel={t("archiveConfirm")}
      onConfirm={async () => {
        try {
          await update.mutateAsync({ tenantId: tenant.id, body: { archived: true } });
          toast.toast({ title: t("archived") });
        } catch (error) {
          toast.toast({ title: message(error), tone: "danger" });
          throw error;
        }
      }}
    />
  );
}
