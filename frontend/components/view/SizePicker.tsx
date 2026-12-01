// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { useId, useState } from "react";
import { cn } from "@/components/ui";
import type { TileSize } from "@/module-sdk";
import { CELLS, GRID_COLUMNS } from "./view-model";

/** Rows of the picker: the tallest size there is. */
const ROWS = Math.max(...Object.values(CELLS).map((cell) => cell.h));

export interface SizePickerProps {
  /** The sizes the module offers (never empty). */
  sizes: readonly TileSize[];
  value: TileSize;
  onChange: (size: TileSize) => void;
}

/**
 * Picks one of the sizes a module offers on a small grid of the home screen's cells: the cell you
 * press is the bottom-right corner of the widget, so "3 × 2" is the third cell of the second row.
 * The area the choice would cover is shaded and named below, also while hovering; the current
 * size is filled. Cells no size of the module ends in are dimmed. A module with a single size shows it without a choice.
 */
export function SizePicker({ sizes, value, onChange }: SizePickerProps) {
  const t = useTranslations("views.size");
  const name = useId();
  const [hover, setHover] = useState<TileSize | null>(null);
  const shown = CELLS[hover ?? value];
  const cells = Array.from({ length: ROWS * GRID_COLUMNS }, (_, index) => ({
    w: (index % GRID_COLUMNS) + 1,
    h: Math.floor(index / GRID_COLUMNS) + 1,
  }));
  return (
    <fieldset className="flex flex-col items-center gap-2" onPointerLeave={() => setHover(null)}>
      <legend className="sr-only">{t("label")}</legend>
      <div
        className="grid gap-1"
        style={{ gridTemplateColumns: `repeat(${GRID_COLUMNS}, 2.5rem)` }}
      >
        {cells.map(({ w, h }) => {
          const size = `${w}x${h}` as TileSize;
          const covered = w <= shown.w && h <= shown.h;
          const base = cn(
            "h-10 rounded-xs border",
            covered ? "border-accent bg-accent-soft" : "border-border bg-surface-sunken",
          );
          if (!sizes.includes(size)) {
            return <span key={size} aria-hidden="true" className={cn(base, "opacity-30")} />;
          }
          return (
            <label
              key={size}
              title={t(size)}
              className={cn(
                base,
                "cursor-pointer has-checked:bg-accent has-focus-visible:outline-2 has-disabled:cursor-default",
              )}
              onPointerEnter={() => setHover(size)}
            >
              <input
                type="radio"
                name={name}
                className="sr-only"
                checked={size === value}
                disabled={sizes.length === 1}
                onChange={() => onChange(size)}
              />
              <span className="sr-only">{t(size)}</span>
            </label>
          );
        })}
      </div>
      <p aria-hidden="true" className="text-md text-text-muted">
        {t(hover ?? value)}
      </p>
    </fieldset>
  );
}
