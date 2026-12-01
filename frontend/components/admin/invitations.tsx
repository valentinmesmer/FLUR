// SPDX-License-Identifier: MIT
"use client";

import { Ban } from "lucide-react";
import { useTranslations } from "next-intl";
import { useState } from "react";
import {
  Badge,
  ConfirmDialog,
  DataTable,
  type DataTableColumn,
  Icon,
  IconButton,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import {
  type InvitationView,
  PAGE_SIZE,
  type ResidentView,
  useInvitations,
  useRevokeInvitation,
} from "./queries";
import { tableState } from "./query-view";
import { useTenantFormat } from "./use-today";

const TONE = {
  active: "neutral",
  expired: "warning",
  revoked: "danger",
  used: "neutral",
} as const;

/** Invitations of the flat (active and past), paged, with revoke for active ones. */
export function InvitationList({ residents }: { residents: ResidentView[] }) {
  const t = useTranslations("admin.invitations");
  const tMembers = useTranslations("admin.members");
  const message = useErrorMessage();
  const format = useTenantFormat();
  const [page, setPage] = useState(1);
  const query = useInvitations(page);
  const [revoking, setRevoking] = useState<InvitationView | null>(null);

  const forName = (row: InvitationView) =>
    residents.find((resident) => resident.id === row.resident_id)?.display_name ?? row.email;

  const columns: DataTableColumn<InvitationView>[] = [
    { id: "for", header: t("list.for"), cell: forName },
    { id: "email", header: t("list.email"), cell: (row) => row.email },
    { id: "role", header: t("list.role"), cell: (row) => tMembers(`role.${row.role}`) },
    { id: "expires", header: t("list.expires"), cell: (row) => format.dateTime(row.expires_at) },
    {
      id: "status",
      header: t("list.status"),
      cell: (row) => <Badge tone={TONE[row.status]}>{t(`status.${row.status}`)}</Badge>,
    },
    {
      id: "actions",
      actions: true,
      header: t("list.actions"),
      align: "end",
      cell: (row) =>
        row.status === "active" ? (
          <IconButton label={t("revoke")} onClick={() => setRevoking(row)}>
            <Icon icon={Ban} />
          </IconButton>
        ) : null,
    },
  ];

  return (
    <section aria-labelledby="invitation-list-title" className="flex flex-col gap-3">
      <h2 id="invitation-list-title" className="text-lg font-semibold text-text">
        {t("list.title")}
      </h2>
      <p className="text-sm text-text-muted">{t("list.description")}</p>
      <DataTable
        label={t("list.tableLabel")}
        columns={columns}
        getRowId={(row) => row.id}
        emptyMessage={t("list.empty")}
        {...tableState(query, (data) => data.items, message)}
        pagination={
          query.data
            ? { page, pageSize: PAGE_SIZE, total: query.data.total, onPageChange: setPage }
            : undefined
        }
      />
      {revoking ? (
        <RevokeInvitationDialog
          invitation={revoking}
          forName={forName(revoking)}
          onClose={() => setRevoking(null)}
        />
      ) : null}
    </section>
  );
}

function RevokeInvitationDialog({
  invitation,
  forName,
  onClose,
}: {
  invitation: InvitationView;
  forName: string;
  onClose: () => void;
}) {
  const t = useTranslations("admin.invitations");
  const toast = useToast();
  const message = useErrorMessage();
  const revoke = useRevokeInvitation();
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      destructive
      title={t("revokeTitle")}
      description={t("revokeDescription")}
      objectName={t("revokeObject", { name: forName })}
      confirmLabel={t("revokeConfirm")}
      onConfirm={async () => {
        try {
          await revoke.mutateAsync(invitation.id);
          toast.toast({ title: t("revoked") });
        } catch (error) {
          toast.toast({ title: message(error), tone: "danger" });
          throw error;
        }
      }}
    />
  );
}
