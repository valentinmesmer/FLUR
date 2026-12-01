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
