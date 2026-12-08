// SPDX-License-Identifier: MIT

/** Transport types as the backend `TransportType` spells them (shared with mvg) (concept module-transit). */
export const TRANSPORT_TYPES = ["UBAHN", "SBAHN", "BUS", "TRAM", "BAHN", "SCHIFF"] as const;
export type TransportType = (typeof TRANSPORT_TYPES)[number];

/** Badge colours: the design system's category palette (backend `BadgeColor`). */
export const BADGE_COLORS = [
  "blue",
  "green",
  "amber",
  "rose",
  "teal",
  "violet",
  "brown",
  "slate",
] as const;
export type BadgeColor = (typeof BADGE_COLORS)[number];

/** Default colour per transport type; hues far apart so the types read apart at a glance. */
export const DEFAULT_COLORS: Record<TransportType, BadgeColor> = {
  UBAHN: "blue",
  SBAHN: "green",
  BUS: "amber",
  TRAM: "rose",
  BAHN: "slate",
  SCHIFF: "teal",
};

/**
 * Solid badge classes per colour: the palette's strong tone as background, the page surface as
 * text, so both themes keep their contrast. Full literals so that Tailwind finds them.
 */
const BADGE_CLASS: Record<BadgeColor, string> = {
  slate: "bg-category-slate-fg text-surface",
  green: "bg-category-green-fg text-surface",
  teal: "bg-category-teal-fg text-surface",
  blue: "bg-category-blue-fg text-surface",
  violet: "bg-category-violet-fg text-surface",
  rose: "bg-category-rose-fg text-surface",
  amber: "bg-category-amber-fg text-surface",
  brown: "bg-category-brown-fg text-surface",
};

/** Solid dot of a colour (swatches in the config form). */
export const DOT_CLASS: Record<BadgeColor, string> = {
  slate: "bg-category-slate-fg",
  green: "bg-category-green-fg",
  teal: "bg-category-teal-fg",
  blue: "bg-category-blue-fg",
  violet: "bg-category-violet-fg",
  rose: "bg-category-rose-fg",
  amber: "bg-category-amber-fg",
  brown: "bg-category-brown-fg",
};

/** Colour of a transport type: the configured one, else the default (slate for other types). */
export function colorOf(config: Pick<TransitConfig, "colors">, type: string): BadgeColor {
  const known = (TRANSPORT_TYPES as readonly string[]).includes(type);
  return (
    config.colors?.[type as TransportType] ??
    (known ? DEFAULT_COLORS[type as TransportType] : "slate")
  );
}

export function transportBadge(config: Pick<TransitConfig, "colors">, type: string): string {
  return BADGE_CLASS[colorOf(config, type)];
}

/** How the board groups departures (backend `Grouping`); `none` is one list in time order. */
export const GROUPINGS = ["none", "type", "type_direction"] as const;
export type Grouping = (typeof GROUPINGS)[number];

/** The two directions along a line (API `direction`). */
export const DIRECTIONS = ["outward", "return"] as const;
export type Direction = (typeof DIRECTIONS)[number];

/** Own names of the directions of one transport type; a missing one keeps the destinations as heading. */
export type DirectionNames = Partial<Record<Direction, string>>;

/** Fields of the transit configuration (backend `Config`). */
export interface TransitConfig extends Record<string, unknown> {
  station: { id: string; name: string };
  transport_types: TransportType[];
  /** Badge colour per transport type; missing entries use `DEFAULT_COLORS`. */
  colors?: Partial<Record<TransportType, BadgeColor>>;
  /** Missing means `none`. */
  grouping?: Grouping;
  /** Own heading per transport type and direction, used when grouped by direction (rule TR6). */
  direction_names?: Partial<Record<TransportType, DirectionNames>>;
  delay_threshold_minutes?: number;
  refresh_seconds?: number;
}

/** Refresh interval used when the configuration does not set one (backend default). */
export const DEFAULT_REFRESH_SECONDS = 60;

/** Polling interval of the widget in milliseconds (rule TR5: the snapshot is fresh for `refresh_seconds`). */
export function refreshIntervalMs(config: Pick<TransitConfig, "refresh_seconds">): number {
  return (config.refresh_seconds ?? DEFAULT_REFRESH_SECONDS) * 1000;
}

/** Transitous sources page; its usage policy asks for a visible link. */
export const TRANSITOUS_SOURCES_URL = "https://transitous.org/sources/";

/** OpenStreetMap copyright page (ODbL attribution for the geodata). */
export const OSM_COPYRIGHT_URL = "https://www.openstreetmap.org/copyright";
