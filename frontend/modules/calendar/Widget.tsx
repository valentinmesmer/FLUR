// SPDX-License-Identifier: MIT
"use client";

import { ChevronDown, ChevronRight, Pencil, Plus } from "lucide-react";
import { type ReactNode, useId, useState } from "react";
import {
  Button,
  Checkbox,
  EmptyState,
  ErrorState,
  Icon,
  IconButton,
  List,
  ListRow,
  Panel,
  SkeletonText,
  StaleNotice,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@/components/ui";
import {
  useFormat,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  type WidgetProps,
} from "@/module-sdk";
import type { CalendarConfig } from "./config";
import { addDays, daysBetween, todayIn } from "./days";
import { KIND_ICON, useDescribe } from "./describe";
import { EditEntryDialog, NewEntryDialog } from "./EntryDialogs";
import {
  type Calendar,
  detailPath,
  type Entry,
  isOverdue,
  kindInfo,
  planDetail,
  planSeries,
  type Scope,
} from "./entries";
import { useTick } from "./tick";

/**
 * The flat's calendar: what is to do today (overdue todos and today's entries in one section) and
 * the days ahead one click away; where a kind can repeat, a second tab lists the series. One fixed
 * query feeds all of it (concept module-calendar). Todos are ticked off in the list (optimistic,
 * rolled back with a toast); the pencil opens the entry for changing or deleting. Loading, empty,
 * error and stale states are rendered here.
 */
export function Widget({ instance }: WidgetProps<CalendarConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { timeZone } = useFormat();
  const describe = useDescribe();
  const today = todayIn(timeZone);
  const [showAhead, setShowAhead] = useState(false);
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<{ entry: Entry; scope: Scope } | null>(null);

  const path = detailPath(today);
  const query = useInstanceQuery<Calendar>(instance, path);
  const data = query.data;

  if (data && data.kinds.length === 0) {
    return (
      <Panel title={instance.name}>
        <EmptyState message={t("widget.empty")} />
      </Panel>
    );
  }

  const row = (entry: Entry, inToday: boolean) => (
    <EntryRow
      key={entry.id ?? `${entry.kind}-${entry.resident_id}-${entry.starts_on}`}
      instance={instance}
      entry={entry}
      path={path}
      today={today}
      inToday={inToday}
      onEdit={() => setEditing({ entry, scope: "this" })}
    />
  );
  const dayHeading = (day: string) =>
    day === addDays(today, 1) ? t("widget.tomorrow") : describe.heading(day);

  const canCreate = data?.kinds.some((info) => info.can_create) ?? false;
  const repeatable = data?.kinds.some((info) => info.shape?.repeatable) ?? false;
  const add = canCreate ? (
    <Button variant="primary" onClick={() => setCreating(true)}>
      <Icon icon={Plus} small />
      {t("widget.add")}
    </Button>
  ) : null;

  let content: ReactNode;
  if (!data) {
    content = query.isError ? (
      <ErrorState
        message={messageFor(query.error)}
        onRetry={() => {
          void query.refetch();
        }}
      />
    ) : (
      <SkeletonText lines={6} />
    );
  } else {
    const plan = planDetail(data.entries, today);
    const aheadCount = plan.ahead.reduce((sum, { entries }) => sum + entries.length, 0);
    const upcoming = (
      <div className="flex flex-col gap-4">
        <Section
          heading={t("widget.today")}
          empty={
            plan.today.length === 0 ? (
              <p className="px-4 text-md text-text-muted">{t("widget.nothingToday")}</p>
            ) : undefined
          }
        >
          {plan.today.map((entry) => row(entry, true))}
        </Section>
        {aheadCount > 0 ? (
          <div className="flex flex-col gap-2">
            <Button
              variant="ghost"
              className="self-start"
              aria-expanded={showAhead}
              onClick={() => setShowAhead(!showAhead)}
            >
              <Icon icon={showAhead ? ChevronDown : ChevronRight} small />
              {t("widget.ahead")}
              <span className="text-text-muted tabular-nums">{aheadCount}</span>
            </Button>
            {showAhead
              ? plan.ahead.map(({ day, entries }) => (
                  <Section key={day} heading={dayHeading(day)}>
                    {entries.map((entry) => row(entry, false))}
                  </Section>
                ))
              : null}
          </div>
        ) : null}
      </div>
    );
    const series = planSeries(data.entries, today);
    content = (
      <>
        {query.isError ? <StaleNotice message={t("widget.stale")} /> : null}
        {repeatable ? (
          <>
            <TabsContent value="upcoming" className="mt-0">
              {upcoming}
            </TabsContent>
            <TabsContent value="series" className="mt-0">
              {series.length > 0 ? (
                <List aria-label={t("widget.series")}>
                  {series.map((entry) => (
                    <SeriesRow
                      key={entry.series_id}
                      entry={entry}
                      today={today}
                      onEdit={() => setEditing({ entry, scope: "series" })}
                    />
                  ))}
                </List>
              ) : (
                <p className="px-4 text-md text-text-muted">{t("widget.noSeries")}</p>
              )}
            </TabsContent>
          </>
        ) : (
          upcoming
        )}
        <NewEntryDialog
          instance={instance}
          kinds={data.kinds.filter((info) => info.can_create)}
          day={today}
          open={creating}
          onOpenChange={setCreating}
        />
        <EditEntryDialog
          instance={instance}
          entry={editing?.entry ?? null}
          info={editing ? kindInfo(data, editing.entry.kind) : undefined}
          name={editing ? describe.primary(editing.entry) : ""}
          scope={editing?.scope}
          onClose={() => setEditing(null)}
        />
      </>
    );
  }

  // One toolbar row: the tabs on the left, the one action on the right (stacked on the phone).
  const toolbar =
    repeatable || add ? (
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        {repeatable ? (
          <TabsList aria-label={t("widget.view")}>
            <TabsTrigger value="upcoming">{t("widget.upcoming")}</TabsTrigger>
            <TabsTrigger value="series">{t("widget.series")}</TabsTrigger>
          </TabsList>
        ) : (
          <span />
        )}
        {add}
      </div>
    ) : null;

  return (
    <Panel title={instance.name}>
      {repeatable ? (
        <Tabs defaultValue="upcoming" className="flex flex-col gap-4">
          {toolbar}
          {content}
        </Tabs>
      ) : (
        <div className="flex flex-col gap-4">
          {toolbar}
          {content}
        </div>
      )}
    </Panel>
  );
}

/**
 * A heading and the rows below it, the list named by the heading; the heading starts where the
 * rows' content starts. `empty` replaces the list when there are no rows.
 */
function Section({
  heading,
  empty,
  children,
}: {
  heading: string;
  empty?: ReactNode;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section className="flex flex-col gap-1">
      <h3
        id={id}
        className="border-l-4 border-transparent px-4 text-sm font-semibold text-text-muted"
      >
        {heading}
      </h3>
      {empty ?? <List aria-labelledby={id}>{children}</List>}
    </section>
  );
}

function EntryRow({
  instance,
  entry,
  path,
  today,
  inToday,
  onEdit,
}: {
  instance: WidgetProps<CalendarConfig>["instance"];
  entry: Entry;
  path: string;
  today: string;
  /** A row of today's section: a todo says only its rule, an overdue one how late it is. */
  inToday: boolean;
  onEdit: () => void;
}) {
  const t = useModuleTranslations();
  const describe = useDescribe();
  const tick = useTick(instance, entry, path);
  const done = entry.done_on !== null;
  const primary = describe.primary(entry);
  const todo = entry.kind === "todo";
  const rule = entry.recurrence ? describe.repeat(entry.recurrence) : undefined;
  const secondary = inToday && todo ? rule : describe.secondary(entry, false);
  const late = isOverdue(entry, today) ? daysBetween(entry.ends_on, today) : undefined;

  return (
    <ListRow
      leading={
        todo ? (
          <Checkbox
            aria-label={t(done ? "widget.undoTodo" : "widget.doTodo", { name: primary })}
            checked={done}
            disabled={!entry.can_complete || tick.isPending}
            onCheckedChange={() => tick.mutate({ done: !done })}
          />
        ) : (
          <Icon icon={KIND_ICON[entry.kind]} />
        )
      }
      secondary={secondary}
      trailing={
        <>
          {late === undefined ? null : (
            <span className="text-warning">{t("entry.since", { days: late })}</span>
          )}
          {entry.can_edit ? (
            <IconButton label={t("widget.edit", { name: primary })} onClick={onEdit}>
              <Icon icon={Pencil} />
            </IconButton>
          ) : null}
        </>
      }
    >
      <span className={done ? "text-text-muted line-through" : undefined}>{primary}</span>
    </ListRow>
  );
}

/** One series: its text, rule and next day; the pencil opens it for the whole series. */
function SeriesRow({ entry, today, onEdit }: { entry: Entry; today: string; onEdit: () => void }) {
  const t = useModuleTranslations();
  const describe = useDescribe();
  const name = describe.primary(entry);
  const next =
    entry.starts_on === today
      ? t("widget.nextToday")
      : t("widget.nextTime", { date: describe.short(entry.starts_on) });
  const rule = entry.recurrence ? describe.repeat(entry.recurrence) : "";
  return (
    <ListRow
      secondary={`${rule} · ${next}`}
      trailing={
        entry.can_edit ? (
          <IconButton label={t("widget.edit", { name })} onClick={onEdit}>
            <Icon icon={Pencil} />
          </IconButton>
        ) : null
      }
    >
      {name}
    </ListRow>
  );
}
