// SPDX-License-Identifier: MIT
"use client";

import { useToast } from "@/components/ui";
import { type ModuleInstance, useInstanceMutation, useModuleErrorMessage } from "@/module-sdk";
import { type Calendar, type Entry, type EntryChange, markTicked } from "./entries";

/**
 * Ticking a todo off or back, for widget and tile: shown at once in the list queried at `path`,
 * rolled back with a toast when the server refuses.
 */
export function useTick(instance: Pick<ModuleInstance, "id">, entry: Entry, path: string) {
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  return useInstanceMutation<Entry, EntryChange, Calendar>(instance, `/entries/${entry.id ?? ""}`, {
    method: "PATCH",
    optimistic: {
      path,
      update: (current, { done }) =>
        entry.id ? markTicked(current, entry.id, done ?? false) : current,
    },
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });
}
