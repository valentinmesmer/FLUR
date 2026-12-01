// SPDX-License-Identifier: MIT
"use client";

import { cn } from "@/components/ui";

/** A horizontal bar for a share in percent; more than 100 % fills the bar. */
export function ShareBar({ percent, label }: { percent: number | null; label: string }) {
  const value = percent ?? 0;
  return (
    <div
      role="img"
      aria-label={`${label}: ${Math.round(value)} %`}
      className="h-3 overflow-hidden rounded-sm bg-surface-sunken"
    >
      <div
        className="h-full bg-accent"
        style={{ width: `${Math.min(100, Math.max(0, value))}%` }}
      />
    </div>
  );
}

export interface Column {
  count: number;
  /** Text under the column; leave out to skip it. */
  label?: string;
  /** Fill of the column (a design token class). */
  tone: string;
  /** Read out by assistive technology. */
  title: string;
}

/** Vertical columns that share one scale; the count stands above each column. */
export function ColumnChart({ columns, label }: { columns: readonly Column[]; label: string }) {
  const max = Math.max(1, ...columns.map((column) => column.count));
  return (
    <div role="img" aria-label={label} className="flex items-end gap-px">
      {columns.map((column, index) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: the position is the identity (hour, day)
          key={index}
          title={column.title}
          className="flex min-w-0 flex-1 flex-col items-center gap-1"
        >
          <span
            className={cn(
              "text-xs tabular-nums",
              column.count > 0 ? "text-text" : "text-text-muted",
            )}
          >
            {column.count}
          </span>
          <div className="flex h-24 w-full items-end overflow-hidden rounded-sm bg-surface-sunken">
            <div
              className={cn("w-full", column.tone)}
              style={{ height: `${(column.count / max) * 100}%` }}
            />
          </div>
          <span className="h-4 text-xs text-text-muted">{column.label ?? ""}</span>
        </div>
      ))}
    </div>
  );
}
