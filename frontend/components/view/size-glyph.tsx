// SPDX-License-Identifier: MIT
import { cn } from "@/components/ui";
import type { TileSize } from "@/module-sdk";
import { CELLS } from "./view-model";

/** Edge of one grid cell in the outline: a quarter of a cell in the compact one, which sits in a widget block. */
const CELL_REM = 1.25;
const CELL_REM_COMPACT = 0.5;

/** To-scale outline of a widget size, like the size picker of a phone's widget gallery. */
export function SizeGlyph({
  size,
  compact = false,
  className,
}: {
  size: TileSize;
  compact?: boolean;
  className?: string;
}) {
  const { w, h } = CELLS[size];
  const cell = compact ? CELL_REM_COMPACT : CELL_REM;
  return (
    <span
      aria-hidden="true"
      style={{ width: `${w * cell}rem`, height: `${h * cell}rem` }}
      className={cn(
        "inline-block shrink-0 rounded-xs border border-border-strong bg-surface-sunken",
        className,
      )}
    />
  );
}
