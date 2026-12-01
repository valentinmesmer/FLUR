// SPDX-License-Identifier: MIT

/** Locale used when `FLUR_LOCALES` is unset. v1 ships German only. */
export const DEFAULT_LOCALES = ["de"] as const;

/** Core message areas: `messages/<locale>/<area>.json`. */
export const MESSAGE_AREAS = [
  "common",
  "auth",
  "shell",
  "me",
  "dashboard",
  "modules",
  "views",
  "profile",
  "admin",
  "platform",
  "kiosk",
  "errors",
  "invite",
  "ui",
] as const;

export type MessageArea = (typeof MESSAGE_AREAS)[number];

/**
 * Parses `FLUR_LOCALES` (comma-separated). Empty or missing -> default.
 * Entries are trimmed, lower-cased and de-duplicated; order is kept (first = fallback).
 */
export function parseEnabledLocales(value: string | undefined): string[] {
  const parsed = (value ?? "")
    .split(",")
    .map((entry) => entry.trim().toLowerCase())
    .filter((entry) => entry.length > 0);
  const unique = [...new Set(parsed)];
  return unique.length > 0 ? unique : [...DEFAULT_LOCALES];
}

export function enabledLocales(): string[] {
  return parseEnabledLocales(process.env.FLUR_LOCALES);
}
