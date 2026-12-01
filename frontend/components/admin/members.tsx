// SPDX-License-Identifier: MIT
"use client";

import { Pencil, Trash2 } from "lucide-react";
import { useTranslations } from "next-intl";
import { type FormEvent, useId, useState } from "react";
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
  PageHeader,
  Select,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { useFormat } from "@/lib/format";
import { displayNameOf, linkableResidents } from "./domain";
import { InvitationList } from "./invitations";
import { InviteMemberDialog } from "./invite-member-dialog";
import {
  type MemberView,
  type ResidentView,
  useMembers,
  useRemoveMember,
  useResidents,
  useTenantView,
  useUpdateMember,
} from "./queries";
import { QueryView } from "./query-view";
import { useTodayInTenantZone } from "./use-today";

/** Members of the flat with role and resident link (`/t/[slug]/admin/members`). */
export function MembersView() {
  const t = useTranslations("admin.members");
  const members = useMembers();
  const residents = useResidents();
  const tenant = useTenantView();
  const [inviteOpen, setInviteOpen] = useState(false);
  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("title")}
        description={t("description")}
        actions={
          <Button variant="primary" disabled={!tenant.data} onClick={() => setInviteOpen(true)}>
            {t("invite")}
          </Button>
        }
      />
      <QueryView query={members}>
        {(rows) => <MemberTable members={rows} residents={residents.data ?? []} />}
      </QueryView>
      <InvitationList residents={residents.data ?? []} />
      {tenant.data ? (
        <InviteMemberDialog
          open={inviteOpen}
          onOpenChange={setInviteOpen}
          tenantId={tenant.data.id}
          timeZone={tenant.data.timezone}
          flatName={tenant.data.name}
        />
      ) : null}
    </div>
  );
}

function MemberTable({ members, residents }: { members: MemberView[]; residents: ResidentView[] }) {
  const t = useTranslations("admin.members");
  const format = useFormat();
  const today = useTodayInTenantZone();
  const [editing, setEditing] = useState<MemberView | null>(null);
  const [removing, setRemoving] = useState<MemberView | null>(null);
  const residentName = (id: string | null | undefined) => {
    if (!id) return t("noResident");
    return residents.find((resident) => resident.id === id)?.display_name ?? t("noResident");
  };

  const columns: DataTableColumn<MemberView>[] = [
    { id: "name", header: t("columns.name"), cell: (row) => displayNameOf(row) },
    {
      id: "role",
      header: t("columns.role"),
      cell: (row) => (
        <Badge tone={row.role === "tenant_admin" ? "warning" : "neutral"}>
          {t(`role.${row.role}`)}
        </Badge>
      ),
    },
    { id: "resident", header: t("columns.resident"), cell: (row) => residentName(row.resident_id) },
    {
      id: "joined",
      header: t("columns.joined"),
      cell: (row) => format.date(row.joined_at, { dateStyle: "medium" }),
    },
    {
      id: "actions",
      actions: true,
      header: t("columns.actions"),
      align: "end",
      cell: (row) => (
        <div className="flex justify-end gap-1">
          <IconButton label={t("edit")} onClick={() => setEditing(row)}>
            <Icon icon={Pencil} />
          </IconButton>
          <IconButton label={t("remove")} onClick={() => setRemoving(row)}>
            <Icon icon={Trash2} />
          </IconButton>
        </div>
      ),
    },
  ];

  return (
    <>
      <DataTable
        label={t("tableLabel")}
        columns={columns}
        rows={members}
        getRowId={(row) => row.user_id}
        emptyMessage={t("empty")}
        errorMessage=""
      />
      {editing ? (
        <EditMemberDialog
          key={editing.user_id}
          member={editing}
          residents={linkableResidents(residents, members, today, editing.resident_id)}
          onClose={() => setEditing(null)}
        />
      ) : null}
      {removing ? <RemoveMemberDialog member={removing} onClose={() => setRemoving(null)} /> : null}
    </>
  );
}

function EditMemberDialog({
  member,
  residents,
  onClose,
}: {
  member: MemberView;
  residents: ResidentView[];
  onClose: () => void;
}) {
  const formId = useId();
  const t = useTranslations("admin.members");
  const message = useErrorMessage();
  const toast = useToast();
  const update = useUpdateMember();
  const [role, setRole] = useState<MemberView["role"]>(member.role);
  const [residentId, setResidentId] = useState(member.resident_id ?? "");

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // Only changed fields are sent: an absent `resident_id` keeps the link (MemberUpdate).
    const body = {
      ...(role !== member.role ? { role } : {}),
      ...(residentId !== (member.resident_id ?? "") ? { resident_id: residentId } : {}),
    };
    update.mutate(
      { userId: member.user_id, body },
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
      description={`${displayNameOf(member)}. ${t("editDescription")}`}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button type="submit" form={formId} variant="primary" disabled={update.isPending}>
            {t("save")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("roleLabel")} required>
          <Select
            value={role}
            onValueChange={(value) => setRole(value as MemberView["role"])}
            options={[
              { value: "member", label: t("role.member") },
              { value: "tenant_admin", label: t("role.tenant_admin") },
            ]}
          />
        </FormField>
        <FormField label={t("residentLabel")} help={t("residentHelp")}>
          <Select
            value={residentId}
            onValueChange={setResidentId}
            placeholder={t("residentPlaceholder")}
            options={residents.map((resident) => ({
              value: resident.id,
              label: resident.display_name,
            }))}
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

function RemoveMemberDialog({ member, onClose }: { member: MemberView; onClose: () => void }) {
  const t = useTranslations("admin.members");
  const toast = useToast();
  const remove = useRemoveMember();
  const message = useErrorMessage();
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      destructive
      title={t("removeTitle")}
      description={t("removeDescription")}
      objectName={displayNameOf(member)}
      confirmLabel={t("removeConfirm")}
      onConfirm={async () => {
        try {
          await remove.mutateAsync(member.user_id);
          toast.toast({ title: t("removed") });
        } catch (error) {
          toast.toast({ title: message(error), tone: "danger" });
          throw error;
        }
      }}
    />
  );
}
