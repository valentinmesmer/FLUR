// SPDX-License-Identifier: MIT
"use client";

import { Icon, type TileFigure, Tile as TileView } from "@/components/ui";
import { type ApiSchemas, type TileProps, useInstanceQuery, useNow } from "@/module-sdk";
import { refreshIntervalMs, type WeatherConfig } from "./config";
import {
  conditionIcon,
  localDate,
  precipitationOutlook,
  severityTone,
  upcomingHours,
  worstSeverity,
} from "./forecast";
import { DayRow, HourColumn, HourRow, showsRainChance, weekSpan } from "./parts";
import { useWeatherText } from "./text";

/**
 * The weather now as the figure at 1x1; larger sizes show scenes after Apple's widgets: now and
 * the hours, plus the days from 2x2 (concept: tile). Warnings are not listed; a serious one only
 * tints the figure.
 */
export function Tile({ instance }: TileProps<WeatherConfig>) {
  const text = useWeatherText();
  const { t, format } = text;
  const query = useInstanceQuery<ApiSchemas["WeatherResponse"]>(instance, "/weather", {
    refetchInterval: refreshIntervalMs(instance.config),
  });
  const now = useNow("minute");
  const data = query.data;
  if (!data) {
    return (
      <TileView
        label={instance.name}
        loading={query.isPending}
        message={query.isPending ? undefined : t("tile.unknown")}
      />
    );
  }

  // The running hour repeats the glance, so scenes list only the hours after it.
  const allHours = upcomingHours(data.hours, now);
  const hours = allHours.slice(1);
  const rain = hours.some(showsRainChance);
  const alerts = data.alerts.filter((alert) => !alert.expires || new Date(alert.expires) > now);
  const worst = worstSeverity(alerts);
  const tone = severityTone(worst);
  const current = data.current;
  const GlyphNow = conditionIcon(current.condition, current.night);
  const conditionText = text.condition(current.condition);

  // A serious warning outranks the outlook in the caption.
  const warning = alerts.find((alert) => alert.severity === worst);
  const caption =
    tone && warning
      ? t("tile.alert", { event: text.event(warning) })
      : (text.outlook(precipitationOutlook(allHours, now)) ?? conditionText);

  const figure: TileFigure =
    current.temperature === null || current.temperature === undefined
      ? { value: "–", caption: conditionText, lead: <Icon icon={GlyphNow} /> }
      : {
          lead: <Icon icon={GlyphNow} />,
          value: text.temperature(current.temperature),
          unit: t("unit.celsius"),
          caption,
          tone,
        };

  const todayDate = localDate(now, format.timeZone);
  const today = data.days.find((day) => day.date === todayDate);
  const days = data.days.filter((day) => day.date >= todayDate);
  const { low, high } = weekSpan(days);
  const highLow =
    today?.temperature_max == null || today.temperature_min == null
      ? undefined
      : t("now.highLow", {
          max: text.temperature(today.temperature_max),
          min: text.temperature(today.temperature_min),
        });

  const glance = (showHighLow: boolean) => (
    <div className="flex min-w-0 shrink-0 flex-col gap-1">
      <div className="flex items-center gap-2">
        <Icon icon={GlyphNow} className="text-accent" />
        {current.temperature === null || current.temperature === undefined ? null : (
          <span className="text-2xl font-semibold tabular-nums text-text">
            {t("unit.degrees", { value: text.temperature(current.temperature) })}
          </span>
        )}
      </div>
      <p className="truncate text-md text-text">
        {text.outlook(precipitationOutlook(allHours, now)) ?? conditionText}
      </p>
      {showHighLow && highLow ? (
        <p className="truncate text-sm text-text-muted">{highLow}</p>
      ) : null}
    </div>
  );
  // One row of as many whole columns as fit the width: the grid's further rows have no height.
  const strip = (className: string) => (
    <ol aria-label={t("widget.hours")} className={`grid-cols-strip ${className}`}>
      {hours.map((hour) => (
        <HourColumn key={hour.at} hour={hour} first={false} rain={rain} />
      ))}
    </ol>
  );

  const scenes = {
    // Now on the left, the hours on the right (Apple's medium widget).
    row: (
      <div className="flex min-w-0 flex-1 items-center gap-4">
        {glance(true)}
        {strip("min-w-0 flex-1")}
      </div>
    ),
    // Now, then the hours as rows; only whole rows show.
    column: (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-3">
        {glance(true)}
        <ul
          aria-label={t("widget.hours")}
          className="flex min-h-0 flex-1 flex-col flex-wrap content-start overflow-hidden border-t border-border"
        >
          {hours.map((hour) => (
            <HourRow key={hour.at} hour={hour} />
          ))}
        </ul>
      </div>
    ),
    // Now and the hours in one band, then as many days as fit (Apple's large widget).
    block: (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-3">
        <div className="flex min-w-0 shrink-0 items-center gap-4">
          {glance(false)}
          {strip("min-w-0 flex-1")}
        </div>
        <ul
          aria-label={t("widget.days")}
          className="flex min-h-0 flex-1 flex-col flex-wrap content-start overflow-hidden border-t border-border"
        >
          {days.map((day) => (
            <DayRow key={day.date} day={day} now={now} weekLow={low} weekHigh={high} compact />
          ))}
        </ul>
      </div>
    ),
  };

  return <TileView label={instance.name} figure={figure} scenes={scenes} />;
}
