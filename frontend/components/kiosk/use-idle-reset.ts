// SPDX-License-Identifier: MIT
"use client";

import { useEffect } from "react";

/** Seconds without touch before an opened tile goes back to the home screen (K7). */
export const IDLE_RESET_MS = 60_000;

/**
 * Calls `onIdle` once after `ms` without user input while `active`. Any pointer, key or scroll
 * event restarts the countdown. Nothing runs while inactive.
 */
export function useIdleReset(active: boolean, onIdle: () => void, ms: number = IDLE_RESET_MS) {
  useEffect(() => {
    if (!active) return;
    let timer = window.setTimeout(onIdle, ms);
    const restart = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(onIdle, ms);
    };
    const events = ["pointerdown", "pointermove", "keydown", "wheel", "scroll"] as const;
    for (const name of events)
      window.addEventListener(name, restart, { capture: true, passive: true });
    return () => {
      window.clearTimeout(timer);
      for (const name of events) window.removeEventListener(name, restart, { capture: true });
    };
  }, [active, onIdle, ms]);
}
