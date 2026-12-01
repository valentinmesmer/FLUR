// SPDX-License-Identifier: MIT
"use client";

import Link from "next/link";
import { useLocale, useTranslations } from "next-intl";
import { EmptyState, List, ListRow, PageHeader, Panel } from "@/components/ui";
import { useMe } from "@/lib/session/me";

/** `/me`: flats (memberships) and language. Rendered inside the shell, which loads `/me`. */
export function MeView() {
  const t = useTranslations("me");
  const locale = useLocale();
  const { data: me } = useMe();
  if (!me) return null;

  // The switcher appears once more than one UI language is shipped; until then only the language is shown.
  const language = new Intl.DisplayNames([locale], { type: "language" }).of(locale) ?? locale;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("title")}
        description={me.global_admin ? t("globalAdmin") : (me.user.email ?? undefined)}
      />
      <Panel title={t("tenants.title")} padding="none">
        {me.memberships.length === 0 ? (
          <div className="px-4 pb-3">
            <EmptyState message={t("tenants.empty")} />
          </div>
        ) : (
          <List>
            {me.memberships.map((membership) => (
              <ListRow
                key={membership.tenant_id}
                secondary={t(`tenants.role.${membership.role}`)}
                trailing={
                  <Link
                    href={`/t/${membership.slug}`}
                    aria-label={t("tenants.open", { name: membership.name })}
                    className="text-md text-accent underline"
                  >
                    {t("tenants.openShort")}
                  </Link>
                }
              >
                {membership.name}
              </ListRow>
            ))}
          </List>
        )}
      </Panel>
      <Panel title={t("language.title")}>
        <p className="text-md text-text">{language}</p>
      </Panel>
    </div>
  );
}
