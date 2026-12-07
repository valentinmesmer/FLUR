// SPDX-License-Identifier: MIT
import type { Period, Section } from "./config";

/** Answer of `GET /report` (nothing is stored, the server computes it for every request). */
export interface Report {
  today: string;
  period: Period;
  from: string;
  to: string;
  sections: Section[];
  absences: boolean;
  moved_out: boolean;
  summary: { assigned: number; done: number; quota: number | null };
  participation: Array<{
    resident_id: string;
    name: string;
    moved_out: boolean;
    assigned: number;
    done: number;
    absent: number;
    quota: number | null;
  }> | null;
  tasks: Array<{
    task_key: string;
    name: string;
    assigned: number;
    done: number;
    absent: number;
    quota: number | null;
  }> | null;
  hours: { total: number; counts: number[] } | null;
  delay: { total: number; round_days: number; counts: number[] } | null;
}

export function reportPath(period: Period, absences: boolean): string {
  return `/report?period=${period}&absences=${absences}`;
}

type ParticipationRow = NonNullable<Report["participation"]>[number];

/**
 * What the tile shows. With participation: the actor's own row (`own` = their resident id), and
 * without one (a kiosk, a user without a linked resident) the plain average of all residents'
 * quotas and no list. Without participation: the overall quota.
 */
export function tileQuota(
  report: Report,
  own: string | null,
): { quota: number | null; rows?: ParticipationRow[] } {
  const residents = report.participation;
  if (!residents) return { quota: report.summary.quota };
  if (own !== null) {
    const row = residents.find((entry) => entry.resident_id === own);
    return { quota: row?.quota ?? null, rows: row ? [row] : [] };
  }
  const quotas = residents.flatMap((entry) => (entry.quota === null ? [] : [entry.quota]));
  const quota = quotas.length === 0 ? null : quotas.reduce((a, b) => a + b, 0) / quotas.length;
  return { quota };
}
