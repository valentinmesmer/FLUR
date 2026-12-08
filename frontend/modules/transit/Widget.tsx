// SPDX-License-Identifier: MIT
"use client";

import { Info } from "lucide-react";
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
  useFormat,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  useNow,
  type WidgetProps,
} from "@/module-sdk";
import {
  OSM_COPYRIGHT_URL,
  refreshIntervalMs,
  TRANSITOUS_SOURCES_URL,
  type TransitConfig,
} from "./config";
import {
  directionName,
  groupDepartures,
  minutesUntil,
  showsTypeHeadings,
  TIME_CLASS,
  timeTone,
} from "./departure";
import { LineBadge } from "./LineBadge";

type Departures = ApiSchemas["TransitDeparturesResponse"];
type Departure = ApiSchemas["TransitDepartureView"];

/**
 * Departures of a stop, polled every `refresh_seconds` (concept module-transit).
 * Loading, error, empty and stale states are all rendered here.
 */
export function Widget({ instance }: WidgetProps<TransitConfig>) {
  const query = useInstanceQuery<Departures>(instance, "/departures", {
    refetchInterval: refreshIntervalMs(instance.config),
  });
  const messageFor = useModuleErrorMessage();

  let body: ReactNode;
  if (query.data) {
    body = <Board data={query.data} config={instance.config} />;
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

function Board({ data, config }: { data: Departures; config: TransitConfig }) {
  const t = useModuleTranslations();
  const format = useFormat();
  const [selected, setSelected] = useState<Departure | null>(null);

  return (
    <div className="flex flex-col gap-3">
      {data.stale ? (
        <StaleNotice message={t("widget.stale", { time: format.time(data.fetched_at) })} />
      ) : null}
      {data.departures.some((departure) => !departure.realtime) ? (
        <StaleNotice message={t("widget.legend")} />
      ) : null}
      {data.departures.length === 0 ? (
        <EmptyState message={t("widget.empty")} />
      ) : (
        <Groups departures={data.departures} config={config} onMessages={setSelected} />
      )}
      <p className="text-xs text-text-muted">
        {t.rich("widget.attribution", {
          transitous: (chunks) => (
            <a
              href={TRANSITOUS_SOURCES_URL}
              target="_blank"
              rel="noopener noreferrer"
              className="underline"
            >
              {chunks}
            </a>
          ),
          osm: (chunks) => (
            <a
              href={OSM_COPYRIGHT_URL}
              target="_blank"
              rel="noopener noreferrer"
              className="underline"
            >
              {chunks}
            </a>
          ),
        })}
      </p>
      <Sheet
        open={selected !== null}
        onOpenChange={(open) => {
          if (!open) setSelected(null);
        }}
        title={t("sheet.title")}
        description={selected ? `${selected.line} ${selected.destination}` : undefined}
      >
        <ul className="flex flex-col gap-3">
          {selected?.messages.map((message) => (
            <li key={message} className="text-md text-text">
              {message}
            </li>
          ))}
        </ul>
      </Sheet>
    </div>
  );
}

/** One list, or grouped (rule TR6): per transport type, and per direction within it. */
function Groups({
  departures,
  config,
  onMessages,
}: {
  departures: Departure[];
  config: TransitConfig;
  onMessages: (departure: Departure) => void;
}) {
  const t = useModuleTranslations();
  const grouping = config.grouping ?? "none";
  const rows = (list: Departure[], label: string) => (
    <List aria-label={label}>
      {list.map((departure) => (
        <DepartureRow
          // Departures have no id; the line, destination and planned time identify one.
          key={`${departure.line}-${departure.destination}-${departure.planned_at}`}
          departure={departure}
          config={config}
          onMessages={onMessages}
        />
      ))}
    </List>
  );
  if (grouping === "none") return rows(departures, t("sheet.title"));

  const groups = groupDepartures(departures);
  const headings = showsTypeHeadings(groups);
  return (
    <div className="flex flex-col gap-6">
      {groups.map((group) => (
        <section key={group.type} className="flex flex-col gap-3">
          {headings ? (
            <h3 className="text-md font-semibold text-text">{t(`transport.${group.type}`)}</h3>
          ) : null}
          {grouping === "type"
            ? rows(group.departures, t(`transport.${group.type}`))
            : group.directions.map((direction) => {
                const label =
                  directionName(config, group.type, direction) ??
                  direction.destinations.join(" · ");
                return (
                  <section key={direction.key} className="flex flex-col gap-1">
                    <h4 className="text-md text-text-muted">{label}</h4>
                    {rows(direction.departures, label)}
                  </section>
                );
              })}
        </section>
      ))}
    </div>
  );
}

function DepartureRow({
  departure,
  config,
  onMessages,
}: {
  departure: Departure;
  config: TransitConfig;
  onMessages: (departure: Departure) => void;
}) {
  const t = useModuleTranslations();
  const format = useFormat();
  const now = useNow("minute");
  const hasMessages = departure.messages.length > 0;
  const delayed = departure.delayed && !departure.cancelled;
  const clock = { hour: "2-digit", minute: "2-digit", hourCycle: "h23" } as const;
  const realtime = format.time(departure.realtime_at, clock);
  const planned = format.time(departure.planned_at, clock);

  return (
    <ListRow
      leading={<LineBadge line={departure.line} type={departure.transport_type} config={config} />}
      secondary={
        <span className="flex flex-wrap items-center gap-2">
          {departure.cancelled ? <Badge tone="danger">{t("widget.cancelled")}</Badge> : null}
          {delayed ? (
            <>
              <Badge tone="warning">
                {t("widget.delayed", { minutes: departure.delay_minutes })}
              </Badge>
              <span>{t("widget.planned", { time: planned })}</span>
            </>
          ) : null}
          {hasMessages ? (
            <span className="inline-flex items-center gap-1">
              <Icon icon={Info} small />
              {t("widget.messages")}
            </span>
          ) : null}
        </span>
      }
      trailing={
        <time dateTime={departure.realtime_at} className="flex flex-col items-end">
          {departure.cancelled ? null : (
            <span className={`font-semibold ${TIME_CLASS[timeTone(departure)]}`}>
              {t("tile.in", { minutes: Math.max(0, minutesUntil(departure.realtime_at, now)) })}
              {departure.realtime ? null : (
                <span className="sr-only"> {t("widget.timetable")}</span>
              )}
            </span>
          )}
          <span className="text-sm text-text-muted">
            {departure.cancelled ? planned : realtime}
          </span>
        </time>
      }
      onSelect={hasMessages ? () => onMessages(departure) : undefined}
    >
      <span className={departure.cancelled ? "line-through" : undefined}>
        {departure.destination}
      </span>
    </ListRow>
  );
}
