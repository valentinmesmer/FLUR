// SPDX-License-Identifier: MIT
import {
  Cloud,
  CloudDrizzle,
  CloudFog,
  CloudHail,
  CloudLightning,
  CloudMoon,
  CloudRain,
  CloudSnow,
  CloudSun,
  type LucideIcon,
  Moon,
  Sun,
  Wind,
} from "lucide-react";
import type { ApiSchemas } from "@/module-sdk";

export type Weather = ApiSchemas["WeatherResponse"];
export type Hour = ApiSchemas["Hour"];
export type Alert = ApiSchemas["Alert"];
export type Condition = ApiSchemas["Condition"];
export type Severity = ApiSchemas["Severity"];

/** The glyph of a condition: day and night only differ for clear and partly cloudy skies. */
const ICONS: Record<Condition, { day: LucideIcon; night: LucideIcon }> = {
  clear: { day: Sun, night: Moon },
  partly_cloudy: { day: CloudSun, night: CloudMoon },
  cloudy: { day: Cloud, night: Cloud },
  fog: { day: CloudFog, night: CloudFog },
  wind: { day: Wind, night: Wind },
  rain: { day: CloudRain, night: CloudRain },
  sleet: { day: CloudDrizzle, night: CloudDrizzle },
  snow: { day: CloudSnow, night: CloudSnow },
  hail: { day: CloudHail, night: CloudHail },
  thunderstorm: { day: CloudLightning, night: CloudLightning },
  unknown: { day: Cloud, night: Cloud },
};

export function conditionIcon(condition: Condition, night = false): LucideIcon {
  return ICONS[condition][night ? "night" : "day"];
}

/** Precipitation of at least this many mm in an hour counts as wet (rule WE4 outlook). */
export const WET_MM = 0.1;

/** How many hours ahead the outlook looks (concept: tile). */
export const OUTLOOK_HOURS = 12;

export type Outlook =
  | { kind: "dry" }
  /** It rains (or snows) now; `until` is the first dry hour, absent when it lasts beyond the outlook. */
  | { kind: "now"; snow: boolean; until?: string }
  /** The first wet hour within the outlook. */
  | { kind: "from"; snow: boolean; at: string };

const isSnow = (hour: Hour) => hour.condition === "snow" || hour.condition === "sleet";
const isWet = (hour: Hour) => hour.precipitation >= WET_MM;

/** The hours that are not over yet, in time order (a stale snapshot never shows an hour that is over). */
export function upcomingHours(hours: Hour[], now: Date): Hour[] {
  return hours
    .filter((hour) => new Date(hour.at).getTime() + 3_600_000 > now.getTime())
    .sort((a, b) => a.at.localeCompare(b.at));
}

/** Rain now and until when, or when it starts, within the next hours (concept: tile, outlook). */
export function precipitationOutlook(hours: Hour[], now: Date): Outlook {
  const ahead = upcomingHours(hours, now).slice(0, OUTLOOK_HOURS);
  const first = ahead[0];
  if (!first) return { kind: "dry" };
  if (isWet(first)) {
    const dry = ahead.find((hour) => !isWet(hour));
    return { kind: "now", snow: isSnow(first), until: dry?.at };
  }
  const wet = ahead.find(isWet);
  return wet ? { kind: "from", snow: isSnow(wet), at: wet.at } : { kind: "dry" };
}

const SEVERITY_ORDER: Severity[] = ["minor", "moderate", "severe", "extreme"];

/** The most serious warning of a list; absent for none. */
export function worstSeverity(alerts: Alert[]): Severity | undefined {
  return alerts.reduce<Severity | undefined>(
    (worst, alert) =>
      worst === undefined || SEVERITY_ORDER.indexOf(alert.severity) > SEVERITY_ORDER.indexOf(worst)
        ? alert.severity
        : worst,
    undefined,
  );
}

/** Tile tone of a warning: moderate warns, severe and extreme are dangerous, minor is quiet. */
export function severityTone(severity: Severity | undefined): "warning" | "danger" | undefined {
  if (severity === "moderate") return "warning";
  if (severity === "severe" || severity === "extreme") return "danger";
  return undefined;
}

/** "STARKER REGEN" → "Starker Regen": the DWD names events in capitals. */
export function eventName(event: string): string {
  return event.toLowerCase().replace(/(^|\s)\S/gu, (start) => start.toUpperCase());
}

/** A temperature as a whole number; never "-0". */
export function roundTemperature(value: number): number {
  return Math.round(value) + 0;
}

/** The calendar date (`YYYY-MM-DD`) of an instant in a time zone. */
export function localDate(instant: Date, timeZone: string): string {
  return new Intl.DateTimeFormat("en-CA", {
    timeZone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(instant);
}

/** The date `days` after a `YYYY-MM-DD` date. */
export function addDays(date: string, days: number): string {
  const next = new Date(`${date}T00:00:00Z`);
  next.setUTCDate(next.getUTCDate() + days);
  return next.toISOString().slice(0, 10);
}

export type Validity =
  | { kind: "from"; at: string }
  | { kind: "until"; at: string }
  | { kind: "open" };

/** What a warning's validity says: not yet started (from), running (until), or unbounded. */
export function alertValidity(alert: Alert, now: Date): Validity {
  if (alert.onset && new Date(alert.onset).getTime() > now.getTime()) {
    return { kind: "from", at: alert.onset };
  }
  return alert.expires ? { kind: "until", at: alert.expires } : { kind: "open" };
}
