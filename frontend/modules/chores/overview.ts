// SPDX-License-Identifier: MIT
import type { ApiSchemas } from "@/module-sdk";

export type Overview = ApiSchemas["Overview"];
export type PeriodView = ApiSchemas["PeriodView"];
export type Assignment = ApiSchemas["AssignmentView"];

/** Furthest round the overview answers for, in both directions (backend `MAX_OFFSET`). */
export const MAX_OFFSET = 26;

/** The query of the current round, which the tiles share with the widget. */
export const OVERVIEW_PATH = "/overview";

/** The query of the round `offset` rounds from the current one (negative: past, positive: future). */
export function overviewPath(offset: number): string {
  return offset === 0 ? OVERVIEW_PATH : `${OVERVIEW_PATH}?offset=${offset}`;
}

/**
 * Tasks that still have to be done: the open ones of the current round plus the catch-up ones of
 * the round before (`previous`, when its answer is known). With a resident only their tasks;
 * without (a kiosk, a user without link) all of them. Catch-up tasks come first.
 */
export function pendingAssignments(
  overview: Overview,
  residentId: string | null,
  previous?: Overview,
): Assignment[] {
  if (!overview.period.current || overview.no_tasks) return [];
  const mine = (assignment: Assignment) =>
    residentId === null || assignment.resident_id === residentId;
  const catchUp = (previous?.period.assignments ?? []).filter(
    (assignment) => assignment.status === "catch_up" && mine(assignment),
  );
  const open = overview.period.assignments.filter(
    (assignment) => assignment.status === "open" && mine(assignment),
  );
  return [...catchUp, ...open];
}

function patch(overview: Overview, id: string, change: (a: Assignment) => Assignment): Overview {
  return {
    ...overview,
    period: {
      ...overview.period,
      assignments: overview.period.assignments.map((a) => (a.id === id ? change(a) : a)),
    },
  };
}

/** The task ticked off, as the cache shows it at once (the server answer replaces it). */
export function markDone(overview: Overview | undefined, id: string): Overview | undefined {
  if (!overview) return overview;
  return patch(overview, id, (assignment) => ({
    ...assignment,
    status: overview.today <= overview.period.last_day ? "done" : "done_late",
    done_on: overview.today,
    can_complete: false,
    can_reopen: true,
  }));
}

/** The tick taken back. */
export function markOpen(overview: Overview | undefined, id: string): Overview | undefined {
  if (!overview) return overview;
  return patch(overview, id, (assignment) => ({
    ...assignment,
    status: overview.today <= overview.period.last_day ? "open" : "catch_up",
    done_on: null,
    can_complete: true,
    can_reopen: false,
  }));
}
