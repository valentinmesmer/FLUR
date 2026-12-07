// SPDX-License-Identifier: MIT
import type { useFormatter } from "next-intl";

/** "Montag, 7. Dezember, 14:56:07": the line above the home screen, in the flat's time zone. */
export function dateLine(
  format: ReturnType<typeof useFormatter>,
  now: Date,
  timeZone: string | undefined,
): string {
  const day = format.dateTime(now, { weekday: "long", day: "numeric", month: "long", timeZone });
  const time = format.dateTime(now, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    timeZone,
  });
  return `${day}, ${time}`;
}
