// SPDX-License-Identifier: MIT
import type { ApiSchemas } from "@/module-sdk";

export type List = ApiSchemas["List"];
export type Item = ApiSchemas["Item"];

/** Path of the list. */
export const LIST_PATH = "/items";

/** The items to buy and the ones ticked off today, each in the order the server sent them. */
export function splitItems(list: List | undefined): { open: Item[]; done: Item[] } {
  const items = list?.items ?? [];
  return { open: items.filter((item) => !item.done), done: items.filter((item) => item.done) };
}

/** An item ticked off or back, as the cache shows it at once (the server answer replaces it). */
export function markTicked(list: List | undefined, id: string, done: boolean): List | undefined {
  if (!list) return list;
  return { items: list.items.map((item) => (item.id === id ? { ...item, done } : item)) };
}
