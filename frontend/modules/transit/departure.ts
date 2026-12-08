// SPDX-License-Identifier: MIT
import type { ApiSchemas } from "@/module-sdk";
import type { Direction, DirectionNames, TransitConfig, TransportType } from "./config";

type Departure = ApiSchemas["TransitDepartureView"];

const MINUTE_MS = 60_000;

/** Whole minutes from `now` until the realtime departure (floor, negative once it has left). */
export function minutesUntil(realtimeIso: string, now: Date): number {
  return Math.floor((new Date(realtimeIso).getTime() - now.getTime()) / MINUTE_MS);
}

/** How reliable a departure time is (rule TR7): realtime and on time, realtime and late, or timetable only. */
export type TimeTone = "live" | "late" | "planned";

export function timeTone(departure: Departure): TimeTone {
  if (!departure.realtime) return "planned";
  return departure.delayed ? "late" : "live";
}

/** The one colour per `TimeTone`, in tile and detail view alike: green live, amber late, grey timetable. */
export const TIME_CLASS: Record<TimeTone, string> = {
  live: "text-accent",
  late: "text-warning",
  planned: "text-text-muted",
};

/** Departures that have not left yet; keeps a stale snapshot honest. Order is unchanged. */
export function upcoming(departures: Departure[], now: Date): Departure[] {
  return departures.filter((departure) => minutesUntil(departure.realtime_at, now) >= 0);
}

/** The departures of one transport type running the same way, whatever their line. */
export interface DirectionGroup {
  key: string;
  /** Where the direction leads: the distinct destinations of its departures, earliest first. */
  destinations: string[];
  /** The API `direction` of its departures; empty if the upstream gave none. */
  direction: string;
  departures: Departure[];
}

/** The departures of one transport type, in time order and split into directions. */
export interface TypeGroup {
  type: string;
  departures: Departure[];
  directions: DirectionGroup[];
}

/**
 * Groups time-ordered departures by transport type, and within it by direction (the API's
 * `direction`, rule TR6). Types and directions are ordered by their earliest departure, each
 * keeps the time order.
 */
export function groupDepartures(departures: Departure[]): TypeGroup[] {
  const types = new Map<string, TypeGroup>();
  const directions = new Map<string, DirectionGroup>();
  for (const departure of departures) {
    let type = types.get(departure.transport_type);
    if (!type) {
      type = { type: departure.transport_type, departures: [], directions: [] };
      types.set(departure.transport_type, type);
    }
    type.departures.push(departure);
    const key = `${departure.transport_type}\u0000${departure.direction ?? ""}`;
    let direction = directions.get(key);
    if (!direction) {
      direction = {
        key,
        direction: departure.direction ?? "",
        destinations: [],
        departures: [],
      };
      directions.set(key, direction);
      type.directions.push(direction);
    }
    direction.departures.push(departure);
    if (!direction.destinations.includes(departure.destination)) {
      direction.destinations.push(departure.destination);
    }
  }
  return [...types.values()];
}

/** The configured name of a direction (blank ones count as none), if the transport type has one. */
export function directionName(
  config: Pick<TransitConfig, "direction_names">,
  type: string,
  direction: DirectionGroup,
): string | undefined {
  const names: DirectionNames | undefined = config.direction_names?.[type as TransportType];
  const name = names?.[direction.direction as Direction]?.trim();
  return name || undefined;
}

/** Type headings only tell types apart: with a single type there is nothing to tell. */
export function showsTypeHeadings(groups: TypeGroup[]): boolean {
  return groups.length > 1;
}
