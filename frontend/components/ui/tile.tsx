// SPDX-License-Identifier: MIT
"use client";

import {
  createContext,
  type ReactNode,
  useContext,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { cn } from "./cn";
import { Checkbox } from "./inputs";
import { SkeletonText } from "./skeleton";
import { TILE_SIZES, type TileSize } from "./tile-sizes";

/*
 * The one tile renderer (concept: tiles.md). A module hands over what it knows (figure, summary,
 * lines); the size picks the detail, the measured space picks how many lines fit and in how many
 * columns.
 */

const TileSizeContext = createContext<TileSize>("2x1");

/** Set by the host around a module's tile; modules never read or pass the size (rule TL1). */
export function TileSizeProvider({ size, children }: { size: TileSize; children: ReactNode }) {
  return <TileSizeContext.Provider value={size}>{children}</TileSizeContext.Provider>;
}

/** The size the surrounding host renders the tile in. */
export function useTileSize(): TileSize {
  return useContext(TileSizeContext);
}

/** What a size shows (rule TL3); pure, the table of tiles.md. */
export interface TileDetail {
  /** `1x1`: the figure alone. */
  glance: boolean;
  /** Lines show their `secondary` part (two cells wide and more). */
  secondary: boolean;
  /** Lines are grouped under headings (two cells wide and two high). */
  grouped: boolean;
  /** Most list columns the size may flow into; the width decides how many it gets. */
  maxColumns: number;
  /** Rows per column where nothing can be measured (server render, tests). */
  fallbackRows: number;
}

export function tileDetail(size: TileSize): TileDetail {
  const { w, h } = TILE_SIZES[size];
  return {
    glance: w === 1 && h === 1,
    secondary: w >= 2,
    grouped: w >= 2 && h === 2,
    maxColumns: w >= 3 ? w - 1 : 1,
    fallbackRows: h === 1 ? 3 : 8,
  };
}

/** The shapes a scene is made for (rule TL18): one high and wide, one wide and two high, and the blocks from `2x2`. */
export type TileSceneShape = "row" | "column" | "block";

/** Which scene a size shows; `1x1` has none (it shows the figure). */
export function tileSceneShape(size: TileSize): TileSceneShape | null {
  const { w, h } = TILE_SIZES[size];
  if (w === 1 && h === 1) return null;
  if (h === 1) return "row";
  return w === 1 ? "column" : "block";
}

/**
 * A module's own picture of its tile for the larger size classes (rule TL18), for content that is
 * no list (a weather forecast): the kit picks the scene by shape, so the module still never
 * reads the size. Each scene fills the body and must clip what does not fit (it cannot be measured
 * by the kit). `1x1` always shows the figure.
 */
export interface TileScenes {
  /** `2x1`, `3x1`, `4x1`. */
  row?: ReactNode;
  /** `1x2`. */
  column?: ReactNode;
  /** `2x2`, `3x2`, `4x2`. */
  block?: ReactNode;
}

/** Colour of the figure value; `accent` for live data, `muted` for less certain values (always with words or form). */
const TONE = {
  default: "text-text",
  accent: "text-accent",
  muted: "text-text-muted",
  warning: "text-warning",
  danger: "text-danger",
} as const;

/** The one key fact of a tile (rule TL2). */
export interface TileFigure {
  /** Digits only: a count, a time, a percentage. Words go to `unit` or `caption`. */
  value: ReactNode;
  /** Unit after the value, smaller ("Min", "%"). */
  unit?: string;
  /** What the value means, muted below it. */
  caption?: string;
  /** Short mark before the value, e.g. a line badge. */
  lead?: ReactNode;
  tone?: keyof typeof TONE;
}

/** One text row of the list; every part truncates. */
export interface TileLine {
  key: string;
  /** The name of the row. */
  primary: ReactNode;
  /** Short fixed mark before it: a badge, a day. */
  lead?: ReactNode;
  /** A `TileToggle` in the place of the lead: the one control a tile may hold (TL17). */
  toggle?: ReactNode;
  /** Muted context after the name; only from two cells wide. */
  secondary?: ReactNode;
  /** Right-aligned status or time. */
  trailing?: ReactNode;
  /** Struck through (cancelled). */
  struck?: boolean;
  /** Short heading the row is grouped under in the two-high sizes from two cells wide (TL6). */
  group?: string;
  /** The `lead` only says what the group heading says ("morgen" under "Morgen"): hidden where headings show (TL15). */
  leadIsGroup?: boolean;
}

export interface TileToggleProps {
  checked: boolean;
  /** Says what a tap does ("Müll als erledigt markieren"). */
  label: string;
  disabled?: boolean;
  /** Something is late: a thicker warning border; say how late in `label` and `secondary`. */
  warning?: boolean;
  onToggle: () => void;
}

/**
 * The checkbox of a line (`TileLine.toggle`): ticks without opening the module (TL17). Its touch
 * area is larger than the box and, by the negative margin, does not make the row higher.
 */
export function TileToggle({ checked, label, disabled, warning, onToggle }: TileToggleProps) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: wraps the checkbox to enlarge its touch area
    <label className="pointer-events-auto -my-3 flex h-control w-8 items-center justify-center">
      <Checkbox
        aria-label={label}
        checked={checked}
        disabled={disabled}
        className={warning && !checked ? "border-2 border-warning" : undefined}
        onCheckedChange={onToggle}
      />
    </label>
  );
}

/** How groups share the rows: equally (`share`) or in order, earlier groups first (`order`; TL12, TL13). */
export type TileGroupFill = "share" | "order";

export interface TileContentProps {
  /** Muted top line: the instance name. */
  label: string;
  /** The key fact, shown at `1x1` and by figure-only tiles; required once there is data. */
  figure?: TileFigure;
  /** The key fact in a few words, right in the header of every size above `1x1` (TL4). */
  summary?: string;
  /** Up to two short muted lines next to the figure of a figure-only tile above `1x1`. */
  facts?: readonly string[];
  /** The list; omit it for a figure-only tile (the clock). */
  lines?: readonly TileLine[];
  /**
   * `share` (default): groups divide the rows equally. `order`: groups are time-ordered; the first
   * fills the rows, later ones get what is left, and sizes without groups show the first group only.
   */
  groupFill?: TileGroupFill;
  /** The module's own layout per shape instead of the list (TL18); `1x1` keeps the figure. */
  scenes?: TileScenes;
  /** Skeleton instead of the content. */
  loading?: boolean;
  /** One muted sentence instead of the content: empty or unreachable. */
  message?: string;
}

/** A row of a fitted column: a group heading or a line. */
export type TileSlot = { kind: "heading"; group: string } | { kind: "line"; line: TileLine };

export interface FitLinesInput {
  lines: readonly TileLine[];
  /** Whether groups get headings. */
  grouped: boolean;
  columns: number;
  /** Rows (headings and lines alike) that fit into one column. */
  capacity: number;
  /** Default `share`. */
  groupFill?: TileGroupFill;
}

/** The lines of the first group (in order mode the only ones the ungrouped sizes show). */
function firstGroup(lines: readonly TileLine[]): TileLine[] {
  const first = lines[0]?.group;
  return lines.filter((line) => line.group === first);
}

/**
 * Order mode (TL12): groups in order of first appearance flow through the columns. A group that
 * does not fully fit the rest of a column moves to the next one (if there is one and the column is
 * not empty); in the last column, or in an empty one, it is cut. Without room for its heading and
 * one line, it and everything after it are left out.
 */
function fitOrdered(
  lines: readonly TileLine[],
  columns: number,
  capacity: number,
  result: TileSlot[][],
) {
  const groups = new Map<string, TileLine[]>();
  for (const line of lines) {
    const key = line.group ?? "";
    const members = groups.get(key);
    if (members) members.push(line);
    else groups.set(key, [line]);
  }
  let column = 0;
  let left = capacity;
  for (const [group, members] of groups) {
    const head = group ? 1 : 0;
    while (head + members.length > left && column < columns - 1 && left < capacity) {
      column += 1;
      left = capacity;
    }
    while (head + 1 > left && column < columns - 1) {
      column += 1;
      left = capacity;
    }
    const count = Math.min(members.length, left - head);
    if (count < 1) return;
    const slots = result[column];
    if (!slots) return;
    if (group) slots.push({ kind: "heading", group });
    for (const line of members.slice(0, count)) slots.push({ kind: "line", line });
    left -= head + count;
  }
}

/**
 * Lays lines into columns (rules TL5, TL6, TL8, TL12, TL13). Flat (also grouped lines that name no
 * group): in order, top to bottom, left column first, spread evenly over the columns when they all
 * fit (with `order`: the first group's lines only).
 * Grouped: groups in order of first appearance, dealt to the columns in turn; a column's rows are
 * shared equally between its groups (at least one line each, unused share to the others), a group
 * that cannot show one line is left out.
 */
export function fitLines({
  lines,
  grouped,
  columns,
  capacity,
  groupFill = "share",
}: FitLinesInput): TileSlot[][] {
  const result: TileSlot[][] = Array.from({ length: columns }, () => []);
  if (capacity <= 0) return result;
  const ordered = groupFill === "order";
  if (!grouped || lines.every((line) => !line.group)) {
    const flat = ordered ? firstGroup(lines) : lines;
    const rows = Math.max(1, Math.min(capacity, Math.ceil(flat.length / columns)));
    flat.slice(0, rows * columns).forEach((line, index) => {
      result[Math.floor(index / rows)]?.push({ kind: "line", line });
    });
    return result;
  }
  if (ordered) {
    fitOrdered(lines, columns, capacity, result);
    return result;
  }

  const groups = new Map<string, TileLine[]>();
  for (const line of lines) {
    const key = line.group ?? "";
    const members = groups.get(key);
    if (members) members.push(line);
    else groups.set(key, [line]);
  }
  const dealt: Array<Array<{ group: string; lines: TileLine[] }>> = result.map(() => []);
  [...groups.entries()].forEach(([group, members], index) => {
    dealt[index % columns]?.push({ group, lines: members });
  });

  dealt.forEach((column, index) => {
    let left = capacity;
    const admitted: Array<{ group: string; lines: TileLine[]; count: number }> = [];
    for (const entry of column) {
      const cost = (entry.group ? 1 : 0) + 1;
      if (cost > left) continue;
      admitted.push({ ...entry, count: 1 });
      left -= cost;
    }
    let grew = true;
    while (left > 0 && grew) {
      grew = false;
      for (const entry of admitted) {
        if (left > 0 && entry.count < entry.lines.length) {
          entry.count += 1;
          left -= 1;
          grew = true;
        }
      }
    }
    const slots = result[index];
    if (!slots) return;
    for (const entry of admitted) {
      if (entry.group) slots.push({ kind: "heading", group: entry.group });
      for (const line of entry.lines.slice(0, entry.count)) slots.push({ kind: "line", line });
    }
  });
  return result;
}

/** Upper bound of lines measured at once; no tile is taller. */
const MAX_MEASURED = 40;

/** Narrowest list column (rem); a wide tile gets as many columns as fit, up to its size's limit (TL5). */
const COLUMN_REM = 22;

/** The figure value shrinks to fit its width, down to this share of `text-display` (TL2). */
const MIN_FIGURE_SCALE = 0.5;

interface Space {
  capacity: number;
  columns: number;
}

const COLUMN_CLASS = { 1: undefined, 2: "grid-cols-2", 3: "grid-cols-3" } as const;

/** The value in `text-display`, scaled down until it fits the width (like `minimumScaleFactor`). */
function FigureValue({ figure }: { figure: TileFigure }) {
  const tone = TONE[figure.tone ?? "default"];
  const boxRef = useRef<HTMLParagraphElement>(null);
  const valueRef = useRef<HTMLSpanElement>(null);
  const [scale, setScale] = useState(1);

  useLayoutEffect(() => {
    const box = boxRef.current;
    const value = valueRef.current;
    if (!box || !value || typeof ResizeObserver === "undefined") return;
    const shrink = () => {
      if (box.clientWidth === 0) return;
      setScale((current) => {
        const natural = value.scrollWidth / current;
        const other = box.scrollWidth - value.scrollWidth;
        const room = box.clientWidth - other;
        const next = Math.max(MIN_FIGURE_SCALE, Math.min(1, room / natural));
        return Math.abs(next - current) < 0.01 ? current : next;
      });
    };
    shrink();
    const observer = new ResizeObserver(shrink);
    observer.observe(box);
    return () => observer.disconnect();
  });

  return (
    <p
      ref={boxRef}
      className="flex min-w-0 items-baseline gap-2 overflow-hidden whitespace-nowrap text-display"
    >
      {figure.lead ? <span className="shrink-0 self-center text-md">{figure.lead}</span> : null}
      <span
        ref={valueRef}
        className={cn("font-semibold tabular-nums", tone)}
        style={scale < 1 ? { fontSize: `${scale}em` } : undefined}
      >
        {figure.value}
      </span>
      {figure.unit ? (
        <span className={cn("shrink-0 text-2xl font-semibold", tone)}>{figure.unit}</span>
      ) : null}
    </p>
  );
}

function Figure({ figure }: { figure: TileFigure }) {
  return (
    <div className="min-w-0">
      <FigureValue figure={figure} />
      {figure.caption ? <p className="truncate text-md text-text-muted">{figure.caption}</p> : null}
    </div>
  );
}

function Facts({ facts, className }: { facts?: readonly string[]; className?: string }) {
  if (!facts || facts.length === 0) return null;
  return (
    <div className={cn("flex min-w-0 flex-col", className)}>
      {facts.slice(0, 2).map((fact) => (
        <p key={fact} className="truncate text-md text-text-muted">
          {fact}
        </p>
      ))}
    </div>
  );
}

/** A lead the module marked as repeating its group heading, in a size that shows headings (TL15). */
export function leadRepeatsGroup(line: TileLine, grouped: boolean): boolean {
  return grouped && line.leadIsGroup === true && line.group !== undefined;
}

/**
 * A list column is one grid of lead, name and trailing (TL16): every row is a subgrid row, so the
 * leads of a column share one width and the names start flush. A row without a (visible) lead
 * starts its name at the left edge, one without trailing runs it to the right edge.
 */
const COLUMN_GRID = "grid grid-cols-tile gap-x-3 gap-y-2";

function Row({
  line,
  secondary,
  grouped,
  wrap,
}: {
  line: TileLine;
  secondary: boolean;
  grouped: boolean;
  /** The name may take up to three lines and nothing trails (TL17). */
  wrap: boolean;
}) {
  const text = line.lead && !leadRepeatsGroup(line, grouped);
  const lead = line.toggle || text;
  const trailing = wrap ? undefined : line.trailing;
  return (
    <li className="col-span-full grid grid-cols-subgrid items-center">
      {line.toggle ? (
        <span className="flex">{line.toggle}</span>
      ) : text ? (
        <span className="truncate text-sm tabular-nums text-text-muted sm:text-md">
          {line.lead}
        </span>
      ) : null}
      <span
        className={cn(
          "min-w-0 text-md text-text",
          wrap ? "line-clamp-3 hyphens-auto wrap-break-word" : "truncate sm:text-lg",
          lead ? "col-start-2" : "col-start-1",
          trailing ? "col-end-3" : "col-end-4",
          line.struck && "line-through",
        )}
      >
        {line.primary}
        {secondary && line.secondary ? (
          <span className="ml-2 text-sm text-text-muted sm:text-md">{line.secondary}</span>
        ) : null}
      </span>
      {trailing ? (
        <span className="col-start-3 justify-self-end text-md font-semibold tabular-nums text-text sm:text-lg">
          {line.trailing}
        </span>
      ) : null}
    </li>
  );
}

function Heading({ group }: { group: string }) {
  return (
    <li className="col-span-full truncate border-t border-border text-sm leading-6 font-semibold text-text-muted first:border-t-0 sm:leading-7">
      {group}
    </li>
  );
}

/** The list region: as many rows as fit, in as many columns as the width allows (TL5, TL6). */
function List({
  label,
  lines,
  detail,
  groupFill,
}: {
  label: string;
  lines: readonly TileLine[];
  detail: TileDetail;
  groupFill: TileGroupFill;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const probeRef = useRef<HTMLUListElement>(null);
  const [space, setSpace] = useState<Space | null>(null);
  const { maxColumns, grouped, secondary, fallbackRows } = detail;
  // One cell wide (no `secondary`) and something to tick: the names must stay readable (TL17).
  const wrap = !secondary && lines.some((line) => line.toggle);

  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box || typeof ResizeObserver === "undefined") return;
    const measure = () => {
      if (box.clientWidth === 0) return;
      let capacity = fallbackRows;
      let columns = 1;
      const probe = probeRef.current;
      if (probe) {
        const style = getComputedStyle(box.firstElementChild ?? box);
        const columnGap = Number.parseFloat(style.columnGap) || 0;
        const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
        const heights = Array.from(probe.children, (row) => (row as HTMLElement).offsetHeight);
        const rowHeight = Math.max(1, ...heights);
        const gap = Number.parseFloat(getComputedStyle(probe).rowGap) || 0;
        capacity = Math.max(1, Math.floor((box.clientHeight + gap) / (rowHeight + gap)));
        const fitting = Math.floor((box.clientWidth + columnGap) / (COLUMN_REM * rem + columnGap));
        columns = Math.max(1, Math.min(maxColumns, fitting));
      }
      setSpace((previous) =>
        previous?.capacity === capacity && previous.columns === columns
          ? previous
          : { capacity, columns },
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    return () => observer.disconnect();
  });

  // A column that stays empty takes no width: the filled ones share the whole tile.
  const fitted = fitLines({
    lines,
    grouped,
    columns: space?.columns ?? 1,
    capacity: space?.capacity ?? fallbackRows,
    groupFill,
  }).filter((slots) => slots.length > 0);
  const columns = fitted.length;
  return (
    <div ref={boxRef} className="relative min-h-0 min-w-0 flex-1 overflow-hidden">
      <div className={cn("grid gap-x-8", COLUMN_CLASS[columns as keyof typeof COLUMN_CLASS])}>
        {fitted.map((slots, index) => (
          // Columns are positional and never reorder.
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed positions
          <ul key={index} className={cn(COLUMN_GRID, "min-w-0")}>
            {slots.map((slot) =>
              slot.kind === "heading" ? (
                <Heading key={`heading-${slot.group}`} group={slot.group} />
              ) : (
                <Row
                  key={slot.line.key}
                  line={slot.line}
                  secondary={secondary}
                  grouped={grouped}
                  wrap={wrap}
                />
              ),
            )}
          </ul>
        ))}
      </div>
      {space ? (
        // Only once the tile has a layout: measures the row height, out of sight.
        <ul
          ref={probeRef}
          aria-hidden="true"
          inert
          className={cn(COLUMN_GRID, "pointer-events-none invisible absolute inset-x-0 top-0")}
        >
          {/* A first and a later heading: only later ones carry the hairline, so both are measured. */}
          <Heading group={label} />
          <Heading group={label} />
          {lines.slice(0, MAX_MEASURED).map((line) => (
            <Row key={line.key} line={line} secondary={secondary} grouped={false} wrap={wrap} />
          ))}
        </ul>
      ) : null}
    </div>
  );
}

/** A tile without list (the clock): facts beside the figure one cell high, below it two high. */
function FigureOnly({
  size,
  figure,
  facts,
}: {
  size: TileSize;
  figure: TileFigure;
  facts?: readonly string[];
}) {
  const { w, h } = TILE_SIZES[size];
  if (w === 1 && h === 1) return <Figure figure={figure} />;
  const oneHigh = h === 1;
  return (
    <div
      className={cn(
        "flex min-h-0 flex-1 gap-4",
        oneHigh ? "items-center justify-between" : "flex-col justify-center",
      )}
    >
      <Figure figure={figure} />
      <Facts facts={facts} className={oneHigh ? "shrink-0 text-right" : undefined} />
    </div>
  );
}

/**
 * Content root of a home-screen tile (concept: tiles.md): the label line with the summary, then
 * the figure at `1x1` or the list in every larger size. Rendered inside the host's `TileSizeProvider`.
 */
export function Tile({
  label,
  figure,
  summary,
  facts,
  lines,
  groupFill = "share",
  scenes,
  loading,
  message,
}: TileContentProps) {
  const size = useTileSize();
  const detail = tileDetail(size);
  const ready = !loading && !message;
  const shape = tileSceneShape(size);
  const scene = shape ? scenes?.[shape] : undefined;

  let body: ReactNode = null;
  if (loading) body = <SkeletonText lines={2} />;
  else if (message) body = <p className="text-md text-text-muted">{message}</p>;
  else if (scene) body = <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden">{scene}</div>;
  else if (!lines) body = figure ? <FigureOnly size={size} figure={figure} facts={facts} /> : null;
  else if (detail.glance) body = figure ? <Figure figure={figure} /> : null;
  else body = <List label={label} lines={lines} detail={detail} groupFill={groupFill} />;

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col gap-2">
      <div className="flex min-w-0 items-baseline justify-between gap-3">
        <p className="truncate text-sm font-semibold text-text-muted">{label}</p>
        {ready && lines && !scene && summary && !detail.glance ? (
          <p className="shrink-0 text-sm tabular-nums text-text-muted">{summary}</p>
        ) : null}
      </div>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">{body}</div>
    </div>
  );
}
