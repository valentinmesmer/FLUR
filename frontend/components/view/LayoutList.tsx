// SPDX-License-Identifier: MIT
"use client";

import { ArrowDown, ArrowUp, X } from "lucide-react";
import { useTranslations } from "next-intl";
import { Badge, FormField, Icon, IconButton, Select } from "@/components/ui";
import type { TileSize } from "@/module-sdk";
import type { CanvasWidget } from "./LayoutCanvas";

export interface LayoutListProps {
  label: string;
  widgets: readonly CanvasWidget[];
  /** Swaps a widget with the one before (`-1`) or after (`1`) it. */
  onStep: (id: string, step: -1 | 1) => void;
  onResize: (id: string, size: TileSize) => void;
  onRemove: (id: string) => void;
}

/** The editor on the phone: the widgets in reading order, with buttons instead of dragging. */
export function LayoutList({ label, widgets, onStep, onResize, onRemove }: LayoutListProps) {
  const t = useTranslations("views");
  const ordered = [...widgets].sort(
    (a, b) => a.placed.row - b.placed.row || a.placed.col - b.placed.col,
  );
  return (
    <ol aria-label={label} className="divide-y divide-border border-y border-border">
      {ordered.map(({ placed, cell, name, sizes }, index) => (
        <li key={placed.id} className="flex flex-col gap-2 py-3">
          <div className="flex items-center gap-2">
            <p className="min-w-0 break-words text-md font-semibold text-text">{name}</p>
            {cell ? null : <Badge tone="neutral">{t("inactive")}</Badge>}
          </div>
          <div className="flex items-end gap-2">
            <IconButton
              variant="secondary"
              label={t("moveUp", { name })}
              disabled={index === 0}
              onClick={() => onStep(placed.id, -1)}
            >
              <Icon icon={ArrowUp} />
            </IconButton>
            <IconButton
              variant="secondary"
              label={t("moveDown", { name })}
              disabled={index === ordered.length - 1}
              onClick={() => onStep(placed.id, 1)}
            >
              <Icon icon={ArrowDown} />
            </IconButton>
            {sizes.length > 1 ? (
              <FormField label={t("size.label")} className="min-w-0 flex-1">
                <Select
                  value={placed.size}
                  options={sizes.map((size) => ({ value: size, label: t(`size.${size}`) }))}
                  onValueChange={(size) => onResize(placed.id, size as TileSize)}
                />
              </FormField>
            ) : null}
            <IconButton
              className="ml-auto"
              label={t("remove", { name })}
              onClick={() => onRemove(placed.id)}
            >
              <Icon icon={X} />
            </IconButton>
          </div>
        </li>
      ))}
    </ol>
  );
}
