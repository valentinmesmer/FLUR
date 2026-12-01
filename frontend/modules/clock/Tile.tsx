// SPDX-License-Identifier: MIT
"use client";

import { Tile as TileView } from "@/components/ui";
import { type TileProps, useFormat, useModuleTranslations, useNow } from "@/module-sdk";
import { isoWeek } from "./time";
import type { ClockConfig } from "./Widget";

/** Time as the figure, long date as its caption, calendar week as fact; never seconds. */
export function Tile({ instance }: TileProps<ClockConfig>) {
  const t = useModuleTranslations();
  const format = useFormat();
  const now = useNow("minute");
  return (
    <TileView
      label={instance.name}
      figure={{
        value: format.time(now, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }),
        caption: format.date(now, { weekday: "long", day: "numeric", month: "long" }),
      }}
      facts={[t("widget.week", { week: isoWeek(now, format.timeZone) })]}
    />
  );
}
