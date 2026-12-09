// SPDX-License-Identifier: MIT
import { type Entry, isOverdue, isSuperseded, newestBegun } from "./entries";

/** What the tile shows: only what concerns today, in the order of its rows. */
export interface TilePlan {
  /** Todos to do: the overdue ones, oldest first, then today's. */
  open: Entry[];
  /** Overdue todos among them. */
  overdue: number;
  /** Birthdays and absences of today. */
  notes: Entry[];
  /** Todos ticked today: only counted by the tile ("Erledigt"), never listed. */
  done: Entry[];
}

/**
 * Sorts today's entries: what is to do, what is to know, what is done (the last only to say so). A repeating todo is overdue
 * once, with its newest occurrence that has begun, like in the widget; what starts later or is
 * over is left out. Pure: the caller passes the flat's today and the entries from the overdue reach
 * on.
 */
export function planTile(entries: readonly Entry[], today: string): TilePlan {
  const newest = newestBegun(entries, today);
  const begun = entries.filter((entry) => entry.starts_on <= today);
  const todos = begun.filter(
    (entry) => entry.kind === "todo" && !(entry.ends_on < today && isSuperseded(entry, newest)),
  );
  const open = todos
    .filter((entry) => entry.done_on === null)
    .sort((a, b) => a.starts_on.localeCompare(b.starts_on));
  return {
    open,
    overdue: open.filter((entry) => isOverdue(entry, today)).length,
    notes: begun.filter((entry) => entry.kind !== "todo" && entry.ends_on >= today),
    done: todos.filter((entry) => entry.done_on === today),
  };
}
