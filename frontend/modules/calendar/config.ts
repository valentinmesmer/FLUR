// SPDX-License-Identifier: MIT

/** The kinds of entries a calendar can show (backend `Kind`). */
export const KINDS = ["todo", "birthday", "absence"] as const;
export type Kind = (typeof KINDS)[number];

/** Fields of the calendar config (backend `Config`); a stored config may omit them. */
export interface CalendarConfig extends Record<string, unknown> {
  kinds?: Kind[];
}
