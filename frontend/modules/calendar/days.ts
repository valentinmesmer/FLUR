// SPDX-License-Identifier: MIT
/**
 * Day arithmetic on `YYYY-MM-DD` strings of the flat. Days are plain calendar dates without a
 * time zone, so everything runs in UTC and never meets daylight saving time.
 */

/** A month: `month` is 1–12. */
export interface Month {
  year: number;
  month: number;
}

const DAY_MS = 86_400_000;

function toDate(day: string): Date {
  const [year = 0, month = 1, date = 1] = day.split("-").map(Number);
  return new Date(Date.UTC(year, month - 1, date));
}

function toIso(date: Date): string {
  return date.toISOString().slice(0, 10);
}

/** `day` moved by `count` days (negative: back). */
export function addDays(day: string, count: number): string {
  return toIso(new Date(toDate(day).getTime() + count * DAY_MS));
}

/** How many days lie between `from` and the later day `to`. */
export function daysBetween(from: string, to: string): number {
  return Math.round((toDate(to).getTime() - toDate(from).getTime()) / DAY_MS);
}

/** The month a day lies in. */
export function monthOf(day: string): Month {
  const date = toDate(day);
  return { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1 };
}

/** The first day of a month. */
export function firstOf({ year, month }: Month): string {
  return toIso(new Date(Date.UTC(year, month - 1, 1)));
}

/** `month` moved by `count` months (negative: back). */
export function addMonths({ year, month }: Month, count: number): Month {
  const index = year * 12 + (month - 1) + count;
  return { year: Math.floor(index / 12), month: (index % 12) + 1 };
}

/** The last day of a month. */
export function lastOf(month: Month): string {
  return addDays(firstOf(addMonths(month, 1)), -1);
}

/** The later of two days. */
export function laterOf(a: string, b: string): string {
  return a < b ? b : a;
}

/** Today in a time zone as `YYYY-MM-DD` (the `en-CA` locale prints ISO dates). */
export function todayIn(timeZone: string, now: Date = new Date()): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone }).format(now);
}
