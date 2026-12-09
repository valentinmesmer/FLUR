// SPDX-License-Identifier: MIT
"use client";

import { Icon, type TileLine, TileToggle, Tile as TileView } from "@/components/ui";
import { type TileProps, useFormat, useInstanceQuery, useModuleTranslations } from "@/module-sdk";
import type { CalendarConfig } from "./config";
import { daysBetween, todayIn } from "./days";
import { KIND_ICON, useDescribe } from "./describe";
import { type Calendar, type Entry, isOverdue, upcomingPath } from "./entries";
import { useTick } from "./tick";
import { planTile } from "./tile-plan";

/**
 * Today at a glance: one flat list of the todos to do (overdue first, ticked off right here), then
 * today's birthdays and absences. Todos ticked today are not listed (the widget has them), and
 * nothing of later days is. An overdue todo has a warning checkbox and says on the right
 * for how many days; todos carry no other detail, so the names get the room.
 */
export function Tile({ instance }: TileProps<CalendarConfig>) {
  const t = useModuleTranslations();
  const describe = useDescribe();
  const { timeZone } = useFormat();
  const today = todayIn(timeZone);
  const path = upcomingPath(today, 1);
  const query = useInstanceQuery<Calendar>(instance, path);
  const { open, overdue, notes, done } = planTile(query.data?.entries ?? [], today);

  const line = (entry: Entry): TileLine => {
    const name = describe.primary(entry);
    const todo = entry.kind === "todo";
    const days = isOverdue(entry, today) ? daysBetween(entry.ends_on, today) : undefined;
    const late = days === undefined ? undefined : t("entry.since", { days });
    return {
      key: `${entry.id ?? entry.kind}-${entry.resident_id}-${entry.starts_on}`,
      primary: name,
      toggle: todo ? (
        <TodoToggle instance={instance} entry={entry} name={name} late={late} path={path} />
      ) : undefined,
      // As wide as a toggle, so the names of a column start flush.
      lead: todo ? undefined : (
        <span className="flex w-8 justify-center">
          <Icon icon={KIND_ICON[entry.kind]} />
        </span>
      ),
      secondary: todo ? undefined : describe.secondary(entry, false),
      // Short and on the right, so a long name is cut and never this.
      trailing:
        days === undefined ? undefined : (
          <span className="text-sm font-normal text-warning">{t("tile.days", { days })}</span>
        ),
    };
  };
  const lines = [...open, ...notes].map(line);

  // What is still on today: the open todos and the birthdays and absences.
  const count = open.length + notes.length;
  const summary =
    open.length > 0
      ? t("tile.summary", { count: open.length })
      : done.length > 0
        ? t("tile.done")
        : t("tile.entries", { count });

  return (
    <TileView
      label={instance.name}
      loading={query.isPending}
      message={
        !query.data
          ? t("tile.unknown")
          : lines.length === 0
            ? t(done.length > 0 ? "tile.done" : "tile.nothingToday")
            : undefined
      }
      figure={{
        value: count,
        caption:
          overdue > 0
            ? t("tile.overdue", { count: overdue })
            : count > 0
              ? t("tile.today", { count })
              : t("tile.done"),
      }}
      summary={summary}
      lines={lines}
    />
  );
}

function TodoToggle({
  instance,
  entry,
  name,
  late,
  path,
}: {
  instance: TileProps<CalendarConfig>["instance"];
  entry: Entry;
  name: string;
  /** For how long it is overdue. */
  late?: string;
  path: string;
}) {
  const t = useModuleTranslations();
  const tick = useTick(instance, entry, path);
  const done = entry.done_on !== null;
  return (
    <TileToggle
      label={t(done ? "widget.undoTodo" : "widget.doTodo", {
        name: late ? `${name} (${late})` : name,
      })}
      warning={late !== undefined}
      checked={done}
      disabled={!entry.can_complete || tick.isPending}
      onToggle={() => tick.mutate({ done: !done })}
    />
  );
}
