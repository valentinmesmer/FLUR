// SPDX-License-Identifier: MIT
import { addDays, laterOf } from "./days";
import { type Entry, isOverdue, isSuperseded, newestBegun } from "./entries";

/**
 * How many days ahead the tile looks: two weeks. Small sizes still show only today (TL13); the
 * later horizons fill the large sizes with the rows that are left (TL12).
 */
export const AHEAD_DAYS = 14;

/** Days from today that still count as "this week" (today + 6). */
const WEEK_DAYS = 7;

/** The horizons of the tile, nearest first (rule TL14). */
export type Horizon = "today" | "tomorrow" | "week" | "later";

export interface TileGroup {
  horizon: Horizon;
  entries: Entry[];
}

export interface TilePlan {
  /** Entries in the today group: the overdue todos and today's entries. */
  count: number;
  /** Overdue todos among them. */
  overdue: number;
  /** Non-empty groups in time order; the first one is today's unless today is empty. */
  groups: TileGroup[];
}

const ORDER: Horizon[] = ["today", "tomorrow", "week", "later"];

/** The horizon of an entry: an entry that began earlier (or is overdue) counts from today. */
export function horizonOf(entry: Entry, today: string): Horizon {
  const day = laterOf(entry.starts_on, today);
  if (day === today) return "today";
  if (day === addDays(today, 1)) return "tomorrow";
  return day < addDays(today, WEEK_DAYS) ? "week" : "later";
}

/**
 * What the tile shows: open todos whose day has passed (a repeating one once, its newest occurrence
 * that has begun, like the widget), and what is not over and not done from today on.
 */
function shown(entries: readonly Entry[], today: string): Entry[] {
  const newest = newestBegun(entries, today);
  return entries.filter((entry) =>
    isOverdue(entry, today)
      ? !isSuperseded(entry, newest)
      : entry.ends_on >= today && (entry.kind !== "todo" || entry.done_on === null),
  );
}

/** The day an entry is sorted by: an overdue todo its own day, anything else from today on. */
function sortDay(entry: Entry, today: string): string {
  return isOverdue(entry, today) ? entry.starts_on : laterOf(entry.starts_on, today);
}

/**
 * Sorts the entries into Heute / Morgen / Nächste Tage / Demnächst, each in date order; overdue
 * todos open the today group, oldest first. Done todos and what is over are left out; empty groups
 * are dropped, so with nothing today the list starts with the next day. Pure: the caller passes
 * the flat's today and the entries from the overdue reach on.
 */
export function planTile(entries: readonly Entry[], today: string): TilePlan {
  const sorted = shown(entries, today)
    .map((entry, index) => ({ entry, index }))
    .sort(
      (a, b) => sortDay(a.entry, today).localeCompare(sortDay(b.entry, today)) || a.index - b.index,
    )
    .map(({ entry }) => entry);
  const groups = ORDER.map((horizon) => ({
    horizon,
    entries: sorted.filter((entry) => horizonOf(entry, today) === horizon),
  }));
  const todayEntries = groups[0]?.entries ?? [];
  return {
    count: todayEntries.length,
    overdue: todayEntries.filter((entry) => isOverdue(entry, today)).length,
    groups: groups.filter((group) => group.entries.length > 0),
  };
}
