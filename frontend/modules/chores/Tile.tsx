// SPDX-License-Identifier: MIT
"use client";

import { Tile as TileView } from "@/components/ui";
import { type TileProps, useActor, useInstanceQuery, useModuleTranslations } from "@/module-sdk";
import type { ChoresConfig } from "./config";
import { OVERVIEW_PATH, type Overview, pendingAssignments } from "./overview";

/**
 * The open tasks of the current round: the actor's own resident's, without one (a kiosk) all,
 * each with the person's name.
 */
export function Tile({ instance }: TileProps<ChoresConfig>) {
  const t = useModuleTranslations();
  const query = useInstanceQuery<Overview>(instance, OVERVIEW_PATH);
  const actor = useActor();
  const own = actor.data?.resident?.id ?? null;
  const everyone = actor.data !== undefined && own === null;
  const pending = query.data && actor.data ? pendingAssignments(query.data, own) : undefined;

  let message: string | undefined;
  if (!query.data) message = t("tile.unknown");
  else if (pending?.length === 0) message = t(query.data.no_tasks ? "tile.none" : "tile.allDone");

  return (
    <TileView
      label={instance.name}
      loading={query.isPending || actor.isPending}
      message={message}
      figure={{ value: pending?.length, caption: t("tile.open") }}
      summary={pending && t("tile.summary", { count: pending.length })}
      lines={pending?.map((task) => ({
        key: task.id,
        primary: task.task_name,
        secondary: everyone ? task.resident_name : undefined,
      }))}
    />
  );
}
