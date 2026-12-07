// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { useKioskTheme } from "@/components/kiosk/use-kiosk-theme";
import { EmptyState, ErrorState, StaleNotice } from "@/components/ui";
import { HomeScreen, HomeSkeleton } from "@/components/view/HomeScreen";
import { useInstances, useTenantInfo, useView } from "@/components/view/queries";
import { COLUMNS } from "@/components/view/view-model";
import { useErrorMessage } from "@/lib/api/use-error-message";

/**
 * The kiosk home screen (K6, K7): the tenant view of the kiosk layout as the shared home screen; a tap
 * opens the module in full screen, a minute without touch returns. Its kiosk settings also drive the automatic theme.
 */
export function KioskView({ tenantId }: { tenantId: string }) {
  const t = useTranslations("kiosk.view");
  const message = useErrorMessage();
  const view = useView(tenantId, "tenant", "kiosk");
  const instances = useInstances(tenantId);
  const info = useTenantInfo(tenantId);
  const queries = [view, instances, info];
  const failed = queries.find((query) => query.isError && !query.data);
  const stale = queries.some((query) => query.isRefetchError);
  const loaded = Boolean(view.data && info.data);

  useKioskTheme(view.data?.document.kiosk ?? null, info.data?.timezone, loaded);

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
    body = (
      <HomeScreen
        tenantId={tenantId}
        actorKind="kiosk"
        timeZone={info.data.timezone}
        items={view.data.document.items ?? []}
        columns={COLUMNS.kiosk}
        instances={instances.data}
        skipped={view.data.skipped}
        empty={<EmptyState message={t("empty")} />}
        idleReset
      />
    );
  }

  return (
    <div className="flex flex-col gap-6">
      {stale ? <StaleNotice message={t("stale")} /> : null}
      {body}
    </div>
  );
}
