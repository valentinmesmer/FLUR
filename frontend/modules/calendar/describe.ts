// SPDX-License-Identifier: MIT
import { Cake, ListChecks, type LucideIcon, Plane } from "lucide-react";
import { useFormat, useModuleTranslations } from "@/module-sdk";
import type { Kind } from "./config";
import type { Entry } from "./entries";

/** The icon of a kind; the one place that knows how a kind looks. */
export const KIND_ICON: Record<Kind, LucideIcon> = {
  todo: ListChecks,
  birthday: Cake,
  absence: Plane,
};

/** Words for entries: what a row says and the muted line below it. */
export function useDescribe() {
  const t = useModuleTranslations();
  const { date } = useFormat();

  /** `Mi., 18.11.` for a `YYYY-MM-DD` day of the flat. */
  const short = (day: string) =>
    date(`${day}T12:00:00Z`, {
      weekday: "short",
      day: "numeric",
      month: "numeric",
      timeZone: "UTC",
    });
  /** `Mi., 18. November`, the heading of a day. */
  const heading = (day: string) =>
    date(`${day}T12:00:00Z`, { weekday: "short", day: "numeric", month: "long", timeZone: "UTC" });

  const who = (entry: Entry) => entry.resident_name ?? "";

  /** `Wöchentlich · bis Do. 26.11.` for the rule of a series. */
  const repeat = (rule: NonNullable<Entry["recurrence"]>) =>
    [
      t(`repeat.${rule.frequency}`, { interval: rule.interval }),
      rule.until ? t("entry.until", { date: short(rule.until) }) : undefined,
    ]
      .filter(Boolean)
      .join(" · ");

  const primary = (entry: Entry): string => {
    switch (entry.kind) {
      case "todo":
        return entry.title ?? "";
      case "birthday":
        return t("entry.birthday", { name: who(entry) });
      case "absence":
        return t("entry.absence", { name: who(entry) });
    }
  };

  /**
   * The muted detail of a row, the same in widget and tile. `dated` rows (overdue todos, listed
   * away from their own day) lead it with that day: `Mo., 23.11. · Alle 3 Tage`.
   */
  const secondary = (entry: Entry, dated: boolean): string | undefined => {
    const parts: (string | undefined)[] = [dated ? short(entry.starts_on) : undefined];
    switch (entry.kind) {
      case "todo":
        parts.push(entry.recurrence ? repeat(entry.recurrence) : undefined);
        parts.push(entry.done_on ? t("entry.doneOn", { date: short(entry.done_on) }) : undefined);
        break;
      case "birthday":
        parts.push(entry.age ? t("entry.turns", { age: entry.age }) : undefined);
        break;
      case "absence":
        parts.push(entry.title ?? undefined);
        parts.push(
          entry.ends_on !== entry.starts_on
            ? t("entry.until", { date: short(entry.ends_on) })
            : undefined,
        );
        break;
    }
    const text = parts.filter(Boolean).join(" · ");
    return text === "" ? undefined : text;
  };

  return { short, heading, primary, secondary, repeat };
}
