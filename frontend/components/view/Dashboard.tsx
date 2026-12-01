// SPDX-License-Identifier: MIT
"use client";

import Link from "next/link";
import { useFormatter, useNow, useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { InstallHint } from "@/components/shell/install-hint";
import { useCurrentTenant } from "@/components/shell/tenant-context";
import { buttonVariants, EmptyState, ErrorState, PageHeader, StaleNotice } from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { useRealtime } from "@/lib/realtime";
import { canAdminister, useMe } from "@/lib/session/me";
import { HomeScreen, HomeSkeleton } from "./HomeScreen";
import { useInstances, useTenantInfo, useView } from "./queries";

/**
 * `/t/[slug]`: the caller's view (personal, else the tenant view) rendered as widgets. Data comes
 * from `/views/me` and `/instances`; the realtime stream keeps it current.
 */
export function Dashboard() {
  const t = useTranslations("dashboard");
  const membership = useCurrentTenant();
  const tenantId = membership.tenant_id;
  const me = useMe();
  const message = useErrorMessage();
  const format = useFormatter();
  const now = useNow({ updateInterval: 60_000 });
  useRealtime(tenantId);

  const view = useView(tenantId, "me");
  const instances = useInstances(tenantId);
  const info = useTenantInfo(tenantId);
  const queries = [view, instances, info];
  const failed = queries.find((query) => query.isError && !query.data);
  const stale = queries.some((query) => query.isRefetchError);

  let body: ReactNode;
  if (failed) {
    body = (
      <ErrorState
        message={message(failed.error)}
        onRetry={() => {
          for (const query of queries) if (query.isError) void query.refetch();
        }}
      />
    );
  } else if (!view.data || !instances.data || !info.data) {
    body = <HomeSkeleton />;
  } else {
    const admin = me.data ? canAdminister(me.data, membership) : false;
    body = (
      <HomeScreen
        tenantId={tenantId}
        actorKind="user"
        timeZone={info.data.timezone}
        hrefFor={(instanceId) => `/t/${membership.slug}/m/${instanceId}`}
        items={view.data.document.items ?? []}
        instances={instances.data}
        skipped={view.data.skipped}
        empty={
          <EmptyState
            message={admin ? t("emptyAdmin") : t("empty")}
            action={
              admin ? (
                <Link
                  href={`/t/${membership.slug}/admin/view`}
                  className={buttonVariants({ variant: "secondary" })}
                >
                  {t("setUpView")}
                </Link>
              ) : undefined
            }
          />
        }
      />
    );
  }

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={format.dateTime(now, {
          weekday: "long",
          day: "numeric",
          month: "long",
          timeZone: info.data?.timezone,
        })}
      />
      <InstallHint />
      {stale ? <StaleNotice /> : null}
      {body}
    </div>
  );
}
