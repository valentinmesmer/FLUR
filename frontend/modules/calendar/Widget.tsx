// SPDX-License-Identifier: MIT
"use client";

import { Pencil, Plus } from "lucide-react";
import { type ReactNode, useId, useState } from "react";
import {
  Badge,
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
  Stepper,
  useToast,
} from "@/components/ui";
import {
  useFormat,
  useInstanceMutation,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  type WidgetProps,
} from "@/module-sdk";
import type { CalendarConfig } from "./config";
import { addDays, addMonths, firstOf, lastOf, type Month, monthOf, todayIn } from "./days";
import { KIND_ICON, useDescribe } from "./describe";
import { EditEntryDialog, NewEntryDialog } from "./EntryDialogs";
import {
  agendaPath,
  type Calendar,
  type Entry,
  type EntryChange,
  isOverdue,
  kindInfo,
  markTicked,
  planAgenda,
} from "./entries";

/**
 * The flat's calendar: one month as a list of the days that have entries. The current month starts
 * at today, with overdue todos first and the days that are over behind a button. Which kinds appear
 * and can be added is set by the administration (concept module-calendar). Todos are ticked off in
 * the list (optimistic, rolled back with a toast); the pencil opens the entry for changing or
 * deleting. Loading, empty, error and stale states are rendered here.
 */
export function Widget({ instance }: WidgetProps<CalendarConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { date, timeZone } = useFormat();
  const describe = useDescribe();
  const today = todayIn(timeZone);
  const [month, setMonth] = useState<Month>(() => monthOf(today));
  const [showEarlier, setShowEarlier] = useState(false);
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<Entry | null>(null);

  const first = firstOf(month);
  const last = lastOf(month);
  const current = first <= today && today <= last;
  const path = agendaPath(month, today);
  const query = useInstanceQuery<Calendar>(instance, path);
  const data = query.data;

  const go = (next: Month) => {
    setMonth(next);
    setShowEarlier(false);
  };

  if (data && data.kinds.length === 0) {
    return (
      <Panel title={instance.name}>
        <EmptyState message={t("widget.empty")} />
      </Panel>
    );
  }

  const creatable = data?.kinds.filter((info) => info.can_create) ?? [];
  const group = (key: string, heading: string, entries: readonly Entry[], dated = false) => (
    <DayGroup key={key} heading={heading}>
      {entries.map((entry) => (
        <EntryRow
          key={entry.id ?? `${entry.kind}-${entry.resident_id}-${entry.starts_on}`}
          instance={instance}
          entry={entry}
          path={path}
          today={today}
          dated={dated}
          onEdit={() => setEditing(entry)}
        />
      ))}
    </DayGroup>
  );
  const dayHeading = (day: string) => {
    if (day === today) return t("widget.today");
    if (day === addDays(today, 1)) return t("widget.tomorrow");
    return describe.heading(day);
  };

  const canCreate = data?.kinds.some((info) => info.can_create) ?? false;
  let body: ReactNode;
  if (!data) {
    body = query.isError ? (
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
    const agenda = planAgenda(data.entries, first, last, today);
    const nothingBefore = agenda.overdue.length === 0 && agenda.earlier.length === 0;
    body = (
      <>
        {query.isError ? <StaleNotice message={t("widget.stale")} /> : null}
        {agenda.overdue.length > 0
          ? group("overdue", t("entry.overdue"), agenda.overdue, true)
          : null}
        {agenda.earlier.length > 0 ? (
          <div className="flex justify-center">
            <Button
              variant="ghost"
              aria-expanded={showEarlier}
              onClick={() => setShowEarlier(!showEarlier)}
            >
              {showEarlier ? t("widget.hideEarlier") : t("widget.showEarlier")}
            </Button>
          </div>
        ) : null}
        {showEarlier
          ? agenda.earlier.map(({ day, entries }) => group(day, dayHeading(day), entries))
          : null}
        {agenda.days.map(({ day, entries }) => group(day, dayHeading(day), entries))}
        {agenda.days.length === 0 ? (
          <p className="text-md text-text-muted">
            {current && !nothingBefore ? t("widget.nothingAhead") : t("widget.emptyMonth")}
          </p>
        ) : null}
        <NewEntryDialog
          instance={instance}
          kinds={creatable}
          day={current ? today : first}
          open={creating}
          onOpenChange={setCreating}
        />
        <EditEntryDialog
          instance={instance}
          entry={editing}
          info={editing ? kindInfo(data, editing.kind) : undefined}
          name={editing ? describe.primary(editing) : ""}
          onClose={() => setEditing(null)}
        />
      </>
    );
  }

  return (
    <Panel title={instance.name}>
      <div className="flex flex-col gap-4">
        {/* The toolbar: month on the left, the one action on the right (stacked on the phone). */}
        <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
          <Stepper
            className="sm:w-96"
            title={date(`${first}T12:00:00Z`, { month: "long", year: "numeric", timeZone: "UTC" })}
            previousLabel={t("widget.previous")}
            nextLabel={t("widget.next")}
            onPrevious={() => go(addMonths(month, -1))}
            onNext={() => go(addMonths(month, 1))}
            reset={
              current ? undefined : { label: t("widget.today"), onClick: () => go(monthOf(today)) }
            }
          />
          {canCreate ? (
            <Button variant="primary" onClick={() => setCreating(true)}>
              <Icon icon={Plus} small />
              {t("widget.add")}
            </Button>
          ) : null}
        </div>
        {body}
      </div>
    </Panel>
  );
}

/** A heading and the rows below it; the heading starts where the rows' content starts. */
function DayGroup({ heading, children }: { heading: string; children: ReactNode }) {
  const id = useId();
  return (
    <section className="flex flex-col gap-1">
      <h3
        id={id}
        className="border-l-4 border-transparent px-4 text-sm font-semibold text-text-muted"
      >
        {heading}
      </h3>
      <List aria-labelledby={id}>{children}</List>
    </section>
  );
}

function EntryRow({
  instance,
  entry,
  path,
  today,
  dated,
  onEdit,
}: {
  instance: Parameters<typeof useInstanceMutation>[0];
  entry: Entry;
  path: string;
  today: string;
  /** Names the day in the second line, for rows that are not listed under their day. */
  dated: boolean;
  onEdit: () => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const describe = useDescribe();
  const tick = useInstanceMutation<Entry, EntryChange, Calendar>(
    instance,
    `/entries/${entry.id ?? ""}`,
    {
      method: "PATCH",
      optimistic: {
        path,
        update: (current, { done }) =>
          entry.id ? markTicked(current, entry.id, done ?? false) : current,
      },
      onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
    },
  );
  const done = entry.done_on !== null;
  const primary = describe.primary(entry);
  const secondary = [dated ? describe.short(entry.starts_on) : undefined, describe.secondary(entry)]
    .filter(Boolean)
    .join(" · ");

  return (
    <ListRow
      leading={
        entry.kind === "todo" ? (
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
      secondary={secondary || undefined}
      trailing={
        <>
          {/* The dated rows are the "overdue" group: its heading says it already. */}
          {!dated && isOverdue(entry, today) ? (
            <Badge tone="warning">{t("entry.overdue")}</Badge>
          ) : null}
          {entry.can_edit ? (
            <IconButton label={t("widget.edit", { name: primary })} onClick={onEdit}>
              <Icon icon={Pencil} />
            </IconButton>
          ) : null}
        </>
      }
    >
      {primary}
    </ListRow>
  );
}
