// SPDX-License-Identifier: MIT
"use client";

import { useSyncExternalStore } from "react";
import type { Layout } from "./queries";

/** From here on a screen is a computer or tablet (`sm`, 40 rem); below it is a phone. */
const DESKTOP_QUERY = "(min-width: 40rem)";

function subscribe(onChange: () => void): () => void {
  const media = window.matchMedia(DESKTOP_QUERY);
  media.addEventListener("change", onChange);
  return () => media.removeEventListener("change", onChange);
}

/**
 * The layout of the device a person is on: `phone` or `desktop`. `null` until the screen is
 * measured (on the server), so nothing renders in a guessed layout and flips afterwards.
 */
export function useDeviceLayout(): Extract<Layout, "phone" | "desktop"> | null {
  return useSyncExternalStore(
    subscribe,
    () => (window.matchMedia(DESKTOP_QUERY).matches ? "desktop" : "phone"),
    () => null,
  );
}
