// SPDX-License-Identifier: MIT
import type { ModuleConfig } from "@/module-sdk";

/** The evaluations an instance can show (`backend/modules/analytics/src/config.rs`). */
export const SECTIONS = ["participation", "tasks", "hours", "delay"] as const;
export type Section = (typeof SECTIONS)[number];

/** The periods of the period select, computed by the server on every request. */
export const PERIODS = ["since_move_in", "month", "quarter", "half_year", "year", "all"] as const;
export type Period = (typeof PERIODS)[number];

export interface AnalyticsConfig extends ModuleConfig {
  sections?: Section[];
  default_period?: Period;
}

/**
 * All evaluations as the form lists them: the enabled ones in their configured order, then the
 * switched-off ones in the default order. Unknown values are ignored.
 */
export function orderedSections(config: AnalyticsConfig): Array<{ id: Section; on: boolean }> {
  const enabled = (config.sections ?? SECTIONS).filter((id) => SECTIONS.includes(id));
  return [
    ...enabled.map((id) => ({ id, on: true })),
    ...SECTIONS.filter((id) => !enabled.includes(id)).map((id) => ({ id, on: false })),
  ];
}

/** The config after switching `id` on or off (switching on appends it) or moving it by `step`. */
export function withSections(
  config: AnalyticsConfig,
  change: { id: Section; on: boolean } | { id: Section; move: -1 | 1 },
): AnalyticsConfig {
  const enabled = orderedSections(config)
    .filter((row) => row.on)
    .map((row) => row.id);
  let next = enabled;
  if ("move" in change) {
    const from = enabled.indexOf(change.id);
    const to = from + change.move;
    if (from < 0 || to < 0 || to >= enabled.length) return config;
    next = [...enabled];
    next.splice(to, 0, ...next.splice(from, 1));
  } else {
    next = change.on
      ? [...enabled.filter((id) => id !== change.id), change.id]
      : enabled.filter((id) => id !== change.id);
  }
  return { ...config, sections: next };
}
