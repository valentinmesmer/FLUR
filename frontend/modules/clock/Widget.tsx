// SPDX-License-Identifier: MIT
"use client";

import { Panel } from "@/components/ui";
import { useFormat, useModuleTranslations, useNow, type WidgetProps } from "@/module-sdk";
import { isoWeek } from "./time";

/** Fields of the clock configuration (backend `Config`). */
export interface ClockConfig extends Record<string, unknown> {
  show_seconds?: boolean;
}

/** The face: time (with seconds unless switched off), long date with year, calendar week. */
function Face({ seconds }: { seconds: boolean }) {
  const t = useModuleTranslations();
  const format = useFormat();
  const now = useNow(seconds ? "second" : "minute");
  const time = format.time(now, {
    hour: "2-digit",
    minute: "2-digit",
    second: seconds ? "2-digit" : undefined,
    hourCycle: "h23",
  });
  const date = format.date(now, {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  });
  return (
    <div className="flex flex-col items-start justify-center text-left">
      <p className="text-display font-semibold tabular-nums text-text">
        <time dateTime={now.toISOString()}>{time}</time>
      </p>
      <p className="truncate text-lg text-text-muted">{date}</p>
      <p className="truncate text-lg text-text-muted">
        {t("widget.week", { week: isoWeek(now, format.timeZone) })}
      </p>
    </div>
  );
}

/** The detail view: the face in the module panel; the only place with seconds. */
export function Widget({ instance }: WidgetProps<ClockConfig>) {
  return (
    <Panel title={instance.name}>
      <div className="py-8">
        <Face seconds={instance.config.show_seconds ?? true} />
      </div>
    </Panel>
  );
}
