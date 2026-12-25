// SPDX-License-Identifier: MIT
import type { ApiSchemas } from "@/module-sdk";
import { addDays, addMonths, firstOf, laterOf, monthOf } from "./days";

export type Calendar = ApiSchemas["Calendar"];
export type Entry = ApiSchemas["EntryView"];
export type KindInfo = ApiSchemas["KindView"];
export type NewEntry = ApiSchemas["NewEntry"];
export type EntryChange = ApiSchemas["EntryChange"];

/** The query of the entries touching the days `from` to `to` (both included). */
export function entriesPath(from: string, to: string): string {
  return `/entries?from=${from}&to=${to}`;
}

/**
 * The entries of the next `days` days from `today`, for the home-screen tiles; it reaches back as
 * far as the current month of the widget, so overdue todos come along.
 */
export function upcomingPath(today: string, days: number): string {
  return entriesPath(overdueFrom(today), addDays(today, days - 1));
}

/** A todo ticked off or back, as the cache shows it at once (the server answer replaces it). */
export function markTicked(
  calendar: Calendar | undefined,
  id: string,
  done: boolean,
): Calendar | undefined {
  if (!calendar) return calendar;
  return {
    ...calendar,
    entries: calendar.entries.map((entry) =>
      entry.id === id ? { ...entry, done_on: done ? calendar.today : null } : entry,
    ),
  };
}

/** The info of a kind, `undefined` when the calendar does not offer it. */
export function kindInfo(calendar: Calendar, kind: string): KindInfo | undefined {
  return calendar.kinds.find((info) => info.kind === kind);
}

export type Frequency = ApiSchemas["Frequency"];
export type Scope = ApiSchemas["Scope"];

/** The repeats offered, like in Apple's calendar: a unit and every n-th of it. */
export const REPEATS = {
  daily: { frequency: "daily", interval: 1 },
  weekly: { frequency: "weekly", interval: 1 },
  biweekly: { frequency: "weekly", interval: 2 },
  monthly: { frequency: "monthly", interval: 1 },
} as const satisfies Record<string, { frequency: Frequency; interval: number }>;

export type RepeatKey = keyof typeof REPEATS;

/** Whether a todo is open and its day has passed. */
export function isOverdue(entry: Entry, today: string): boolean {
  return entry.kind === "todo" && entry.done_on === null && entry.ends_on < today;
}

export interface AgendaDay {
  day: string;
  entries: Entry[];
}

export interface Agenda {
  /**
   * Todos from before today that are open or were ticked today, also from before `first`; only
   * filled when the shown days include today.
   */
  overdue: Entry[];
  /** Days before today that are over; only filled when the shown days include today. */
  earlier: AgendaDay[];
  /** Days from today on, or every day when today is not shown. */
  days: AgendaDay[];
}

/** How many months before the current one are searched for overdue todos (CA5 allows 366 days). */
const OVERDUE_MONTHS = 3;

/** The first day searched for overdue todos: the first of the month three months before today's. */
function overdueFrom(today: string): string {
  return firstOf(addMonths(monthOf(today), -OVERDUE_MONTHS));
}

/** Days queried ahead of the first one: CA5 allows 366 days, both ends included. */
const DETAIL_SPAN = 365;

/** The last day the detail view knows about: what it can list ahead of today. */
function detailEnd(today: string): string {
  return addDays(overdueFrom(today), DETAIL_SPAN);
}

/**
 * The one query of the detail view: from the overdue reach on for a year. Everything the view
 * shows (today, ahead, earlier, series) is cut from it, so the path never changes.
 */
export function detailPath(today: string): string {
  return entriesPath(overdueFrom(today), detailEnd(today));
}

/** A todo of an earlier day that is open, or was ticked today and so stays where it was. */
function isLeftOver(entry: Entry, today: string): boolean {
  return (
    isOverdue(entry, today) ||
    (entry.kind === "todo" && entry.done_on === today && entry.ends_on < today)
  );
}

/** Per todo series, the day of its newest occurrence that has begun. */
export function newestBegun(entries: readonly Entry[], today: string): Map<string, string> {
  const newest = new Map<string, string>();
  for (const { kind, series_id, starts_on } of entries) {
    if (kind !== "todo" || !series_id || starts_on > today) continue;
    newest.set(series_id, laterOf(newest.get(series_id) ?? starts_on, starts_on));
  }
  return newest;
}

/** An earlier occurrence of a series that a later one has replaced: the same todo, listed once. */
export function isSuperseded(entry: Entry, newest: ReadonlyMap<string, string>): boolean {
  const day = entry.series_id ? newest.get(entry.series_id) : undefined;
  return day !== undefined && entry.starts_on < day;
}

/** Groups entries by day in date order; entries of one day keep their order (rule CA6). */
function byDay(placed: readonly { day: string; entry: Entry }[]): AgendaDay[] {
  const days = new Map<string, Entry[]>();
  for (const { day, entry } of placed) days.set(day, [...(days.get(day) ?? []), entry]);
  return [...days]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([day, entries]) => ({ day, entries }));
}

/**
 * The list of the days `first` to `last`. Every entry appears once: on its first day, but not
 * before `first`. When today is shown, an entry still running counts from today, a todo whose day
 * has passed is overdue while open or ticked today (also one from before `first`), and what else
 * is over is earlier. Apart from those, only what touches the shown days appears. A repeating todo
 * is overdue once: only its newest occurrence that has begun counts, so the missed ones before it
 * are left out of the current month (they stay open in the data).
 */
export function planAgenda(
  entries: readonly Entry[],
  first: string,
  last: string,
  today: string,
): Agenda {
  const current = first <= today && today <= last;
  const newest = newestBegun(entries, today);
  const overdue: Entry[] = [];
  const earlier: { day: string; entry: Entry }[] = [];
  const ahead: { day: string; entry: Entry }[] = [];
  for (const entry of entries) {
    if (entry.starts_on > last) continue;
    if (current && isSuperseded(entry, newest) && isLeftOver(entry, today)) continue;
    if (current && isLeftOver(entry, today)) {
      overdue.push(entry);
      continue;
    }
    if (entry.ends_on < first) continue;
    const day = laterOf(entry.starts_on, first);
    if (!current) ahead.push({ day, entry });
    else if (entry.ends_on < today) earlier.push({ day, entry });
    else ahead.push({ day: laterOf(day, today), entry });
  }
  return { overdue, earlier: byDay(earlier), days: byDay(ahead) };
}

/** The detail view of the calendar, cut from the one query (see `planDetail`). */
export interface DetailPlan {
  /**
   * One section for today: the open todos (overdue ones first, oldest first), then the birthdays
   * and absences, then the todos ticked today (so a tap by mistake can be taken back).
   */
  today: Entry[];
  /**
   * The days after today. A todo series appears once, at its first day after today, and not at all
   * while one of its todos is open today or overdue.
   */
  ahead: AgendaDay[];
}

/** Where an entry of today's section goes: open todos, then the rest, then the ticked todos. */
function todayRank(entry: Entry): number {
  if (entry.kind !== "todo") return 1;
  return entry.done_on === null ? 0 : 2;
}

/** The detail view: overdue and today together, then the days ahead. Pure, `last` ends ahead. */
export function planDetail(
  entries: readonly Entry[],
  today: string,
  last: string = detailEnd(today),
): DetailPlan {
  // Nothing that is over is listed, so the shown days start today.
  const agenda = planAgenda(entries, today, last, today);
  const todays = agenda.days.find(({ day }) => day === today)?.entries ?? [];
  const overdue = [...agenda.overdue].sort((a, b) => a.starts_on.localeCompare(b.starts_on));
  // The series already listed: at first those still to do today, so only their ticking brings
  // the next one up.
  const seen = new Set<string>();
  for (const { kind, series_id, done_on } of [...overdue, ...todays]) {
    if (kind === "todo" && series_id && done_on === null) seen.add(series_id);
  }
  const ahead: AgendaDay[] = [];
  for (const { day, entries: group } of agenda.days) {
    if (day <= today) continue;
    const kept = group.filter((entry) => {
      if (entry.kind !== "todo" || !entry.series_id) return true;
      if (seen.has(entry.series_id)) return false;
      seen.add(entry.series_id);
      return true;
    });
    if (kept.length > 0) ahead.push({ day, entries: kept });
  }
  // A stable sort keeps the overdue ones ahead of today's within each rank.
  return {
    today: [...overdue, ...todays].sort((a, b) => todayRank(a) - todayRank(b)),
    ahead,
  };
}

/**
 * The series to list: one occurrence per series, the first one on or after `today`, in the order
 * of that day, then of the text. A series without such an occurrence is over and left out.
 */
export function planSeries(entries: readonly Entry[], today: string): Entry[] {
  const next = new Map<string, Entry>();
  for (const entry of entries) {
    if (!entry.series_id || !entry.recurrence || entry.starts_on < today) continue;
    const known = next.get(entry.series_id);
    if (!known || entry.starts_on < known.starts_on) next.set(entry.series_id, entry);
  }
  return [...next.values()].sort(
    (a, b) =>
      a.starts_on.localeCompare(b.starts_on) || (a.title ?? "").localeCompare(b.title ?? ""),
  );
}
