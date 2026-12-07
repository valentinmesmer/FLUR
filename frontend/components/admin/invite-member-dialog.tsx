// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { type FormEvent, type ReactNode, useId, useState } from "react";
import {
  Button,
  Dialog,
  ErrorState,
  FormField,
  Input,
  Select,
  SkeletonText,
  Textarea,
  useToast,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { copyText } from "./copy-link";
import { dateInZone, inviteLink, linkableResidents } from "./domain";
import { QrCode } from "./qr-code";
import { type CreatedInvitation, useCreateInvitation, useInvitees } from "./queries";
import { usePlatformFormat } from "./use-today";

type Role = "member" | "tenant_admin";

/** Select value of "this person is not a resident yet". */
const NEW_PERSON = "new";
/** Select value of "access without a resident"; only offered for the role `tenant_admin`. */
const NO_RESIDENT = "none";

interface Target {
  tenantId: string;
  /** The flat's time zone: decides who lives there today. */
  timeZone: string;
  /** Fixes the role; the role select is hidden. */
  fixedRole?: Role;
  /** Preselects a resident. */
  residentId?: string;
}

/**
 * The one way to give someone access: resident, e-mail address, role. Shows the link exactly
 * once, because the API returns the token only in the create response.
 */
export function InviteMemberDialog({
  open,
  onOpenChange,
  flatName,
  ...target
}: Target & {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  flatName?: string;
}) {
  const [created, setCreated] = useState<CreatedInvitation | null>(null);

  function close(next: boolean) {
    if (!next) setCreated(null);
    onOpenChange(next);
  }

  // Each step is its own dialog with its own footer, mounted only while open.
  if (!open) return null;
  return created ? (
    <InvitationLinkStep created={created} flatName={flatName} onDone={() => close(false)} />
  ) : (
    <CreateStep {...target} onCreated={setCreated} onCancel={() => close(false)} />
  );
}

function CreateStep({
  tenantId,
  timeZone,
  fixedRole,
  residentId: initialResidentId,
  onCreated,
  onCancel,
}: Target & {
  onCreated: (created: CreatedInvitation) => void;
  onCancel: () => void;
}) {
  const t = useTranslations("admin.invitations");
  const tMembers = useTranslations("admin.members");
  const message = useErrorMessage();
  const invitees = useInvitees(tenantId);
  const create = useCreateInvitation(tenantId);
  const [chosen, setChosen] = useState(initialResidentId ?? NEW_PERSON);
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [email, setEmail] = useState("");
  const [role, setRole] = useState<Role>(fixedRole ?? "member");
  const formId = useId();

  const frame = (body: ReactNode, footer?: ReactNode) => (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={t("title")}
      description={t("description")}
      footer={footer}
    >
      {body}
    </Dialog>
  );

  if (invitees.isPending) return frame(<SkeletonText lines={3} />);
  if (invitees.isError) {
    return frame(
      <ErrorState message={message(invitees.error)} onRetry={() => void invitees.refetch()} />,
    );
  }

  const residents = linkableResidents(
    invitees.data.residents,
    invitees.data.members,
    dateInZone(new Date(), timeZone),
  );
  const noResidentAllowed = role === "tenant_admin";
  const selected = chosen === NO_RESIDENT && !noResidentAllowed ? NEW_PERSON : chosen;
  const isNew = selected === NEW_PERSON;

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    create.mutate(
      {
        role,
        email: email.trim(),
        ...(selected === NO_RESIDENT
          ? { without_resident: true }
          : isNew
            ? { new_resident: { first_name: firstName.trim(), last_name: lastName.trim() } }
            : { resident_id: selected }),
      },
      { onSuccess: onCreated },
    );
  }

  return frame(
    <form id={formId} onSubmit={submit} className="flex flex-col gap-4">
      <FormField label={t("residentLabel")} required help={t("residentHelp")}>
        <Select
          value={selected}
          onValueChange={setChosen}
          options={[
            { value: NEW_PERSON, label: t("residentNew") },
            ...(noResidentAllowed ? [{ value: NO_RESIDENT, label: t("residentNone") }] : []),
            ...residents.map((resident) => ({ value: resident.id, label: resident.display_name })),
          ]}
        />
      </FormField>
      {isNew ? (
        <>
          <FormField label={t("firstNameLabel")} required>
            <Input value={firstName} onChange={(e) => setFirstName(e.target.value)} required />
          </FormField>
          <FormField label={t("lastNameLabel")} required>
            <Input value={lastName} onChange={(e) => setLastName(e.target.value)} required />
          </FormField>
        </>
      ) : null}
      <FormField label={t("emailLabel")} required help={t("emailHelp")}>
        <Input type="email" value={email} onChange={(e) => setEmail(e.target.value)} required />
      </FormField>
      {fixedRole ? null : (
        <FormField label={t("roleLabel")} required help={tMembers(`roleHelp.${role}`)}>
          <Select
            value={role}
            onValueChange={(value) => setRole(value as Role)}
            options={[
              { value: "member", label: tMembers("role.member") },
              { value: "tenant_admin", label: tMembers("role.tenant_admin") },
            ]}
          />
        </FormField>
      )}
      {create.isError ? (
        <p role="alert" className="text-sm font-semibold text-danger">
          {message(create.error)}
        </p>
      ) : null}
    </form>,
    <>
      <Button variant="secondary" onClick={onCancel}>
        {tMembers("cancel")}
      </Button>
      <Button type="submit" form={formId} variant="primary" disabled={create.isPending}>
        {t("create")}
      </Button>
    </>,
  );
}

/**
 * The one-time invitation: a ready-to-send message with the link, copy and share actions, and a
 * QR code for handing it over in person.
 */
function InvitationLinkStep({
  created,
  flatName,
  onDone,
}: {
  created: CreatedInvitation;
  flatName?: string;
  onDone: () => void;
}) {
  const t = useTranslations("admin.invitations");
  const toast = useToast();
  const format = usePlatformFormat();
  const link = inviteLink(window.location.origin, created.invite_path);
  const until = format.dateTime(created.invitation.expires_at);
  const text = flatName
    ? t("shareMessage", { flat: flatName, link, date: until })
    : t("shareMessageNoFlat", { link, date: until });
  const canShare = typeof navigator !== "undefined" && typeof navigator.share === "function";

  async function copy(value: string, done: string) {
    const copied = await copyText(value);
    toast.toast(copied ? { title: done } : { title: t("copyFailed"), tone: "danger" });
  }

  async function share() {
    try {
      await navigator.share({ text });
    } catch {
      // Dismissing the share sheet rejects; the copy buttons remain.
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onDone();
      }}
      title={t("linkTitle")}
      description={t("linkDescription")}
      footer={
        <Button variant="secondary" onClick={onDone}>
          {t("done")}
        </Button>
      }
    >
      <FormField label={t("messageLabel")} help={t("validUntil", { date: until })}>
        <Textarea
          readOnly
          rows={5}
          value={text}
          onFocus={(event) => event.currentTarget.select()}
        />
      </FormField>
      <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
        {canShare ? (
          <Button variant="primary" onClick={share}>
            {t("share")}
          </Button>
        ) : null}
        <Button
          variant={canShare ? "secondary" : "primary"}
          onClick={() => copy(text, t("messageCopied"))}
        >
          {t("copyMessage")}
        </Button>
        <Button variant="secondary" onClick={() => copy(link, t("copied"))}>
          {t("copy")}
        </Button>
      </div>
      <div className="flex flex-col items-center gap-2">
        <QrCode value={link} label={t("qrLabel")} />
        <p className="text-sm text-text-muted">{t("qrHint")}</p>
      </div>
      <p className="text-sm text-text-muted">{t("onceNote")}</p>
    </Dialog>
  );
}
