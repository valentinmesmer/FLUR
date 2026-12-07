// SPDX-License-Identifier: MIT
"use client";

import { TileToggle, Tile as TileView } from "@/components/ui";
import { type TileProps, useInstanceQuery, useModuleTranslations } from "@/module-sdk";
import type { ShoppingConfig } from "./config";
import { type Item, LIST_PATH, type List, splitItems } from "./items";
import { useTick } from "./tick";

/**
 * What is left to buy: the count is the figure, each item a line that is ticked off right here.
 * What was bought is not shown here, only in the widget.
 */
export function Tile({ instance }: TileProps<ShoppingConfig>) {
  const t = useModuleTranslations();
  const query = useInstanceQuery<List>(instance, LIST_PATH);
  const { open } = splitItems(query.data);

  const line = (item: Item) => ({
    key: item.id,
    primary: item.name,
    toggle: <ItemToggle instance={instance} item={item} />,
  });
  const lines = open.map(line);

  let message: string | undefined;
  if (!query.data) message = t("tile.unknown");
  else if (lines.length === 0) message = t("tile.empty");

  return (
    <TileView
      label={instance.name}
      loading={query.isPending}
      message={message}
      figure={{ value: open.length, caption: t("tile.toBuy") }}
      summary={open.length > 0 ? t("tile.summary", { count: open.length }) : t("tile.allDone")}
      lines={lines}
    />
  );
}

function ItemToggle({
  instance,
  item,
}: {
  instance: TileProps<ShoppingConfig>["instance"];
  item: Item;
}) {
  const t = useModuleTranslations();
  const tick = useTick(instance, item);
  return (
    <TileToggle
      label={t(item.done ? "widget.untick" : "widget.tick", { name: item.name })}
      checked={item.done}
      disabled={tick.isPending}
      onToggle={() => tick.mutate({ done: !item.done })}
    />
  );
}
