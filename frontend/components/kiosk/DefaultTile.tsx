// SPDX-License-Identifier: MIT
"use client";

import { Icon } from "@/components/ui";
import type { TileProps } from "@/module-sdk";
import { findModule } from "@/modules/registry";

/** The tile of a module that declares none: its icon and the instance name. */
export function DefaultTile({ instance }: TileProps) {
  const module = findModule(instance.module_type);
  return (
    <div className="flex h-full min-h-0 flex-col justify-between gap-2">
      {module ? <Icon icon={module.icon} className="text-text-muted" /> : null}
      <p className="line-clamp-2 text-lg font-semibold text-text">{instance.name}</p>
    </div>
  );
}
