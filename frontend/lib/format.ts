// SPDX-License-Identifier: MIT
import { useLocale, useTimeZone } from "next-intl";

export type DateInput = Date | string | number;

export interface FormatOptions {
  locale: string;
  /** IANA zone, e.g. the tenant zone. Falls back to the browser/runtime zone. */
  timeZone?: string;
}

function toDate(value: DateInput): Date {
  return value instanceof Date ? value : new Date(value);
}

export function browserTimeZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone;
}

const RELATIVE_UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 24 * 3600],
  ["month", 30 * 24 * 3600],
  ["week", 7 * 24 * 3600],
  ["day", 24 * 3600],
  ["hour", 3600],
  ["minute", 60],
  ["second", 1],
];

export function createFormatter({ locale, timeZone }: FormatOptions) {
  const zone = timeZone ?? browserTimeZone();
  const withZone = (options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat =>
    new Intl.DateTimeFormat(locale, { timeZone: zone, ...options });

  return {
    locale,
    timeZone: zone,
    date: (value: DateInput, options: Intl.DateTimeFormatOptions = { dateStyle: "medium" }) =>
      withZone(options).format(toDate(value)),
    time: (
      value: DateInput,
      options: Intl.DateTimeFormatOptions = { hour: "2-digit", minute: "2-digit" },
    ) => withZone(options).format(toDate(value)),
    dateTime: (
      value: DateInput,
      options: Intl.DateTimeFormatOptions = { dateStyle: "medium", timeStyle: "short" },
    ) => withZone(options).format(toDate(value)),
    number: (value: number, options?: Intl.NumberFormatOptions) =>
      new Intl.NumberFormat(locale, options).format(value),
    /** Relative to `now` (inject a fixed instant in tests). */
    relative: (value: DateInput, now: DateInput = new Date()) => {
      const diffSeconds = (toDate(value).getTime() - toDate(now).getTime()) / 1000;
      const formatter = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
      const abs = Math.abs(diffSeconds);
      const [unit, size] = RELATIVE_UNITS.find(([, s]) => abs >= s) ?? ["second", 1];
      return formatter.format(Math.round(diffSeconds / size), unit);
    },
  };
}

export type Formatter = ReturnType<typeof createFormatter>;

/** Active locale + tenant time zone (from the intl provider), browser zone as fallback. */
export function useFormat(): Formatter {
  const locale = useLocale();
  const timeZone = useTimeZone();
  return createFormatter({ locale, timeZone });
}
