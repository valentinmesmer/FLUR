// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { Badge, Button, Dialog, Icon } from "@/components/ui";
import type { ModuleInstance, TileSize } from "@/module-sdk";
import { findModule } from "@/modules/registry";
import { startSize } from "./view-model";

export interface WidgetGalleryProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Instances that can still be added. */
  instances: readonly ModuleInstance[];
  /** Ids of instances created since the view was last saved. */
  newIds: ReadonlySet<string>;
  /** Columns of the grid the widget is added to; the start size fits them. */
  columns: number;
  typeName: (type: string) => string;
  onAdd: (instance: ModuleInstance, size: TileSize) => void;
}

/** The widget gallery: every available module; one tap adds it in its default size (changed later at the widget). */
export function WidgetGallery({
  open,
  onOpenChange,
  instances,
  newIds,
  columns,
  typeName,
  onAdd,
}: WidgetGalleryProps) {
  const t = useTranslations("views.gallery");
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title={t("title")}
      description={t("description")}
      footer={
        <Button variant="secondary" onClick={() => onOpenChange(false)}>
          {t("close")}
        </Button>
      }
    >
      {instances.length === 0 ? (
        <p className="text-md text-text-muted">{t("empty")}</p>
      ) : (
        <ul className="flex flex-col gap-2">
          {instances.map((instance) => {
            const module = findModule(instance.module_type);
            if (!module) return null;
            return (
              <li key={instance.id}>
                <button
                  type="button"
                  aria-label={t("add", { name: instance.name })}
                  onClick={() => onAdd(instance, startSize(module, columns))}
                  className="flex min-h-control w-full items-center gap-2 rounded-md border border-border p-3 text-left transition-colors hover:bg-surface-sunken focus-visible:outline-2"
                >
                  <Icon icon={module.icon} />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate text-md font-semibold text-text">
                      {instance.name}
                    </span>
                    <span className="text-sm text-text-muted">
                      {typeName(instance.module_type)}
                    </span>
                  </span>
                  {newIds.has(instance.id) ? <Badge tone="neutral">{t("new")}</Badge> : null}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </Dialog>
  );
}
