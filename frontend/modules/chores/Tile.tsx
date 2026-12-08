// SPDX-License-Identifier: MIT
"use client";

import { Tile as TileView } from "@/components/ui";
import { type TileProps, useActor, useInstanceQuery, useModuleTranslations } from "@/module-sdk";
import type { ChoresConfig } from "./config";
import { OVERVIEW_PATH, type Overview, overviewPath, pendingAssignments } from "./overview";

/**
 * The open tasks of the current round plus the ones to catch up from the round before: the
 * actor's own resident's, without one (a kiosk) all, each with the person's name. The figure turns
 * yellow while something has to be caught up.
 */
export function Tile({ instance }: TileProps<ChoresConfig>) {
  const t = useModuleTranslations();
  const query = useInstanceQuery<Overview>(instance, OVERVIEW_PATH);
  const previousQuery = useInstanceQuery<Overview>(instance, overviewPath(-1));
  const actor = useActor();
  const own = actor.data?.resident?.id ?? null;
  const everyone = actor.data !== undefined && own === null;
  const pending =
    query.data && actor.data ? pendingAssignments(query.data, own, previousQuery.data) : undefined;
  const catchingUp = pending?.some((task) => task.status === "catch_up") ?? false;

  let message: string | undefined;
  if (!query.data) message = t("tile.unknown");
  else if (pending?.length === 0) message = t(query.data.no_tasks ? "tile.none" : "tile.allDone");

  return (
    <TileView
      label={instance.name}
      loading={query.isPending || previousQuery.isPending || actor.isPending}
      message={message}
      figure={{
        value: pending?.length,
        caption: t("tile.open"),
        tone: catchingUp ? "warning" : undefined,
      }}
      summary={pending && t("tile.summary", { count: pending.length })}
      lines={pending?.map((task) => ({
        key: task.id,
        primary: task.task_name,
        secondary: everyone ? task.resident_name : undefined,
      }))}
    />
  );
}
