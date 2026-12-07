// SPDX-License-Identifier: MIT
"use client";

import {
  DndContext,
  type DragEndEvent,
  type DragMoveEvent,
  DragOverlay,
  type DragStartEvent,
  KeyboardSensor,
  MouseSensor,
  TouchSensor,
  useDraggable,
  useSensor,
  useSensors,
} from "@dnd-kit/core";
import { Scaling, X } from "lucide-react";
import { useTranslations } from "next-intl";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { Badge, cn, Icon } from "@/components/ui";
import type { TileSize } from "@/module-sdk";
import { TileContent } from "./HomeScreen";
import { SizePicker } from "./SizePicker";
import { type Cell, type Placed, pushLayout, rowsOf } from "./view-model";

type Coordinates = { x: number; y: number };

const GAP = "var(--spacing) * 4";
const ROW = "var(--spacing) * 44";

/** Where a cell range lies in the canvas; the same grid as the home screen (11 rem rows). */
function boxStyle(columns: number, col: number, row: number, w: number, h: number): CSSProperties {
  const CELL = `((100% - ${GAP} * ${columns - 1}) / ${columns})`;
  return {
    left: `calc(${col} * (${CELL} + ${GAP}))`,
    top: `calc(${row} * (${ROW} + ${GAP}))`,
    width: `calc(${w} * ${CELL} + ${w - 1} * ${GAP})`,
    height: `calc(${h} * ${ROW} + ${h - 1} * ${GAP})`,
  };
}

export interface CanvasWidget {
  placed: Placed;
  /** The drawable widget; `undefined` for a disabled, unavailable or unknown instance (V2). */
  cell: Cell | undefined;
  name: string;
  /** The sizes the instance's module offers. */
  sizes: readonly TileSize[];
}

export interface LayoutCanvasProps {
  label: string;
  widgets: readonly CanvasWidget[];
  /** Columns of the layout's grid. */
  columns: number;
  tenantId: string;
  timeZone?: string;
  onMove: (id: string, col: number, row: number) => void;
  onResize: (id: string, size: TileSize) => void;
  onRemove: (id: string) => void;
}

/** Cell and gap distances in px, read from the empty cells the canvas draws. */
function stepsOf(slots: HTMLElement | null, columns: number): { x: number; y: number } | null {
  const first = slots?.children[0]?.getBoundingClientRect();
  const right = slots?.children[1]?.getBoundingClientRect();
  const below = slots?.children[columns]?.getBoundingClientRect();
  return first && right && below ? { x: right.left - first.left, y: below.top - first.top } : null;
}

/**
 * The home screen grid as an editor, like a phone's home screen in edit mode: a widget is picked up
 * anywhere (a long press on touch, a drag with the mouse, Space and the arrow keys on the keyboard)
 * and dropped in any cell. While it is held, the widgets in its way move down out of the way and
 * slide to their new places, so the drop shows exactly what it will do.
 */
export function LayoutCanvas({
  label,
  widgets,
  columns,
  tenantId,
  timeZone,
  onMove,
  onResize,
  onRemove,
}: LayoutCanvasProps) {
  const t = useTranslations("views");
  const slots = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState<{ id: string } | null>(null);
  const [target, setTarget] = useState<{ col: number; row: number } | null>(null);

  // While a widget is held, the layout as it would be if it were dropped now.
  const settled = widgets.map((widget) => widget.placed);
  const live =
    active && target ? pushLayout(settled, columns, active.id, target.col, target.row) : settled;
  const shown = widgets.map((widget, index) => ({
    ...widget,
    placed: live[index] ?? widget.placed,
  }));
  // One spare row below the lowest widget, so there is always somewhere to drop a widget.
  const rows = rowsOf(live) + 1;

  const sensors = useSensors(
    useSensor(MouseSensor, { activationConstraint: { distance: 6 } }),
    useSensor(TouchSensor, { activationConstraint: { delay: 250, tolerance: 8 } }),
    useSensor(KeyboardSensor, {
      coordinateGetter: (event, { currentCoordinates }): Coordinates | undefined => {
        const steps = stepsOf(slots.current, columns);
        if (!steps) return undefined;
        const delta: Record<string, Coordinates> = {
          ArrowRight: { x: steps.x, y: 0 },
          ArrowLeft: { x: -steps.x, y: 0 },
          ArrowDown: { x: 0, y: steps.y },
          ArrowUp: { x: 0, y: -steps.y },
        };
        const move = delta[event.code];
        if (!move) return undefined;
        event.preventDefault();
        return { x: currentCoordinates.x + move.x, y: currentCoordinates.y + move.y };
      },
    }),
  );

  /** The cell the dragged widget's top-left corner is closest to; the grid clamps it to the columns. */
  function cellOf(event: DragMoveEvent | DragEndEvent): { col: number; row: number } | null {
    const steps = stepsOf(slots.current, columns);
    const origin = slots.current?.children[0]?.getBoundingClientRect();
    const rect = event.active.rect.current.translated;
    if (!steps || !origin || !rect) return null;
    const widget = widgets.find((candidate) => candidate.placed.id === event.active.id);
    const maxCol = columns - (widget?.placed.w ?? 1);
    return {
      col: Math.min(maxCol, Math.max(0, Math.round((rect.left - origin.left) / steps.x))),
      row: Math.max(0, Math.round((rect.top - origin.top) / steps.y)),
    };
  }

  function onDragStart(event: DragStartEvent) {
    setActive({ id: String(event.active.id) });
  }

  function onDragMove(event: DragMoveEvent) {
    const cell = cellOf(event);
    setTarget((previous) =>
      previous?.col === cell?.col && previous?.row === cell?.row ? previous : cell,
    );
  }

  function onDragEnd(event: DragEndEvent) {
    const cell = cellOf(event);
    setActive(null);
    setTarget(null);
    if (cell) onMove(String(event.active.id), cell.col, cell.row);
  }

  const dragged = shown.find((widget) => widget.placed.id === active?.id);
  return (
    <DndContext
      sensors={sensors}
      onDragStart={onDragStart}
      onDragMove={onDragMove}
      onDragEnd={onDragEnd}
      onDragCancel={() => {
        setActive(null);
        setTarget(null);
      }}
      accessibility={{
        screenReaderInstructions: { draggable: t("dnd.instructions") },
        announcements: {
          onDragStart: ({ active: item }) =>
            t("dnd.start", { name: nameOf(widgets, String(item.id)) }),
          onDragOver: () => undefined,
          onDragEnd: ({ active: item }) => t("dnd.end", { name: nameOf(widgets, String(item.id)) }),
          onDragCancel: ({ active: item }) =>
            t("dnd.cancel", { name: nameOf(widgets, String(item.id)) }),
        },
      }}
    >
      <div
        className="relative"
        style={{ height: `calc(${rows} * (${ROW}) + ${rows - 1} * (${GAP}))` }}
      >
        <div ref={slots} aria-hidden="true" className="pointer-events-none absolute inset-0">
          {Array.from({ length: rows * columns }, (_, index) => (
            <div
              // biome-ignore lint/suspicious/noArrayIndexKey: the cells are positions, not data
              key={index}
              style={boxStyle(columns, index % columns, Math.floor(index / columns), 1, 1)}
              className="absolute rounded-md border border-dashed border-border"
            />
          ))}
        </div>
        <ol aria-label={label} className="absolute inset-0">
          {shown.map((widget) => (
            <CanvasBlock
              key={widget.placed.id}
              widget={widget}
              columns={columns}
              tenantId={tenantId}
              timeZone={timeZone}
              lifted={active?.id === widget.placed.id}
              onResize={(size) => onResize(widget.placed.id, size)}
              onRemove={() => onRemove(widget.placed.id)}
            />
          ))}
        </ol>
      </div>
      <DragOverlay>
        {dragged && active ? (
          <div className="size-full scale-105 rounded-md border border-border-strong bg-surface shadow-overlay">
            <Preview widget={dragged} tenantId={tenantId} timeZone={timeZone} />
          </div>
        ) : null}
      </DragOverlay>
    </DndContext>
  );
}

function nameOf(widgets: readonly CanvasWidget[], id: string): string {
  return widgets.find((widget) => widget.placed.id === id)?.name ?? id;
}

/** The real content of the widget in its size; inactive instances show their name. */
function Preview({
  widget,
  tenantId,
  timeZone,
}: {
  widget: CanvasWidget;
  tenantId: string;
  timeZone?: string;
}) {
  const t = useTranslations("views");
  return (
    <div aria-hidden="true" inert className="pointer-events-none size-full overflow-hidden p-4">
      {widget.cell ? (
        <TileContent cell={widget.cell} tenantId={tenantId} actorKind="user" timeZone={timeZone} />
      ) : (
        <div className="flex flex-col gap-2">
          <p className="text-md text-text">{widget.name}</p>
          <Badge tone="neutral">{t("inactive")}</Badge>
        </div>
      )}
    </div>
  );
}

interface CanvasBlockProps {
  widget: CanvasWidget;
  columns: number;
  tenantId: string;
  timeZone?: string;
  /** Picked up: the overlay shows it, its place stays as a faint copy. */
  lifted: boolean;
  onResize: (size: TileSize) => void;
  onRemove: () => void;
}

/** The resize button on a widget's corner; opens the size picker, which closes on a choice, Escape or a press outside. */
function ResizeControl({
  label,
  sizes,
  value,
  onChange,
  alignEnd,
  hidden,
}: {
  label: string;
  sizes: readonly TileSize[];
  value: TileSize;
  onChange: (size: TileSize) => void;
  /** The picker opens towards the left (widgets on the right half), else towards the right. */
  alignEnd: boolean;
  hidden: boolean;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (event: Event) => {
      if (
        event instanceof KeyboardEvent
          ? event.key === "Escape"
          : !ref.current?.contains(event.target as Node)
      )
        setOpen(false);
    };
    document.addEventListener("pointerdown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("pointerdown", close);
      document.removeEventListener("keydown", close);
    };
  }, [open]);
  return (
    <div ref={ref} className={cn("absolute -right-2 -top-2 z-10", hidden && "invisible")}>
      <button
        type="button"
        aria-label={label}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex size-7 items-center justify-center rounded-full border border-border-strong bg-surface-sunken text-text-muted transition-fast hover:border-accent hover:text-accent"
      >
        <Icon icon={Scaling} small />
      </button>
      {open ? (
        <div
          className={cn(
            "absolute top-8 rounded-md border border-border-strong bg-surface p-2 shadow-overlay",
            alignEnd ? "right-0" : "left-0",
          )}
        >
          <SizePicker
            sizes={sizes}
            value={value}
            onChange={(size) => {
              onChange(size);
              setOpen(false);
            }}
          />
        </div>
      ) : null}
    </div>
  );
}

/**
 * One widget of the canvas. The tile itself is the drag handle (and the keyboard target); the remove
 * badge sits on its top-left corner and the resize button on the top-right one, so the tile
 * shows exactly what it will show on the home screen.
 */
function CanvasBlock({
  widget,
  columns,
  tenantId,
  timeZone,
  lifted,
  onResize,
  onRemove,
}: CanvasBlockProps) {
  const t = useTranslations("views");
  const { placed, name, sizes } = widget;
  const { attributes, listeners, setNodeRef } = useDraggable({ id: placed.id });
  return (
    <li
      style={boxStyle(columns, placed.col, placed.row, placed.w, placed.h)}
      className={"absolute min-w-0 transition-layout"}
    >
      {/* A div, not a button: the inert preview holds real buttons (tile checkboxes), which must not nest in one. dnd-kit supplies role, tabIndex and keyboard handling. */}
      {/* biome-ignore lint/a11y/useSemanticElements: see above */}
      <div
        ref={setNodeRef}
        aria-label={t("drag", { name })}
        {...attributes}
        {...listeners}
        role="button"
        tabIndex={0}
        className={cn(
          "block size-full cursor-grab touch-manipulation overflow-hidden rounded-md text-left border border-border bg-surface",
          lifted && "border-accent opacity-60",
        )}
      >
        <Preview widget={widget} tenantId={tenantId} timeZone={timeZone} />
      </div>
      <button
        type="button"
        tabIndex={lifted ? -1 : undefined}
        aria-label={t("remove", { name })}
        onClick={onRemove}
        className={cn(
          "absolute -left-2 -top-2 flex size-7 items-center justify-center rounded-full border border-border-strong bg-surface-sunken text-text-muted transition-fast hover:border-danger hover:text-danger",
          lifted && "invisible",
        )}
      >
        <Icon icon={X} small />
      </button>
      {sizes.length > 1 ? (
        <ResizeControl
          label={t("resize", { name })}
          sizes={sizes}
          value={placed.size}
          onChange={onResize}
          alignEnd={placed.col + placed.w > columns / 2}
          hidden={lifted}
        />
      ) : null}
    </li>
  );
}
