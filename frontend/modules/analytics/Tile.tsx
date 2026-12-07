// SPDX-License-Identifier: MIT
"use client";

import { type TileLine, Tile as TileView } from "@/components/ui";
import {
  type TileProps,
  useActor,
  useFormat,
  useInstanceQuery,
  useModuleTranslations,
} from "@/module-sdk";
import type { AnalyticsConfig } from "./config";
import { type Report, reportPath, tileQuota } from "./report";

/**
 * The share of tasks done in the period the instance opens with. A signed-in resident sees their
 * own quota and row; a kiosk (nobody in particular) sees the average of all residents, without a
 * list. The period is in the summary (list sizes) and in the facts (figure-only).
 */
export function Tile({ instance }: TileProps<AnalyticsConfig>) {
  const t = useModuleTranslations();
  const { number } = useFormat();
  const period = instance.config.default_period ?? "since_move_in";
  const query = useInstanceQuery<Report>(instance, reportPath(period, false));
  const actor = useActor();
  const own = actor.data?.resident?.id ?? null;
  const shown = query.data && actor.data ? tileQuota(query.data, own) : undefined;
  const quota = shown?.quota ?? null;
  const percent = quota === null ? "–" : number(Math.round(quota));
  const message =
    !query.data || !actor.data ? t("tile.unknown") : quota === null ? t("tile.none") : undefined;
  const lines: TileLine[] | undefined = shown?.rows?.map((row) => ({
    key: row.resident_id,
    primary: row.name,
    secondary: t("tile.share", { done: row.done, assigned: row.assigned }),
    trailing: row.quota === null ? "–" : `${number(Math.round(row.quota))} %`,
  }));
  return (
    <TileView
      label={instance.name}
      loading={query.isPending || actor.isPending}
      message={message}
      figure={{ value: percent, unit: "%", caption: t("tile.caption") }}
      summary={t("tile.summary", { quota: percent, period: t(`tile.periods.${period}`) })}
      facts={[t(`period.${period}`)]}
      lines={lines}
    />
  );
}
