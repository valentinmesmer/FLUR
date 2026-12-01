// SPDX-License-Identifier: MIT
"use client";

import { useLocale, useTranslations } from "next-intl";
import { type FormEvent, useState } from "react";
import { formatDay } from "@/components/admin/domain";
import { QueryView } from "@/components/admin/query-view";
import { useTodayInTenantZone } from "@/components/admin/use-today";
import { useCurrentTenant } from "@/components/shell/tenant-context";
import {
  Button,
  DatePicker,
  EmptyState,
  FormField,
  Input,
  PageHeader,
  Panel,
  StaleNotice,
  useToast,
} from "@/components/ui";
import { ViewEditor } from "@/components/view/ViewEditor";
import { errorMessageKey } from "@/lib/api/errors";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { useRealtime } from "@/lib/realtime";
import { type Me, useMe } from "@/lib/session/me";
import { fieldErrorCode, fieldErrorsOf, residentPatch } from "./domain";
import { type ResidentView, useResidents, useUpdateResident } from "./queries";

/**
 * `/t/[slug]/profile`: the caller's account, their resident data (nickname and birthday are
 * theirs to edit) and their personal view. A user without a linked resident sees a note instead.
 */
export function ProfileView() {
  const t = useTranslations("profile");
  const membership = useCurrentTenant();
  const tenantId = membership.tenant_id;
  useRealtime(tenantId);
  const me = useMe();
  const residents = useResidents(tenantId);
  const linkedId = membership.resident_id ?? null;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} description={membership.name} />
      {me.data ? <AccountPanel me={me.data} /> : null}
      {linkedId === null ? (
        <NoResident />
      ) : (
        <QueryView query={residents}>
          {(rows) => {
            const resident = rows.find((row) => row.id === linkedId);
            if (!resident) return <NoResident />;
            return (
              <>
                {residents.isError ? <StaleNotice /> : null}
                <ResidentPanel tenantId={tenantId} resident={resident} />
              </>
            );
          }}
        </QueryView>
      )}
      <Panel title={t("view.title")}>
        <p className="text-md text-text-muted">{t("view.description")}</p>
        <ViewEditor tenantId={tenantId} kind="personal" />
      </Panel>
    </div>
  );
}

function NoResident() {
  const t = useTranslations("profile");
  return (
    <Panel title={t("resident.title")}>
      <EmptyState message={t("noResident")} />
    </Panel>
  );
}

function AccountPanel({ me }: { me: Me }) {
  const t = useTranslations("profile.account");
  const rows = [
    { label: t("name"), value: me.user.display_name },
    { label: t("email"), value: me.user.email },
  ];
  return (
    <Panel title={t("title")}>
      <p className="text-md text-text-muted">{t("description")}</p>
      <dl className="flex flex-col gap-2 text-md">
        {rows.map((row) => (
          <div key={row.label} className="flex flex-wrap gap-x-3">
            <dt className="w-32 shrink-0 text-text-muted">{row.label}</dt>
            <dd className="min-w-0 break-all text-text">{row.value || t("notSet")}</dd>
          </div>
        ))}
      </dl>
    </Panel>
  );
}

function ResidentPanel({ tenantId, resident }: { tenantId: string; resident: ResidentView }) {
  const t = useTranslations("profile.resident");
  const errors = useTranslations("errors");
  const locale = useLocale();
  const message = useErrorMessage();
  const { toast } = useToast();
  const today = useTodayInTenantZone();
  const update = useUpdateResident(tenantId);
  const [nickname, setNickname] = useState(resident.nickname ?? "");
  const [birthDate, setBirthDate] = useState(resident.birth_date ?? "");
  const failure = update.error;
  const apiFieldErrors = fieldErrorsOf(failure).length > 0;
  const fieldError = (path: string) => {
    const code = fieldErrorCode(failure, path);
    return code ? errors(errorMessageKey(code, (key) => errors.has(key))) : undefined;
  };

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    update.mutate(
      { residentId: resident.id, body: residentPatch(nickname, birthDate) },
      { onSuccess: () => toast({ title: t("saved") }) },
    );
  }

  const readOnly = [
    { label: t("firstName"), value: resident.first_name },
    { label: t("lastName"), value: resident.last_name },
    { label: t("entry"), value: formatDay(resident.entry_date, locale) },
  ];

  return (
    <Panel title={t("title")}>
      <p className="text-md text-text-muted">{t("description")}</p>
      <dl className="flex flex-col gap-2 text-md">
        {readOnly.map((row) => (
          <div key={row.label} className="flex flex-wrap gap-x-3">
            <dt className="w-32 shrink-0 text-text-muted">{row.label}</dt>
            <dd className="text-text">{row.value}</dd>
          </div>
        ))}
      </dl>
      <form onSubmit={submit} noValidate className="flex max-w-detail flex-col gap-4">
        <FormField label={t("nickname")} help={t("nicknameHelp")} error={fieldError("nickname")}>
          <Input value={nickname} onChange={(event) => setNickname(event.target.value)} />
        </FormField>
        <FormField label={t("birthDate")} error={fieldError("birth_date")}>
          <DatePicker value={birthDate} onValueChange={setBirthDate} max={today} clearable />
        </FormField>
        {failure && !apiFieldErrors ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {message(failure)}
          </p>
        ) : null}
        <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          <Button type="submit" variant="primary" disabled={update.isPending}>
            {t("save")}
          </Button>
        </div>
      </form>
    </Panel>
  );
}
