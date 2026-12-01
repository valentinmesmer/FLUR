// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { type FormEvent, useState } from "react";
import { Button, FormField, Input, PageHeader, Panel, Select, useToast } from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { timeZoneOptions } from "./domain";
import { type TenantView, useTenantView, useUpdateTenant } from "./queries";
import { QueryView } from "./query-view";

/** Name, time zone and default language of the flat (`/t/[slug]/admin/general`). */
export function GeneralSettings() {
  const t = useTranslations("admin.general");
  const tenant = useTenantView();
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} description={t("description")} />
      <QueryView query={tenant}>{(view) => <GeneralForm tenant={view} />}</QueryView>
    </div>
  );
}

function GeneralForm({ tenant }: { tenant: TenantView }) {
  const t = useTranslations("admin.general");
  const message = useErrorMessage();
  const toast = useToast();
  const update = useUpdateTenant();
  const [name, setName] = useState(tenant.name);
  const [timezone, setTimezone] = useState(tenant.timezone);
  const [locale, setLocale] = useState(tenant.locale);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    update.mutate(
      { name: name.trim(), timezone, locale },
      { onSuccess: () => toast.toast({ title: t("saved") }) },
    );
  }

  return (
    <Panel title={t("panel")}>
      <form onSubmit={submit} className="flex flex-col gap-4">
        <FormField label={t("name")} required>
          <Input
            value={name}
            onChange={(event) => setName(event.target.value)}
            required
            maxLength={120}
            autoComplete="off"
          />
        </FormField>
        <FormField label={t("timezone")} required>
          <Select
            value={timezone}
            onValueChange={setTimezone}
            options={timeZoneOptions(tenant.timezone).map((zone) => ({ value: zone, label: zone }))}
          />
        </FormField>
        <FormField label={t("locale")} required>
          <Select
            value={locale}
            onValueChange={setLocale}
            options={[{ value: "de", label: t("locales.de") }]}
          />
        </FormField>
        {update.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {message(update.error)}
          </p>
        ) : null}
        <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          <Button type="submit" variant="primary" disabled={update.isPending || !name.trim()}>
            {t("save")}
          </Button>
        </div>
      </form>
    </Panel>
  );
}
