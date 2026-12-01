// SPDX-License-Identifier: MIT
import { type TransitConfig, transportBadge } from "./config";

/** The line label on a badge tinted by its transport type (concept module-transit, colours). */
export function LineBadge({
  line,
  type,
  config,
}: {
  line: string;
  type: string;
  config: Pick<TransitConfig, "colors">;
}) {
  return (
    <span
      className={`inline-flex min-w-12 shrink-0 justify-center rounded-sm px-2 py-1 text-md font-semibold ${transportBadge(config, type)}`}
    >
      {line}
    </span>
  );
}
