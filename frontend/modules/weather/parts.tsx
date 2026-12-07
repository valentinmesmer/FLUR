// SPDX-License-Identifier: MIT
"use client";

import { Icon } from "@/components/ui";
import type { ApiSchemas } from "@/module-sdk";
import { conditionIcon } from "./forecast";
import { useWeatherText } from "./text";

type Hour = ApiSchemas["WeatherResponse"]["hours"][number];
type Day = ApiSchemas["WeatherResponse"]["days"][number];

/** Hours show the chance of precipitation from this percentage on. */
const RAIN_CHANCE_SHOWN = 20;

/** Whether an hour shows its chance of precipitation. */
export function showsRainChance(hour: Hour): boolean {
  const chance = hour.precipitation_probability;
  return chance !== null && chance !== undefined && chance >= RAIN_CHANCE_SHOWN;
}

/**
 * One column of the hourly strip: time, icon, chance of precipitation, temperature (detail view and tiles).
 * `rain` reserves the chance row for every column of a strip; it is left out when no hour shows one.
 */
export function HourColumn({ hour, first, rain }: { hour: Hour; first: boolean; rain: boolean }) {
  const text = useWeatherText();
  const { t } = text;
  const chance = hour.precipitation_probability;
  return (
    <li className="flex w-14 shrink-0 flex-col items-center gap-1">
      <time dateTime={hour.at} className="text-sm text-text-muted">
        {first ? t("widget.now") : text.hour(hour.at)}
      </time>
      <Icon icon={conditionIcon(hour.condition, hour.night)} />
      {rain ? (
        <span className="text-sm text-accent">
          {showsRainChance(hour) && chance != null
            ? t("unit.percent", { value: chance })
            : "\u00a0"}
        </span>
      ) : null}
      <span className="text-md font-semibold tabular-nums text-text">
        {hour.temperature === null || hour.temperature === undefined
          ? "–"
          : t("unit.degrees", { value: text.temperature(hour.temperature) })}
      </span>
    </li>
  );
}

/** One hour as a row: time, icon, chance of precipitation from 20 % on, temperature (column tiles). */
export function HourRow({ hour }: { hour: Hour }) {
  const text = useWeatherText();
  const { t } = text;
  const chance = hour.precipitation_probability;
  return (
    <li className="flex w-full shrink-0 items-center gap-3 border-t border-border py-2 first:border-t-0">
      <time dateTime={hour.at} className="w-16 shrink-0 text-md text-text-muted">
        {text.hour(hour.at)}
      </time>
      <Icon icon={conditionIcon(hour.condition, hour.night)} />
      <span className="flex-1 text-right text-sm text-accent">
        {showsRainChance(hour) && chance != null ? t("unit.percent", { value: chance }) : null}
      </span>
      <span className="w-12 shrink-0 text-right text-md font-semibold tabular-nums text-text">
        {hour.temperature === null || hour.temperature === undefined
          ? "–"
          : t("unit.degrees", { value: text.temperature(hour.temperature) })}
      </span>
    </li>
  );
}

/** One day of the forecast: weekday, icon, minimum, a bar for the span within the shown days, maximum. */
export function DayRow({
  day,
  now,
  weekLow,
  weekHigh,
  compact,
}: {
  day: Day;
  now: Date;
  weekLow: number;
  weekHigh: number;
  /** Tiles: short weekday names and a narrower name column. */
  compact?: boolean;
}) {
  const text = useWeatherText();
  const { t } = text;
  const degrees = (value: number | null | undefined) =>
    value === null || value === undefined
      ? "–"
      : t("unit.degrees", { value: text.temperature(value) });
  return (
    <li className="flex w-full shrink-0 items-center gap-3 border-t border-border py-2 first:border-t-0">
      <span className={`${compact ? "w-16" : "w-32"} shrink-0 truncate text-md text-text`}>
        {text.dayName(day.date, now, !compact)}
      </span>
      <Icon icon={conditionIcon(day.condition)} />
      <span className="w-12 shrink-0 text-right text-md tabular-nums text-text-muted">
        {degrees(day.temperature_min)}
      </span>
      <RangeBar
        low={day.temperature_min}
        high={day.temperature_max}
        weekLow={weekLow}
        weekHigh={weekHigh}
      />
      <span className="w-12 shrink-0 text-right text-md font-semibold tabular-nums text-text">
        {degrees(day.temperature_max)}
      </span>
    </li>
  );
}

/** Lowest minimum and highest maximum of the days: the scale of the range bars. */
export function weekSpan(days: readonly Day[]): { low: number; high: number } {
  const lows = days.flatMap((day) => (day.temperature_min == null ? [] : [day.temperature_min]));
  const highs = days.flatMap((day) => (day.temperature_max == null ? [] : [day.temperature_max]));
  return { low: Math.min(...lows), high: Math.max(...highs) };
}

/** The span of a day within the span of all shown days, as a bar on a track. */
function RangeBar({
  low,
  high,
  weekLow,
  weekHigh,
}: {
  low: number | null | undefined;
  high: number | null | undefined;
  weekLow: number;
  weekHigh: number;
}) {
  if (low === null || low === undefined || high === null || high === undefined) {
    return <span aria-hidden="true" className="flex-1" />;
  }
  const span = Math.max(weekHigh - weekLow, 1);
  const start = ((low - weekLow) / span) * 100;
  const width = Math.max(((high - low) / span) * 100, 4);
  return (
    <span aria-hidden="true" className="relative block h-1 flex-1 rounded-full bg-surface-sunken">
      <span
        className="absolute inset-y-0 rounded-full bg-accent"
        style={{ left: `${Math.min(start, 100 - width)}%`, width: `${width}%` }}
      />
    </span>
  );
}
