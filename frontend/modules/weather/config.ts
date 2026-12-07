// SPDX-License-Identifier: MIT

/** Fields of the weather configuration (backend `Config`). */
export interface WeatherConfig extends Record<string, unknown> {
  location: { name: string; latitude: number; longitude: number };
  refresh_seconds?: number;
}

/** Refresh interval used when the configuration does not set one (backend default). */
export const DEFAULT_REFRESH_SECONDS = 600;

/** Polling interval in milliseconds (rule WE3: the snapshot is fresh for `refresh_seconds`). */
export function refreshIntervalMs(config: Pick<WeatherConfig, "refresh_seconds">): number {
  return (config.refresh_seconds ?? DEFAULT_REFRESH_SECONDS) * 1000;
}
