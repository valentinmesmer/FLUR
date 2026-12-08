// SPDX-License-Identifier: MIT
/**
 * Pure helpers of the admin views: occupancy and input rules. The server stays the
 * authority; these only shape what the UI offers.
 */
import type { components } from "@/lib/api/schema";

export type ResidentView = components["schemas"]["ResidentView"];

/** `YYYY-MM-DD` of an instant in a time zone (ISO dates compare as strings). */
export function dateInZone(instant: Date, timeZone: string): string {
  const parts = new Intl.DateTimeFormat("en-CA", {
    timeZone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).formatToParts(instant);
  const value = (type: string) => parts.find((part) => part.type === type)?.value ?? "";
  return `${value("year")}-${value("month")}-${value("day")}`;
}

/** E-mail or display name is never empty for a member, so the order is name, mail, id. */
export function displayNameOf(member: {
  display_name?: string | null;
  email?: string | null;
  user_id: string;
}): string {
  return member.display_name || member.email || member.user_id;
}

/** `occupies(r, d) = some stay with entry <= d and (exit is null or exit > d)` (rule B1/B2, E10). */
export function occupiesOn(resident: ResidentView, day: string): boolean {
  return resident.stays.some(
    (stay) => stay.entry_date <= day && (!stay.exit_date || stay.exit_date > day),
  );
}

/** Where a resident stands on `day`: living there, moving in later, or gone. */
export type ResidencyStatus = "active" | "upcoming" | "left";

export function residencyStatus(resident: ResidentView, day: string): ResidencyStatus {
  if (occupiesOn(resident, day)) return "active";
  return resident.stays.some((stay) => stay.entry_date > day) ? "upcoming" : "left";
}

/** The move-out day of the latest stay can be set while it is open or still in the future. */
export function canMoveOut(resident: ResidentView, day: string): boolean {
  const latest = resident.stays[resident.stays.length - 1];
  return !!latest && (!latest.exit_date || latest.exit_date > day);
}

/** A resident who is gone (no stay running or planned) can move in again (E10). */
export function canMoveInAgain(resident: ResidentView, day: string): boolean {
  return residencyStatus(resident, day) === "left";
}

/** A stay as the edit form holds it; an empty `exit_date` means "lives there". */
export type StayDraft = { entry_date: string; exit_date: string };

export type StaysProblem = "empty" | "missingEntry" | "beforeEntry" | "overlap";

/** Mirrors the server rule E6 so the form can say what is wrong; the server stays the authority. */
export function staysProblem(stays: StayDraft[]): StaysProblem | null {
  if (stays.length === 0) return "empty";
  if (stays.some((stay) => !stay.entry_date)) return "missingEntry";
  if (stays.some((stay) => stay.exit_date && stay.exit_date < stay.entry_date)) {
    return "beforeEntry";
  }
  const sorted = [...stays].sort((a, b) => a.entry_date.localeCompare(b.entry_date));
  const overlap = sorted.some((stay, index) => {
    const previous = sorted[index - 1];
    return previous !== undefined && (!previous.exit_date || previous.exit_date > stay.entry_date);
  });
  return overlap ? "overlap" : null;
}

const SLUG_MAX_LENGTH = 40;
const SLUG_TRANSLITERATIONS: Record<string, string> = { ä: "ae", ö: "oe", ü: "ue", ß: "ss" };

/**
 * Turns a free-text address into a flat slug (`/t/<slug>`): lowercase, umlauts transliterated,
 * other diacritics dropped, runs of anything else become one dash, at most 40 characters.
 */
export function slugify(input: string): string {
  return input
    .toLowerCase()
    .replace(/[äöüß]/g, (char) => SLUG_TRANSLITERATIONS[char] ?? char)
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, SLUG_MAX_LENGTH)
    .replace(/-+$/, "");
}

/** Audit action keys are `<area>.<entity>.<verb>`; catalog keys replace the dots. */
export function auditCatalogKey(action: string): string {
  return action.replaceAll(".", "_");
}

/** Full invitation link for the copy-once dialog (`invite_path` comes from the API). */
export function inviteLink(origin: string, invitePath: string): string {
  return `${origin}${invitePath}`;
}

/**
 * Residents an invitation or member link may still point to: living here on `today` and not yet
 * linked to an account (the server rejects a second link with `resident_already_linked`).
 * `current` is the link of the record being edited: it stays listed even if that resident
 * does not live here (any more or yet), see residents concept doc V1.
 */
export function linkableResidents(
  residents: readonly ResidentView[],
  members: readonly { resident_id?: string | null }[],
  today: string,
  current?: string | null,
): ResidentView[] {
  const linked = new Set(members.map((member) => member.resident_id).filter(Boolean));
  return residents.filter(
    (resident) =>
      resident.id === current || (occupiesOn(resident, today) && !linked.has(resident.id)),
  );
}

/**
 * Date-only values (`YYYY-MM-DD`, residency days) are shown as written: they are not
 * instants, so they are formatted in UTC to keep the day in every time zone.
 */
export function formatDay(day: string, locale: string): string {
  const date = new Date(`${day}T00:00:00Z`);
  if (Number.isNaN(date.getTime())) return "";
  return new Intl.DateTimeFormat(locale, { timeZone: "UTC", dateStyle: "medium" }).format(date);
}

/** IANA zones for a select; the current value stays selectable even if the runtime lacks it. */
export function timeZoneOptions(current?: string): string[] {
  const zones = Intl.supportedValuesOf("timeZone");
  if (!current || zones.includes(current)) return zones;
  return [current, ...zones];
}
