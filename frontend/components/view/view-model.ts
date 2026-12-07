// SPDX-License-Identifier: MIT
import { TILE_SIZE_ORDER, TILE_SIZES } from "@/components/ui";
import type { ModuleInstance, RegisteredModule, TileSize } from "@/module-sdk";
import { findModule } from "@/modules/registry";
import type { Layout, ViewItem } from "./queries";

/** Pure operations of the view editor (rule V5: one editor for both view kinds). */

/** The sizes a module offers that fit a grid of `columns`, smallest first. */
export function sizesOf(
  module: Pick<RegisteredModule, "sizes">,
  columns: number = MAX_COLUMNS,
): TileSize[] {
  return TILE_SIZE_ORDER.filter(
    (size) => module.sizes.includes(size) && TILE_SIZES[size].w <= columns,
  );
}

/** The size an item is shown in: its own if the module offers it, else the first one it offers. */
export function sizeIn(offered: readonly TileSize[], size: ViewItem["size"]): TileSize {
  return size && offered.includes(size) ? size : (offered[0] ?? "1x1");
}

/** The size a newly added instance starts with: 2x1 if the module offers it. */
export function startSize(module: Pick<RegisteredModule, "sizes">, columns: number): TileSize {
  return sizeIn(sizesOf(module, columns), "2x1");
}

/** Instances that may be added: enabled, available, known to the frontend, not yet in the view. */
export function addableInstances(
  instances: readonly ModuleInstance[],
  items: readonly ViewItem[],
): ModuleInstance[] {
  const used = new Set(items.map((item) => item.instance_id));
  return instances.filter(
    (instance) =>
      instance.enabled &&
      instance.available &&
      findModule(instance.module_type) &&
      !used.has(instance.id),
  );
}

/** The registered module of an instance that can be opened: enabled, available and known to the frontend. */
export function moduleOf(instance: ModuleInstance): RegisteredModule | undefined {
  return instance.enabled && instance.available ? findModule(instance.module_type) : undefined;
}

/** A widget that can be drawn: usable instance of a module the frontend has, in a size it offers. */
export interface Cell {
  instance: ModuleInstance;
  module: RegisteredModule;
  size: TileSize;
  /** Stored position on the grid. */
  col: number;
  row: number;
}

/**
 * Items that can be shown, in order. Disabled, unavailable or unknown instances are skipped; they
 * stay in the document (V2).
 */
export function cellsOf(
  items: readonly ViewItem[],
  instances: readonly ModuleInstance[],
  skipped: readonly string[] = [],
): Cell[] {
  const byId = new Map(instances.map((instance) => [instance.id, instance]));
  return items.flatMap((item) => {
    const instance = byId.get(item.instance_id);
    const module = instance ? findModule(instance.module_type) : undefined;
    if (!instance || !module || !instance.enabled || !instance.available) return [];
    if (skipped.includes(item.instance_id)) return [];
    return [
      { instance, module, size: sizeIn(sizesOf(module), item.size), col: item.col, row: item.row },
    ];
  });
}

/**
 * "Newly available" (V3, V6): created after the view was last saved. A view that was never
 * saved (`updatedAt` null) has nothing new.
 */
export function isNewlyAvailable(
  instance: ModuleInstance,
  updatedAt: string | null | undefined,
): boolean {
  return updatedAt ? Date.parse(instance.created_at) > Date.parse(updatedAt) : false;
}

/** Columns of the grid of each layout (the same as in the backend's `Layout::columns`). */
export const COLUMNS: Record<Layout, number> = { phone: 2, desktop: 4, kiosk: 4 };

/** The widest grid; the size picker draws its outlines on it. */
export const MAX_COLUMNS = Math.max(...Object.values(COLUMNS));

/** Width and height in cells of each size. */
export const CELLS: Record<TileSize, { w: number; h: number }> = TILE_SIZES;

/** A widget on the grid: its top-left cell and its extent. */
export interface Placed {
  id: string;
  size: TileSize;
  col: number;
  row: number;
  w: number;
  h: number;
}

/**
 * The size an item is shown in. A module the frontend knows decides (falling back to the smallest it
 * offers); for one it does not know (disabled, unavailable) the stored size stands, so the layout and
 * the backend's overlap check agree.
 */
export function shownSize(item: ViewItem, instance: ModuleInstance | undefined): TileSize {
  const module = instance ? findModule(instance.module_type) : undefined;
  return module ? sizeIn(sizesOf(module), item.size) : (item.size ?? "2x1");
}

class Occupancy {
  private readonly taken = new Set<string>();

  constructor(private readonly columns: number) {}

  fits(col: number, row: number, w: number, h: number): boolean {
    if (col < 0 || row < 0 || col + w > this.columns) return false;
    for (let dx = 0; dx < w; dx += 1)
      for (let dy = 0; dy < h; dy += 1) if (this.taken.has(`${col + dx},${row + dy}`)) return false;
    return true;
  }

  take(col: number, row: number, w: number, h: number): void {
    for (let dx = 0; dx < w; dx += 1)
      for (let dy = 0; dy < h; dy += 1) this.taken.add(`${col + dx},${row + dy}`);
  }
}

function place(item: { id: string; size: TileSize }, col: number, row: number): Placed {
  const { w, h } = CELLS[item.size];
  return { ...item, col, row, w, h };
}

/** Removes rows no widget covers: everything below moves up. */
function withoutEmptyRows(placed: readonly Placed[]): Placed[] {
  const used = new Set<number>();
  for (const widget of placed) for (let dy = 0; dy < widget.h; dy += 1) used.add(widget.row + dy);
  const rank = new Map([...used].sort((a, b) => a - b).map((row, index) => [row, index]));
  return placed.map((widget) => ({ ...widget, row: rank.get(widget.row) ?? widget.row }));
}

/**
 * Lays widgets out on a grid of `columns`, without empty rows. A widget with a position keeps it;
 * one that would overlap an earlier one, and every widget without a position (a newly added one),
 * goes to the first free spot in reading order, beginning at the last occupied row, so new widgets
 * come last. The result is in the order of `slots`.
 */
export function layoutOf(
  slots: readonly { id: string; size: TileSize; col?: number; row?: number }[],
  columns: number,
): Placed[] {
  const grid = new Occupancy(columns);
  const result = new Map<string, Placed>();
  let lastRow = 0;
  for (const slot of slots) {
    const { w, h } = CELLS[slot.size];
    if (slot.col === undefined || slot.row === undefined || !grid.fits(slot.col, slot.row, w, h))
      continue;
    grid.take(slot.col, slot.row, w, h);
    result.set(slot.id, place(slot, slot.col, slot.row));
    lastRow = Math.max(lastRow, slot.row);
  }
  let row = lastRow;
  let col = 0;
  for (const slot of slots) {
    if (result.has(slot.id)) continue;
    const { w, h } = CELLS[slot.size];
    while (!grid.fits(col, row, w, h)) {
      col += 1;
      if (col + w > columns) {
        col = 0;
        row += 1;
      }
    }
    grid.take(col, row, w, h);
    result.set(slot.id, place(slot, col, row));
    col += w;
  }
  return withoutEmptyRows(slots.flatMap((slot) => result.get(slot.id) ?? []));
}

/**
 * The items of a view of one layout as they stand on a grid of `columns`: unchanged when the
 * layout has that many, else (a tenant view on a phone) in reading order with every widget at most
 * as wide as the grid, laid out row by row.
 */
export function itemsAt(
  items: readonly ViewItem[],
  from: Layout,
  columns: number,
  instances: readonly ModuleInstance[],
): ViewItem[] {
  if (COLUMNS[from] === columns) return [...items];
  const byId = new Map(instances.map((instance) => [instance.id, instance]));
  const reading = [...items].sort((a, b) => a.row - b.row || a.col - b.col);
  const placed = layoutOf(
    reading.map((item) => {
      const size = shownSize(item, byId.get(item.instance_id));
      const { w, h } = CELLS[size];
      return { id: item.instance_id, size: `${Math.min(w, columns)}x${h}` as TileSize };
    }),
    columns,
  );
  return itemsOf(placed);
}

/** Rows below the lowest widget (at least one empty row to drop into). */
export function rowsOf(placed: readonly Placed[]): number {
  return placed.reduce((rows, widget) => Math.max(rows, widget.row + widget.h), 0);
}

function overlaps(a: Placed, b: Placed): boolean {
  return a.col < b.col + b.w && b.col < a.col + a.w && a.row < b.row + b.h && b.row < a.row + a.h;
}

/**
 * Puts a widget (optionally in a new size) at the wanted cell, clamped to the grid, and pushes the
 * widgets it would overlap down, like a phone's home screen: each of the others, in reading order,
 * moves down just far enough to be free; those that are not in the way stay. The widgets that are
 * pushed may push the ones below them in turn. Rows left empty close up. The result is in the order of `placed`.
 */
export function pushLayout(
  placed: readonly Placed[],
  columns: number,
  id: string,
  col: number,
  row: number,
  size?: TileSize,
): Placed[] {
  const current = placed.find((widget) => widget.id === id);
  if (!current) return [...placed];
  const next = size ?? current.size;
  const { w } = CELLS[next];
  const moved = place(
    { id, size: next },
    Math.min(Math.max(0, col), columns - w),
    Math.max(0, row),
  );
  const fixed: Placed[] = [moved];
  const result = new Map<string, Placed>([[id, moved]]);
  const others = placed
    .filter((widget) => widget.id !== id)
    .sort((a, b) => a.row - b.row || a.col - b.col);
  for (const other of others) {
    let candidate = other;
    while (fixed.some((widget) => overlaps(widget, candidate)))
      candidate = { ...candidate, row: candidate.row + 1 };
    fixed.push(candidate);
    result.set(other.id, candidate);
  }
  return withoutEmptyRows(placed.flatMap((widget) => result.get(widget.id) ?? []));
}

/** Moves a widget to the wanted cell; widgets in the way move down. */
export function moveTo(
  placed: readonly Placed[],
  columns: number,
  id: string,
  col: number,
  row: number,
): Placed[] {
  return pushLayout(placed, columns, id, col, row);
}

/** Changes the size of a widget in place; widgets it now overlaps move down. */
export function resizeTo(
  placed: readonly Placed[],
  columns: number,
  id: string,
  size: TileSize,
): Placed[] {
  const current = placed.find((widget) => widget.id === id);
  return current ? pushLayout(placed, columns, id, current.col, current.row, size) : [...placed];
}

/** The items of placed widgets, ordered by position. */
export function itemsOf(placed: readonly Placed[]): ViewItem[] {
  return placed
    .map((widget) => ({
      instance_id: widget.id,
      size: widget.size,
      col: widget.col,
      row: widget.row,
    }))
    .sort((a, b) => a.row - b.row || a.col - b.col);
}
