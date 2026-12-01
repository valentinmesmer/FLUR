// SPDX-License-Identifier: MIT
import type { ApiSchemas } from "@/module-sdk";

/** Items of the to-buy list in the order every view shows them: alphabetical, case-insensitive. */
export function sortItems(items: ApiSchemas["Item"][], locale: string): ApiSchemas["Item"][] {
  return [...items].sort((a, b) => a.name.localeCompare(b.name, locale, { sensitivity: "base" }));
}
