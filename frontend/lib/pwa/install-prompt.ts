// SPDX-License-Identifier: MIT
"use client";

import { useSyncExternalStore } from "react";

/** The non-standard event Chromium browsers fire when FLUR can be installed. */
interface BeforeInstallPromptEvent extends Event {
  prompt(): Promise<void>;
  userChoice: Promise<{ outcome: "accepted" | "dismissed" }>;
}

/*
 * The browser fires `beforeinstallprompt` once, possibly before any page component mounts, so the
 * listener is registered when this module loads (the app shell imports it) and the event is kept
 * until the user installs or the browser reports `appinstalled`. Browser-only state; it affects no
 * data.
 */
let deferred: BeforeInstallPromptEvent | null = null;
const listeners = new Set<() => void>();
const emit = () => {
  for (const listener of listeners) listener();
};

if (typeof window !== "undefined") {
  window.addEventListener("beforeinstallprompt", (event) => {
    event.preventDefault();
    deferred = event as BeforeInstallPromptEvent;
    emit();
  });
  window.addEventListener("appinstalled", () => {
    deferred = null;
    emit();
  });
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Whether the browser offered installation and it has not happened yet. */
export function useInstallPromptReady(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => deferred !== null,
    () => false,
  );
}

/** Opens the browser's install dialog; `true` when the user installed. */
export async function promptInstall(): Promise<boolean> {
  const event = deferred;
  if (!event) return false;
  await event.prompt();
  const { outcome } = await event.userChoice;
  // The event is single-use either way.
  deferred = null;
  emit();
  return outcome === "accepted";
}
