// SPDX-License-Identifier: MIT
"use client";

import { Tile as TileView } from "@/components/ui";
import {
  type ApiSchemas,
  type TileProps,
  useFormat,
  useInstanceQuery,
  useModuleTranslations,
} from "@/module-sdk";
import type { BringConfig } from "./config";
import { sortItems } from "./items";

/** The to-buy items, alphabetical: the count is the figure, each item a line (concept: tiles). */
export function Tile({ instance }: TileProps<BringConfig>) {
  const t = useModuleTranslations();
  const { locale } = useFormat();
  const query = useInstanceQuery<ApiSchemas["ListContents"]>(instance, "/list");
  const items = query.data ? sortItems(query.data.purchase, locale) : undefined;

  let message: string | undefined;
  if (!items) message = t("tile.unknown");
  else if (items.length === 0) message = t("tile.empty");

  return (
    <TileView
      label={instance.name}
      loading={query.isPending}
      message={message}
      figure={{ value: items?.length, caption: t("tile.toBuy") }}
      summary={items && t("tile.summary", { count: items.length })}
      lines={items?.map((item) => ({
        key: item.name,
        primary: item.name,
        secondary: item.specification.join(", "),
      }))}
    />
  );
}
