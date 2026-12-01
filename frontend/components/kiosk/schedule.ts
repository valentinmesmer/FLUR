// SPDX-License-Identifier: MIT
/**
 * Pure kiosk schedule (concept docs `kiosk` K6 and `views`, kiosk settings): the automatic theme
 * between `dark_from` and `dark_to` in the tenant time zone, and the daily reload at 04:00.
 * No IO: the instant `now` is always passed in.
 */
import type { KioskSettings } from "@/components/view/queries";

export type KioskTheme = "light" | "dark";

/** Defaults of the tenant view's kiosk settings (`GET /views/tenant` returns them when never saved). */
export const DEFAULT_KIOSK_SETTINGS = {
  theme: "auto",
  dark_from: "22:00",
  dark_to: "06:00",
} as const;

/** The daily reload (K6), `HH:MM` in the tenant time zone. */
export const RELOAD_AT = "04:00";

/** How often the theme is re-evaluated while the kiosk runs. */
export const SCHEDULE_TICK_MS = 30_000;

const CLOCK = /^([01]\d|2[0-3]):([0-5]\d)$/;

/** Minutes after midnight of an `HH:MM` string, or `null` when it is not one. */
export function parseClock(value: string | undefined): number | null {
  const match = CLOCK.exec(value ?? "");
  return match ? Number(match[1]) * 60 + Number(match[2]) : null;
}

/** Seconds after local midnight of `now` in `timeZone` (the host zone when the zone is unknown). */
export function secondsOfDay(now: Date, timeZone?: string): number {
  const options: Intl.DateTimeFormatOptions = {
    hourCycle: "h23",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  };
  let parts: Intl.DateTimeFormatPart[];
  try {
    parts = new Intl.DateTimeFormat("en-GB", { ...options, timeZone }).formatToParts(now);
  } catch {
    // An unknown zone must not break the kiosk: fall back to the device's zone.
    parts = new Intl.DateTimeFormat("en-GB", options).formatToParts(now);
  }
  const part = (type: Intl.DateTimeFormatPartTypes) =>
    Number(parts.find((entry) => entry.type === type)?.value ?? 0);
  return part("hour") * 3600 + part("minute") * 60 + part("second");
}

/**
 * The theme the kiosk shows at `now` (K6). `light` and `dark` are fixed choices; `auto` is dark
 * from `dark_from` up to (not including) `dark_to`, across midnight when `dark_from` is later.
 * Equal or malformed times never darken the screen.
 */
export function kioskTheme(
  settings: KioskSettings | null | undefined,
  now: Date,
  timeZone?: string,
): KioskTheme {
  const mode = settings?.theme ?? DEFAULT_KIOSK_SETTINGS.theme;
  if (mode === "light" || mode === "dark") return mode;
  const from = parseClock(settings?.dark_from ?? DEFAULT_KIOSK_SETTINGS.dark_from);
  const to = parseClock(settings?.dark_to ?? DEFAULT_KIOSK_SETTINGS.dark_to);
  if (from === null || to === null || from === to) return "light";
  const minute = Math.floor(secondsOfDay(now, timeZone) / 60);
  const dark = from < to ? minute >= from && minute < to : minute >= from || minute < to;
  return dark ? "dark" : "light";
}

/**
 * Milliseconds from `now` until the next `at` (`HH:MM`, tenant time zone). Exactly at `at` the
 * answer is a full day, so a reload never repeats itself.
 */
export function msUntil(now: Date, timeZone: string | undefined, at: string): number {
  const target = (parseClock(at) ?? 0) * 60;
  let seconds = (target - secondsOfDay(now, timeZone) + 86_400) % 86_400;
  if (seconds === 0) seconds = 86_400;
  return seconds * 1000 - now.getUTCMilliseconds();
}
