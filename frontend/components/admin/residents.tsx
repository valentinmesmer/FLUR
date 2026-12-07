// SPDX-License-Identifier: MIT
"use client";

import { Pencil } from "lucide-react";
import { useLocale, useTranslations } from "next-intl";
import { type FormEvent, useId, useState } from "react";
import {
  Badge,
  Button,
  DataTable,
  type DataTableColumn,
  DatePicker,
  Dialog,
  FormField,
  Icon,
  IconButton,
  Input,
  PageHeader,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import {
  canMoveInAgain,
  canMoveOut,
  formatDay,
  occupiesOn,
  type ResidentView,
  residencyStatus,
} from "./domain";
import { InviteMemberDialog } from "./invite-member-dialog";
import {
  type MemberView,
  type ResidentPatch,
  useMembers,
  useMoveIn,
  useMoveInAgain,
  useMoveOut,
  usePatchResident,
  useResidents,
  useTenantView,
} from "./queries";
import { QueryView } from "./query-view";
import { useTodayInTenantZone } from "./use-today";

/** Residents with move-in, move-out and edits (`/t/[slug]/admin/residents`). */
export function ResidentsView() {
  const t = useTranslations("admin.residents");
  const residents = useResidents();
  const members = useMembers();
  const tenant = useTenantView();
  const [moveInOpen, setMoveInOpen] = useState(false);
  const memberRows = members.data ?? [];
  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("title")}
        description={t("description")}
        actions={
          <Button variant="primary" onClick={() => setMoveInOpen(true)}>
            {t("moveIn")}
          </Button>
        }
      />
      <QueryView query={residents}>
        {(rows) => (
          <>
            <ResidentTable residents={rows} members={memberRows} tenant={tenant.data} />
            {moveInOpen ? <MoveInDialog onClose={() => setMoveInOpen(false)} /> : null}
          </>
        )}
      </QueryView>
    </div>
  );
}

function ResidentTable({
  residents,
  members,
  tenant,
}: {
  residents: ResidentView[];
  members: MemberView[];
  tenant?: { id: string; name: string; timezone: string };
}) {
  const t = useTranslations("admin.residents");
  const locale = useLocale();
  const today = useTodayInTenantZone();
  const [editing, setEditing] = useState<ResidentView | null>(null);
  const [leaving, setLeaving] = useState<ResidentView | null>(null);
  const [returning, setReturning] = useState<ResidentView | null>(null);
  const [granting, setGranting] = useState<ResidentView | null>(null);

  const columns: DataTableColumn<ResidentView>[] = [
    {
      id: "name",
      header: t("columns.name"),
      cell: (row) => (
        <span className="flex flex-col">
          <span className="font-semibold">{row.display_name}</span>
          <span className="text-sm text-text-muted">
            {row.first_name} {row.last_name}
          </span>
        </span>
      ),
    },
    {
      id: "stays",
      header: t("columns.stays"),
      cell: (row) => (
        <span className="flex flex-col">
          {row.stays.map((stay) => (
            <span key={stay.entry_date}>
              {stay.exit_date
                ? t("stayRange", {
                    entry: formatDay(stay.entry_date, locale),
                    exit: formatDay(stay.exit_date, locale),
                  })
                : t("stayOpen", { entry: formatDay(stay.entry_date, locale) })}
            </span>
          ))}
        </span>
      ),
    },
    {
      id: "status",
      header: t("columns.status"),
      cell: (row) => <Badge tone="neutral">{t(residencyStatus(row, today))}</Badge>,
    },
    {
      id: "access",
      header: t("columns.access"),
      cell: (row) => {
        if (members.some((member) => member.resident_id === row.id)) {
          return <Badge tone="neutral">{t("hasAccess")}</Badge>;
        }
        return occupiesOn(row, today) ? (
          <Button variant="secondary" disabled={!tenant} onClick={() => setGranting(row)}>
            {t("grantAccess")}
          </Button>
        ) : (
          <span className="text-text-muted">{t("noAccess")}</span>
        );
      },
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
          {canMoveInAgain(row, today) ? (
            <Button variant="ghost" onClick={() => setReturning(row)}>
              {t("moveInAgain")}
            </Button>
          ) : null}
          {canMoveOut(row, today) ? (
            <Button variant="ghost" onClick={() => setLeaving(row)}>
              {t("moveOut")}
            </Button>
          ) : null}
        </div>
      ),
    },
  ];

  return (
    <>
      <DataTable
        label={t("tableLabel")}
        columns={columns}
        rows={residents}
        getRowId={(row) => row.id}
        emptyMessage={t("empty")}
        errorMessage=""
      />
      {editing ? (
        <EditResidentDialog key={editing.id} resident={editing} onClose={() => setEditing(null)} />
      ) : null}
      {granting && tenant ? (
        <InviteMemberDialog
          key={granting.id}
          open
          onOpenChange={(open) => {
            if (!open) setGranting(null);
          }}
          tenantId={tenant.id}
          timeZone={tenant.timezone}
          flatName={tenant.name}
          residentId={granting.id}
        />
      ) : null}
      {returning ? (
        <MoveInAgainDialog
          key={returning.id}
          resident={returning}
          today={today}
          onClose={() => setReturning(null)}
        />
      ) : null}
      {leaving ? (
        <MoveOutDialog
          key={leaving.id}
          resident={leaving}
          today={today}
          onClose={() => setLeaving(null)}
        />
      ) : null}
    </>
  );
}

function ErrorLine({ error }: { error: unknown }) {
  const message = useErrorMessage();
  if (!error) return null;
  return (
    <p role="alert" className="text-sm font-semibold text-danger">
      {message(error)}
    </p>
  );
}

function MoveInDialog({ onClose }: { onClose: () => void }) {
  const formId = useId();
  const t = useTranslations("admin.residents");
  const toast = useToast();
  const today = useTodayInTenantZone();
  const moveIn = useMoveIn();
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [nickname, setNickname] = useState("");
  const [birthDate, setBirthDate] = useState("");
  const [entryDate, setEntryDate] = useState(today);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    moveIn.mutate(
      {
        first_name: firstName.trim(),
        last_name: lastName.trim(),
        nickname: nickname.trim() || null,
        birth_date: birthDate || null,
        entry_date: entryDate,
      },
      {
        onSuccess: () => {
          toast.toast({ title: t("movedIn") });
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
      title={t("moveInTitle")}
      description={t("moveInDescription")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button type="submit" form={formId} variant="primary" disabled={moveIn.isPending}>
            {t("moveIn")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("firstName")} required>
          <Input value={firstName} onChange={(e) => setFirstName(e.target.value)} required />
        </FormField>
        <FormField label={t("lastName")} required>
          <Input value={lastName} onChange={(e) => setLastName(e.target.value)} required />
        </FormField>
        <FormField label={t("nickname")}>
          <Input value={nickname} onChange={(e) => setNickname(e.target.value)} />
        </FormField>
        <FormField label={t("birthDate")}>
          <DatePicker value={birthDate} onValueChange={setBirthDate} max={today} clearable />
        </FormField>
        <FormField label={t("entryDate")} required>
          <DatePicker value={entryDate} onValueChange={setEntryDate} />
        </FormField>
        <ErrorLine error={moveIn.error} />
      </form>
    </Dialog>
  );
}

function MoveInAgainDialog({
  resident,
  today,
  onClose,
}: {
  resident: ResidentView;
  today: string;
  onClose: () => void;
}) {
  const formId = useId();
  const t = useTranslations("admin.residents");
  const toast = useToast();
  const moveIn = useMoveInAgain();
  const [entryDate, setEntryDate] = useState(today);
  const lastExit = resident.stays[resident.stays.length - 1]?.exit_date ?? undefined;

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    moveIn.mutate(
      { residentId: resident.id, body: { entry_date: entryDate } },
      {
        onSuccess: () => {
          toast.toast({ title: t("movedInAgain") });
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
      title={t("moveInAgainTitle")}
      description={t("moveInAgainDescription", { name: resident.display_name })}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={moveIn.isPending || !entryDate}
          >
            {t("moveInAgain")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("entryDate")} required>
          <DatePicker value={entryDate} onValueChange={setEntryDate} min={lastExit} />
        </FormField>
        <ErrorLine error={moveIn.error} />
      </form>
    </Dialog>
  );
}

function EditResidentDialog({
  resident,
  onClose,
}: {
  resident: ResidentView;
  onClose: () => void;
}) {
  const formId = useId();
  const t = useTranslations("admin.residents");
  const toast = useToast();
  const patch = usePatchResident();
  const today = useTodayInTenantZone();
  const [firstName, setFirstName] = useState(resident.first_name);
  const [lastName, setLastName] = useState(resident.last_name);
  const [nickname, setNickname] = useState(resident.nickname ?? "");
  const [birthDate, setBirthDate] = useState(resident.birth_date ?? "");

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const body: ResidentPatch = {
      first_name: firstName.trim(),
      last_name: lastName.trim(),
      nickname: nickname.trim(),
      birth_date: birthDate || null,
    };
    patch.mutate(
      { residentId: resident.id, body },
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
      description={t("editDescription")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button type="submit" form={formId} variant="primary" disabled={patch.isPending}>
            {t("save")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("firstName")} required>
          <Input value={firstName} onChange={(e) => setFirstName(e.target.value)} required />
        </FormField>
        <FormField label={t("lastName")} required>
          <Input value={lastName} onChange={(e) => setLastName(e.target.value)} required />
        </FormField>
        <FormField label={t("nickname")}>
          <Input value={nickname} onChange={(e) => setNickname(e.target.value)} />
        </FormField>
        <FormField label={t("birthDate")}>
          <DatePicker value={birthDate} onValueChange={setBirthDate} max={today} clearable />
        </FormField>
        <ErrorLine error={patch.error} />
      </form>
    </Dialog>
  );
}

function MoveOutDialog({
  resident,
  today,
  onClose,
}: {
  resident: ResidentView;
  today: string;
  onClose: () => void;
}) {
  const formId = useId();
  const t = useTranslations("admin.residents");
  const toast = useToast();
  const moveOut = useMoveOut();
  const [exitDate, setExitDate] = useState(today);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    moveOut.mutate(
      { residentId: resident.id, body: { exit_date: exitDate } },
      {
        onSuccess: () => {
          toast.toast({ title: t("movedOut") });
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
      title={t("moveOutTitle")}
      description={t("moveOutDescription", { name: resident.display_name })}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={moveOut.isPending || !exitDate}
          >
            {t("moveOutConfirm")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("exitDate")} required>
          <DatePicker value={exitDate} onValueChange={setExitDate} />
        </FormField>
        <ErrorLine error={moveOut.error} />
      </form>
    </Dialog>
  );
}
