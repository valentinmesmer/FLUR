// SPDX-License-Identifier: MIT
"use client";

import { type ReactNode, useState } from "react";
import {
  EmptyState,
  ErrorState,
  FormField,
  Panel,
  Select,
  SkeletonText,
  StaleNotice,
  Switch,
} from "@/components/ui";
import {
  useFormat,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  type WidgetProps,
} from "@/module-sdk";
import { ColumnChart, ShareBar } from "./Charts";
import { type AnalyticsConfig, PERIODS, type Period } from "./config";
import { type Report, reportPath } from "./report";

type Translate = ReturnType<typeof useModuleTranslations>;

function useShare() {
  const { number } = useFormat();
  return (quota: number | null) =>
    quota === null
      ? "–"
      : `${number(quota, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} %`;
}

function Section({
  title,
  aside,
  children,
}: {
  title: string;
  aside?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border pb-2">
        <h3 className="text-lg font-semibold text-text">{title}</h3>
        {aside}
      </div>
      {children}
    </section>
  );
}

function Rows({ rows, t }: { rows: NonNullable<Report["participation"]>; t: Translate }) {
  const share = useShare();
  const { number } = useFormat();
  return (
    <ul className="flex flex-col gap-3">
      {rows.map((row) => (
        <li key={row.resident_id} className="flex flex-col gap-1">
          <div className="flex items-baseline justify-between gap-2">
            <span className="truncate text-md font-medium text-text">
              {row.name}
              {row.moved_out ? (
                <span className="font-normal text-text-muted"> · {t("participation.moved")}</span>
              ) : null}
            </span>
            <span className="text-md font-semibold tabular-nums text-text">{share(row.quota)}</span>
          </div>
          <ShareBar percent={row.quota} label={row.name} />
          <span className="text-sm text-text-muted">
            {t("widget.doneOf", { done: row.done, assigned: row.assigned })}
            {row.absent > 0 ? ` · ${t("widget.absent", { days: number(row.absent) })}` : ""}
          </span>
        </li>
      ))}
    </ul>
  );
}

function TaskRows({ rows, t }: { rows: NonNullable<Report["tasks"]>; t: Translate }) {
  const share = useShare();
  return (
    <ul className="flex flex-col gap-3">
      {rows.map((row) => (
        <li key={row.task_key} className="flex flex-col gap-1">
          <div className="flex items-baseline justify-between gap-2">
            <span className="truncate text-md font-medium text-text">{row.name}</span>
            <span className="text-md font-semibold tabular-nums text-text">{share(row.quota)}</span>
          </div>
          <ShareBar percent={row.quota} label={row.name} />
          <span className="text-sm text-text-muted">
            {t("widget.doneOf", { done: row.done, assigned: row.assigned })}
          </span>
        </li>
      ))}
    </ul>
  );
}

function Hours({ report, t }: { report: NonNullable<Report["hours"]>; t: Translate }) {
  return (
    <ColumnChart
      label={t("hours.chart")}
      columns={report.counts.map((count, hour) => ({
        count,
        tone: "bg-category-amber-fg",
        label: hour % 3 === 0 ? String(hour) : undefined,
        title: t("hours.cell", { hour, count }),
      }))}
    />
  );
}

function Delay({ report, t }: { report: NonNullable<Report["delay"]>; t: Translate }) {
  // Long tails (late ticks, changed rhythm) get one label per week so the axis stays readable.
  const step = report.counts.length > 21 ? 7 : 1;
  return (
    <ColumnChart
      label={t("delay.chart")}
      columns={report.counts.map((count, index) => ({
        count,
        tone: index < report.round_days ? "bg-category-blue-fg" : "bg-danger",
        label: index % step === 0 ? String(index + 1) : undefined,
        title: t("delay.cell", { day: index + 1, count }),
      }))}
    />
  );
}

/**
 * The evaluations of the cleaning plan: one period select, the configured sections below. The
 * period and the absence switch are request parameters; the server computes everything anew
 * (concept module-analytics).
 */
export function Widget({ instance }: WidgetProps<AnalyticsConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { date } = useFormat();
  const [period, setPeriod] = useState<Period>(instance.config.default_period ?? "since_move_in");
  const [absences, setAbsences] = useState(false);
  // A changed period or switch keeps the last report on screen until the new one is there.
  const query = useInstanceQuery<Report>(instance, reportPath(period, absences), {
    placeholderData: (previous) => previous,
  });
  const data = query.data;

  let body: ReactNode;
  if (!data) {
    const missing =
      (query.error as { code?: string } | null)?.code === "analytics_requirement_missing";
    body = query.isError ? (
      missing ? (
        <EmptyState message={t("widget.requires")} />
      ) : (
        <ErrorState
          message={messageFor(query.error)}
          onRetry={() => {
            void query.refetch();
          }}
        />
      )
    ) : (
      <SkeletonText lines={6} />
    );
  } else {
    const done = (count: number) => t("widget.completions", { count });
    body = (
      <div className="flex flex-col gap-6">
        {query.isError ? <StaleNotice message={t("widget.stale")} /> : null}
        <p className="text-md text-text-muted">
          {t("widget.range", {
            from: date(`${data.from}T12:00:00Z`, { dateStyle: "medium", timeZone: "UTC" }),
            to: date(`${data.to}T12:00:00Z`, { dateStyle: "medium", timeZone: "UTC" }),
          })}
        </p>
        {data.sections.map((section) => {
          switch (section) {
            case "participation":
              return (
                <Section key={section} title={t("participation.title")}>
                  {data.participation?.length ? (
                    <Rows rows={data.participation} t={t} />
                  ) : (
                    <EmptyState message={t("widget.noData")} />
                  )}
                </Section>
              );
            case "tasks":
              return (
                <Section
                  key={section}
                  title={t("tasks.title")}
                  aside={
                    <FormField layout="inline" label={t("tasks.absences")}>
                      <Switch checked={absences} onCheckedChange={setAbsences} />
                    </FormField>
                  }
                >
                  {data.tasks?.length ? (
                    <TaskRows rows={data.tasks} t={t} />
                  ) : (
                    <EmptyState message={t("widget.noData")} />
                  )}
                </Section>
              );
            case "hours":
              return (
                <Section
                  key={section}
                  title={t("hours.heading")}
                  aside={
                    <span className="text-md text-text-muted">{done(data.hours?.total ?? 0)}</span>
                  }
                >
                  <p className="text-md text-text-muted">{t("hours.hint")}</p>
                  {data.hours ? <Hours report={data.hours} t={t} /> : null}
                </Section>
              );
            case "delay":
              return (
                <Section
                  key={section}
                  title={t("delay.heading")}
                  aside={
                    <span className="text-md text-text-muted">{done(data.delay?.total ?? 0)}</span>
                  }
                >
                  <p className="text-md text-text-muted">
                    {t("delay.hint", { days: data.delay?.round_days ?? 7 })}
                  </p>
                  {data.delay ? <Delay report={data.delay} t={t} /> : null}
                </Section>
              );
            default:
              return null;
          }
        })}
      </div>
    );
  }

  return (
    <Panel title={instance.name}>
      <div className="flex flex-col gap-6">
        <FormField layout="inline" label={t("widget.period")}>
          <Select
            value={period}
            onValueChange={(value) => setPeriod(value as Period)}
            options={PERIODS.map((value) => ({ value, label: t(`period.${value}`) }))}
          />
        </FormField>
        {body}
      </div>
    </Panel>
  );
}
