// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { Badge, List, ListRow, PageHeader, Panel } from "@/components/ui";
import { useSystemStatus } from "../queries";
import { QueryView } from "../query-view";

const STATUS_TONE = { ready: "neutral", degraded: "warning", not_ready: "danger" } as const;

/** Readiness and version of the running server (`/admin/system`). */
export function SystemStatusView() {
  const t = useTranslations("platform.system");
  const system = useSystemStatus();
  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} description={t("description")} />
      <QueryView query={system}>
        {(status) => (
          <Panel title={t("panel")}>
            <dl className="flex flex-col gap-2 text-md">
              <div className="flex justify-between gap-6">
                <dt className="text-text-muted">{t("version")}</dt>
                <dd className="tabular-nums">{status.version}</dd>
              </div>
              <div className="flex justify-between gap-6">
                <dt className="text-text-muted">{t("status")}</dt>
                <dd>
                  <Badge tone={STATUS_TONE[status.status as keyof typeof STATUS_TONE] ?? "warning"}>
                    {t.has(`statuses.${status.status}`)
                      ? t(`statuses.${status.status}`)
                      : status.status}
                  </Badge>
                </dd>
              </div>
            </dl>
            <List className="mt-4">
              <ListRow
                trailing={
                  <CheckBadge
                    value={status.checks.database}
                    label={t("checks.ok")}
                    failed={t("checks.failed")}
                  />
                }
              >
                {t("checks.database")}
              </ListRow>
              <ListRow
                trailing={
                  <CheckBadge
                    value={status.checks.migrations}
                    label={t("checks.ok")}
                    failed={t("checks.failed")}
                  />
                }
              >
                {t("checks.migrations")}
              </ListRow>
              {status.checks.redis ? (
                <ListRow
                  trailing={
                    <CheckBadge
                      value={status.checks.redis}
                      label={t("checks.ok")}
                      failed={t("checks.failed")}
                    />
                  }
                >
                  {t("checks.redis")}
                </ListRow>
              ) : null}
            </List>
          </Panel>
        )}
      </QueryView>
    </div>
  );
}

function CheckBadge({ value, label, failed }: { value: string; label: string; failed: string }) {
  return value === "ok" ? (
    <Badge tone="neutral">{label}</Badge>
  ) : (
    <Badge tone="danger">{failed}</Badge>
  );
}
