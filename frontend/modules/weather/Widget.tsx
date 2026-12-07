// SPDX-License-Identifier: MIT
"use client";

import { TriangleAlert } from "lucide-react";
import { type ReactNode, useState } from "react";
import {
  Badge,
  EmptyState,
  ErrorState,
  Icon,
  List,
  ListRow,
  Panel,
  Sheet,
  SkeletonText,
  StaleNotice,
} from "@/components/ui";
import {
  type ApiSchemas,
  useInstanceQuery,
  useModuleErrorMessage,
  useNow,
  type WidgetProps,
} from "@/module-sdk";
import { refreshIntervalMs, type WeatherConfig } from "./config";
import { type Alert, conditionIcon, localDate, upcomingHours } from "./forecast";
import { DayRow, HourColumn, showsRainChance, weekSpan } from "./parts";
import { useWeatherText } from "./text";

type Weather = ApiSchemas["WeatherResponse"];

/**
 * Weather of a place: warnings, now, the next hours and days, polled every `refresh_seconds`
 * (concept module-weather). Loading, error and stale states are all rendered here.
 */
export function Widget({ instance }: WidgetProps<WeatherConfig>) {
  const query = useInstanceQuery<Weather>(instance, "/weather", {
    refetchInterval: refreshIntervalMs(instance.config),
  });
  const messageFor = useModuleErrorMessage();

  let body: ReactNode;
  if (query.data) {
    body = <Report data={query.data} />;
  } else if (query.isError) {
    body = (
      <ErrorState
        message={messageFor(query.error)}
        onRetry={() => {
          void query.refetch();
        }}
      />
    );
  } else {
    body = <SkeletonText lines={3} />;
  }

  return <Panel title={instance.name}>{body}</Panel>;
}

function Report({ data }: { data: Weather }) {
  const text = useWeatherText();
  const { t, format } = text;
  const now = useNow("minute");
  const [selected, setSelected] = useState<Alert | null>(null);
  // Warnings that ended since the snapshot was taken, and hours that are over, are not shown.
  const alerts = data.alerts.filter((alert) => !alert.expires || new Date(alert.expires) > now);
  const hours = upcomingHours(data.hours, now);
  const rain = hours.some(showsRainChance);
  const today = data.days.find((day) => day.date === localDate(now, format.timeZone));
  const days = data.days.filter((day) => day.date >= localDate(now, format.timeZone));
  const { low, high } = weekSpan(days);

  return (
    <div className="flex flex-col gap-6">
      {data.stale ? (
        <StaleNotice message={t("widget.stale", { time: format.time(data.fetched_at) })} />
      ) : null}

      <Now data={data} today={today} />

      <section className="flex flex-col gap-3 border-t border-border pt-4">
        <h3 className="text-md font-semibold text-text">{t("widget.hours")}</h3>
        {hours.length === 0 ? (
          <EmptyState message={t("widget.noHours")} />
        ) : (
          <ol aria-label={t("widget.hours")} className="flex gap-2 overflow-x-auto pb-2">
            {hours.map((hour, index) => (
              <HourColumn key={hour.at} hour={hour} first={index === 0} rain={rain} />
            ))}
          </ol>
        )}
      </section>

      <section className="flex flex-col gap-1 border-t border-border pt-4">
        <h3 className="pb-2 text-md font-semibold text-text">{t("widget.days")}</h3>
        <ul aria-label={t("widget.days")} className="flex flex-col">
          {days.map((day) => (
            <DayRow key={day.date} day={day} now={now} weekLow={low} weekHigh={high} />
          ))}
        </ul>
      </section>

      <Values data={data} />

      {alerts.length > 0 ? (
        <section className="flex flex-col gap-2 border-t border-border pt-4">
          <h3 className="text-md font-semibold text-text">{t("widget.alerts")}</h3>
          <List aria-label={t("widget.alerts")}>
            {alerts.map((alert) => (
              <ListRow
                key={alert.id}
                leading={<Icon icon={TriangleAlert} />}
                secondary={text.validity(alert, now)}
                trailing={
                  alert.severity === "minor" ? undefined : (
                    <Badge tone={alert.severity === "moderate" ? "warning" : "danger"}>
                      {t(`severity.${alert.severity}`)}
                    </Badge>
                  )
                }
                onSelect={() => setSelected(alert)}
              >
                {text.event(alert)}
              </ListRow>
            ))}
          </List>
        </section>
      ) : null}

      <p className="text-sm text-text-muted">{t("widget.source")}</p>

      <Sheet
        open={selected !== null}
        onOpenChange={(open) => {
          if (!open) setSelected(null);
        }}
        title={selected ? text.event(selected) : t("widget.alerts")}
        description={selected ? text.validity(selected, now) : undefined}
      >
        {selected ? (
          <div className="flex flex-col gap-3">
            <p className="text-md font-semibold text-text">{selected.headline}</p>
            <p className="text-md text-text">{selected.description}</p>
            {selected.instruction ? (
              <p className="text-md text-text-muted">{selected.instruction}</p>
            ) : null}
          </div>
        ) : null}
      </Sheet>
    </div>
  );
}

/** The observation: icon, temperature, condition, today's high and low. */
function Now({ data, today }: { data: Weather; today: Weather["days"][number] | undefined }) {
  const text = useWeatherText();
  const { t, format } = text;
  const { current } = data;
  const GlyphNow = conditionIcon(current.condition, current.night);
  const hasRange =
    today &&
    today.temperature_max !== null &&
    today.temperature_max !== undefined &&
    today.temperature_min !== null &&
    today.temperature_min !== undefined;

  return (
    <section aria-label={t("widget.now")} className="flex flex-col gap-1">
      <div className="flex items-center gap-4">
        <Icon icon={GlyphNow} className="text-accent" />
        {current.temperature === null || current.temperature === undefined ? null : (
          <span className="text-display font-semibold tabular-nums text-text">
            {t("unit.degrees", { value: text.temperature(current.temperature) })}
          </span>
        )}
      </div>
      <p className="text-lg text-text">{text.condition(current.condition)}</p>
      {hasRange ? (
        <p className="text-md text-text-muted">
          {t("now.highLow", {
            max: text.temperature(today.temperature_max as number),
            min: text.temperature(today.temperature_min as number),
          })}
        </p>
      ) : null}
      {current.observed_at ? (
        <p className="text-sm text-text-muted">
          {t("now.observed", { time: format.time(current.observed_at) })}
        </p>
      ) : null}
    </section>
  );
}

/** Wind, humidity, precipitation and pressure as a flat grid of label and value. */
function Values({ data }: { data: Weather }) {
  const text = useWeatherText();
  const { t, format } = text;
  const { current } = data;
  const values: { key: string; label: string; value: string }[] = [];
  if (current.wind_speed !== null && current.wind_speed !== undefined) {
    const wind = t("unit.kmh", { value: format.number(Math.round(current.wind_speed)) });
    values.push({
      key: "wind",
      label: t("now.wind"),
      value:
        current.wind_gust === null || current.wind_gust === undefined
          ? wind
          : t("now.windGusts", {
              wind,
              gusts: t("unit.kmh", { value: format.number(Math.round(current.wind_gust)) }),
            }),
    });
  }
  if (current.humidity !== null && current.humidity !== undefined) {
    values.push({
      key: "humidity",
      label: t("now.humidity"),
      value: t("unit.percent", { value: current.humidity }),
    });
  }
  if (current.precipitation !== null && current.precipitation !== undefined) {
    values.push({
      key: "precipitation",
      label: t("now.precipitation"),
      value: text.millimetres(current.precipitation),
    });
  }
  if (current.pressure !== null && current.pressure !== undefined) {
    values.push({
      key: "pressure",
      label: t("now.pressure"),
      value: t("unit.hpa", { value: format.number(Math.round(current.pressure)) }),
    });
  }
  if (values.length === 0) return null;
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-4 border-t border-border pt-4">
      {values.map((item) => (
        <div key={item.key} className="flex flex-col">
          <dt className="text-sm text-text-muted">{item.label}</dt>
          <dd className="text-lg text-text">{item.value}</dd>
        </div>
      ))}
    </dl>
  );
}
