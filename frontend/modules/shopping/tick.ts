// SPDX-License-Identifier: MIT
"use client";

import { useToast } from "@/components/ui";
import { type ModuleInstance, useInstanceMutation, useModuleErrorMessage } from "@/module-sdk";
import { type Item, LIST_PATH, type List, markTicked } from "./items";

/**
 * Ticking an item off or back, for widget and tile: shown at once in the list, rolled back with a
 * toast when the server refuses.
 */
export function useTick(instance: Pick<ModuleInstance, "id">, item: Item) {
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  return useInstanceMutation<Item, { done: boolean }, List>(instance, `/items/${item.id}`, {
    method: "PATCH",
    optimistic: {
      path: LIST_PATH,
      update: (current, { done }) => markTicked(current, item.id, done),
    },
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });
}
