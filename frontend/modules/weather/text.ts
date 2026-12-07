// SPDX-License-Identifier: MIT
"use client";

import { useFormat, useModuleTranslations } from "@/module-sdk";
import {
  type Alert,
  addDays,
  alertValidity,
  type Condition,
  eventName,
  localDate,
  type Outlook,
  roundTemperature,
} from "./forecast";

/**
 * The words of the weather module: tile and detail view say the same things the same way
 * (temperatures, days, warning validity, the outlook).
 */
export function useWeatherText() {
  const t = useModuleTranslations();
  const format = useFormat();
  const clock = (at: string) => format.time(at, { hour: "2-digit", minute: "2-digit" });
  const hour = (at: string) => format.time(at, { hour: "numeric" });
  const sameDay = (at: string, now: Date) =>
    localDate(new Date(at), format.timeZone) === localDate(now, format.timeZone);
  const dayName = (date: string, now: Date, long = false) => {
    const today = localDate(now, format.timeZone);
    if (date === today) return t("day.today");
    if (date === addDays(today, 1)) return t("day.tomorrow");
    // A calendar date, not an instant: format it in UTC so no zone shifts it.
    return long
      ? format.date(date, { weekday: "long", day: "numeric", month: "long", timeZone: "UTC" })
      : format.date(date, { weekday: "short", timeZone: "UTC" });
  };
  const weekday = (at: string) => format.date(at, { weekday: "short" });

  return {
    t,
    format,
    clock,
    hour,
    dayName,
    condition: (condition: Condition) => t(`condition.${condition}`),
    temperature: (value: number) => format.number(roundTemperature(value)),
    millimetres: (value: number) =>
      t("unit.mm", { value: format.number(value, { maximumFractionDigits: 1 }) }),
    event: (alert: Alert) => eventName(alert.event),
    /** "bis 15:00", "bis Mo. 15:00", "ab 11:00": when the warning applies. */
    validity: (alert: Alert, now: Date) => {
      const validity = alertValidity(alert, now);
      if (validity.kind === "open") return t("alert.open");
      const time = clock(validity.at);
      const key = validity.kind === "from" ? "alert.from" : "alert.until";
      return sameDay(validity.at, now)
        ? t(key, { when: time })
        : t(key, { when: `${weekday(validity.at)} ${time}` });
    },
    /** The outlook in a few words: "Regen ab 17 Uhr", "Schnee bis 15 Uhr"; absent when dry. */
    outlook: (outlook: Outlook) => {
      if (outlook.kind === "dry") return undefined;
      const what = outlook.snow ? "snow" : "rain";
      if (outlook.kind === "from") return t(`outlook.${what}From`, { time: hour(outlook.at) });
      return outlook.until
        ? t(`outlook.${what}Until`, { time: hour(outlook.until) })
        : t(`outlook.${what}Now`);
    },
  };
}
