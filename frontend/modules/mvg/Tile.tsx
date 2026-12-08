// SPDX-License-Identifier: MIT
"use client";

import { type TileFigure, type TileLine, Tile as TileView } from "@/components/ui";
import {
  type ApiSchemas,
  type TileProps,
  useInstanceQuery,
  useModuleTranslations,
  useNow,
} from "@/module-sdk";
import { type MvgConfig, refreshIntervalMs } from "./config";
import {
  directionName,
  groupDepartures,
  minutesUntil,
  showsTypeHeadings,
  upcoming,
} from "./departure";
import { LineBadge } from "./LineBadge";

type Departure = ApiSchemas["DepartureView"];

const departureKey = (departure: Departure) =>
  `${departure.line}-${departure.destination}-${departure.planned_at}`;

/** Group heading of every departure: by type, or by direction, named after its first destination (rule MV6); none without grouping. */
function groupLabels(
  departures: Departure[],
  config: MvgConfig,
  t: ReturnType<typeof useModuleTranslations>,
): Map<Departure, string> {
  const labels = new Map<Departure, string>();
  const grouping = config.grouping ?? "none";
  if (grouping === "none") return labels;
  const types = groupDepartures(departures);
  const several = showsTypeHeadings(types);
  for (const type of types) {
    if (grouping === "type") {
      if (several)
        for (const departure of type.departures) labels.set(departure, t(`transport.${type.type}`));
      continue;
    }
    for (const direction of type.directions) {
      const towards =
        directionName(config, type.type, direction) ??
        t("tile.towards", { destination: direction.destinations[0] ?? "" });
      const label = several ? `${t(`transport.${type.type}`)} · ${towards}` : towards;
      for (const departure of direction.departures) labels.set(departure, label);
    }
  }
  return labels;
}

/** The next departures: minutes to the next one as the figure at 1x1, every departure a line (concept: tiles). */
export function Tile({ instance }: TileProps<MvgConfig>) {
  const t = useModuleTranslations();
  const query = useInstanceQuery<ApiSchemas["DeparturesResponse"]>(instance, "/departures", {
    refetchInterval: refreshIntervalMs(instance.config),
  });
  const now = useNow("minute");
  const departures = query.data ? upcoming(query.data.departures, now) : undefined;
  const config = instance.config;
  const badge = (departure: Departure) => (
    <LineBadge line={departure.line} type={departure.transport_type} config={config} />
  );

  let message: string | undefined;
  if (!departures) message = t("tile.unknown");
  else if (departures.length === 0) message = t("widget.empty");
  if (!departures || message)
    return <TileView label={instance.name} loading={query.isPending} message={message} />;

  const next = departures.find((departure) => !departure.cancelled);
  let figure: TileFigure;
  if (next) {
    const minutes = Math.max(0, minutesUntil(next.realtime_at, now));
    figure = {
      lead: badge(next),
      value: minutes,
      unit: t("tile.minutes"),
      caption: next.destination,
      tone: next.delayed ? "warning" : undefined,
    };
  } else {
    figure = { value: "–", caption: t("widget.cancelled"), tone: "danger" };
  }

  const labels = groupLabels(departures, config, t);
  const lines: TileLine[] = departures.map((departure) => ({
    key: departureKey(departure),
    lead: badge(departure),
    primary: departure.destination,
    struck: departure.cancelled,
    group: labels.get(departure),
    trailing: departure.cancelled ? (
      <span className="text-danger">{t("widget.cancelled")}</span>
    ) : (
      <span className={departure.delayed ? "text-warning" : undefined}>
        {t("tile.in", { minutes: Math.max(0, minutesUntil(departure.realtime_at, now)) })}
      </span>
    ),
  }));

  return <TileView label={instance.name} figure={figure} lines={lines} />;
}
