// SPDX-License-Identifier: MIT
"use client";

import { type ReactNode, useState } from "react";
import {
  Badge,
  Checkbox,
  EmptyState,
  ErrorState,
  List,
  ListRow,
  Panel,
  SkeletonText,
  StaleNotice,
  Stepper,
  useToast,
} from "@/components/ui";
import {
  useActor,
  useFormat,
  useInstanceMutation,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  type WidgetProps,
} from "@/module-sdk";
import type { ChoresConfig } from "./config";
import {
  type Assignment,
  MAX_OFFSET,
  markDone,
  markOpen,
  type Overview,
  overviewPath,
  type PeriodView,
} from "./overview";

type Translate = ReturnType<typeof useModuleTranslations>;

/** `Mi., 18.11.` for a `YYYY-MM-DD` day of the flat. */
function useDay() {
  const { date } = useFormat();
  return (day: string) =>
    date(`${day}T12:00:00Z`, {
      weekday: "short",
      day: "numeric",
      month: "numeric",
      timeZone: "UTC",
    });
}

/**
 * The cleaning plan: the tasks of one round, who has to do them. It opens on the current round;
 * the arrows move through past rounds (catch-up, history) and future ones (a computed preview).
 * Tick a task to mark it done (optimistic, undo through the same box). Loading, empty, error and stale states are rendered here (concept module-chores).
 */
export function Widget({ instance }: WidgetProps<ChoresConfig>) {
  const t = useModuleTranslations();
  const day = useDay();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const [offset, setOffset] = useState(0);
  const path = overviewPath(offset);
  const query = useInstanceQuery<Overview>(instance, path);
  const actor = useActor();

  const complete = useInstanceMutation<Assignment, { id: string }, Overview>(
    instance,
    ({ id }) => `/assignments/${id}/complete`,
    {
      optimistic: { path, update: (current, { id }) => markDone(current, id) },
      onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
    },
  );
  const reopen = useInstanceMutation<Assignment, { id: string }, Overview>(
    instance,
    ({ id }) => `/assignments/${id}/reopen`,
    {
      optimistic: { path, update: (current, { id }) => markOpen(current, id) },
      onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
    },
  );

  const myId = actor.data?.resident?.id ?? null;
  const data = query.data;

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
      <SkeletonText lines={4} />
    );
  } else if (data.no_tasks) {
    body = (
      <div className="flex flex-col gap-4">
        <EmptyState message={t("widget.empty")} />
      </div>
    );
  } else {
    const period = data.period;
    body = (
      <div className="flex flex-col gap-4">
        {query.isError ? <StaleNotice message={t("widget.stale")} /> : null}
        <section className="flex flex-col gap-2">
          <PeriodHeader period={period} offset={offset} onOffset={setOffset} t={t} day={day} />
          {period.assignments.length === 0 ? (
            <p className="text-md text-text-muted">{t("widget.nothingDue")}</p>
          ) : (
            <List
              aria-label={t("widget.range", {
                from: day(period.start),
                to: day(period.last_day),
              })}
            >
              {period.assignments.map((assignment) => (
                <AssignmentRow
                  key={assignment.task_key}
                  assignment={assignment}
                  mine={myId !== null && assignment.resident_id === myId}
                  who={assignment.resident_name}
                  t={t}
                  day={day}
                  busy={complete.isPending || reopen.isPending}
                  onComplete={() => complete.mutate({ id: assignment.id })}
                  onReopen={() => reopen.mutate({ id: assignment.id })}
                />
              ))}
            </List>
          )}
          {period.free.length > 0 ? (
            <p className="text-md text-text-muted">
              {t("widget.free", { names: period.free.join(", ") })}
            </p>
          ) : null}
          {period.skipped.length > 0 ? (
            <p className="text-md text-text-muted">
              {t("widget.skipped", { names: period.skipped.join(", ") })}
            </p>
          ) : null}
        </section>
      </div>
    );
  }

  return <Panel title={instance.name}>{body}</Panel>;
}

function PeriodHeader({
  period,
  offset,
  onOffset,
  t,
  day,
}: {
  period: PeriodView;
  offset: number;
  onOffset: (offset: number) => void;
  t: Translate;
  day: (value: string) => string;
}) {
  const title = period.current
    ? t("widget.current")
    : period.planned
      ? t("widget.next")
      : t("widget.previous");
  const description = [
    t("widget.range", { from: day(period.start), to: day(period.last_day) }),
    period.planned
      ? t("widget.planned")
      : period.catch_up_until
        ? t("widget.catchUpUntil", { date: day(period.catch_up_until) })
        : undefined,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <Stepper
      className="sm:w-96"
      title={title}
      description={description}
      previousLabel={t("widget.goPrevious")}
      nextLabel={t("widget.goNext")}
      onPrevious={() => onOffset(offset - 1)}
      onNext={() => onOffset(offset + 1)}
      previousDisabled={!period.has_previous || offset <= -MAX_OFFSET}
      nextDisabled={offset >= MAX_OFFSET}
      reset={
        offset === 0 ? undefined : { label: t("widget.goCurrent"), onClick: () => onOffset(0) }
      }
    />
  );
}

function AssignmentRow({
  assignment,
  mine,
  who,
  t,
  day,
  busy,
  onComplete,
  onReopen,
}: {
  assignment: Assignment;
  mine: boolean;
  who: string;
  t: Translate;
  day: (value: string) => string;
  busy: boolean;
  onComplete: () => void;
  onReopen: () => void;
}) {
  const done = assignment.status === "done" || assignment.status === "done_late";
  const editable = done ? assignment.can_reopen : assignment.can_complete;
  const secondary = [
    who,
    done && assignment.done_on
      ? assignment.status === "done_late"
        ? t("widget.doneLate", { date: day(assignment.done_on) })
        : t("widget.doneOn", { date: day(assignment.done_on) })
      : undefined,
    assignment.description ?? undefined,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <ListRow
      // Long names and descriptions wrap instead of widening the row on a phone.
      className="break-words"
      selected={mine}
      leading={
        <Checkbox
          aria-label={t(done ? "widget.undoTask" : "widget.doTask", { name: assignment.task_name })}
          checked={done}
          disabled={!editable || busy}
          onCheckedChange={() => (done ? onReopen() : onComplete())}
        />
      }
      secondary={secondary}
      trailing={
        assignment.status === "catch_up" ? (
          <Badge tone="warning">{t("widget.statusCatchUp")}</Badge>
        ) : assignment.status === "missed" ? (
          <Badge tone="danger">{t("widget.statusMissed")}</Badge>
        ) : undefined
      }
    >
      {assignment.task_name}
    </ListRow>
  );
}
