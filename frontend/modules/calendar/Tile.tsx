// SPDX-License-Identifier: MIT
"use client";

import { Badge, type TileLine, Tile as TileView } from "@/components/ui";
import { type TileProps, useFormat, useInstanceQuery, useModuleTranslations } from "@/module-sdk";
import type { CalendarConfig } from "./config";
import { addDays, laterOf, todayIn } from "./days";
import { useDescribe } from "./describe";
import { type Calendar, isOverdue, upcomingPath } from "./entries";
import { AHEAD_DAYS, planTile } from "./tile-plan";

/**
 * Overdue todos and today first, then tomorrow and the rest of the week (rule TL14); today's lines
 * have no lead, overdue ones name their day and are marked.
 */
export function Tile({ instance }: TileProps<CalendarConfig>) {
  const t = useModuleTranslations();
  const describe = useDescribe();
  const { timeZone } = useFormat();
  const today = todayIn(timeZone);
  const tomorrow = addDays(today, 1);
  const query = useInstanceQuery<Calendar>(instance, upcomingPath(today, AHEAD_DAYS));
  const plan = planTile(query.data?.entries ?? [], today);
  const message = !query.data
    ? t("tile.unknown")
    : plan.groups.length === 0
      ? t("tile.nothingAhead")
      : undefined;
  const dueToday = plan.count - plan.overdue;
  const summary =
    plan.count === 0
      ? t("tile.nothingToday")
      : [
          plan.overdue > 0 ? t("tile.overdue", { count: plan.overdue }) : undefined,
          dueToday > 0 ? t("tile.summary", { count: dueToday }) : undefined,
        ]
          .filter(Boolean)
          .join(" · ");

  const lines: TileLine[] = plan.groups.flatMap(({ horizon, entries }) =>
    entries.map((entry) => {
      const overdue = isOverdue(entry, today);
      const day = laterOf(entry.starts_on, today);
      const isToday = horizon === "today";
      return {
        key: `${entry.id ?? entry.kind}-${entry.resident_id}-${entry.starts_on}`,
        group: t(`tile.group.${horizon}`),
        lead: overdue
          ? describe.short(entry.starts_on)
          : isToday
            ? undefined
            : day === tomorrow
              ? t("tile.tomorrow")
              : describe.short(day),
        leadIsGroup: !overdue && day === tomorrow,
        primary: describe.primary(entry),
        secondary:
          isToday && entry.kind === "todo"
            ? describe.who(entry) || undefined
            : describe.secondary(entry),
        trailing: overdue ? <Badge tone="warning">{t("entry.overdue")}</Badge> : undefined,
      };
    }),
  );
  return (
    <TileView
      label={instance.name}
      loading={query.isPending}
      message={message}
      groupFill="order"
      figure={{
        value: plan.count,
        caption: plan.overdue > 0 ? t("tile.todayAndOverdue") : t("tile.today"),
      }}
      summary={summary}
      lines={lines}
    />
  );
}
