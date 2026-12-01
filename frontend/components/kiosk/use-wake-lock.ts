// SPDX-License-Identifier: MIT
"use client";

import { useEffect } from "react";

/**
 * Keeps the screen on while the kiosk is visible (K6). Where the Screen Wake Lock API is missing
 * (or refuses), the kiosk simply runs without it. The lock is re-acquired when the tab comes back.
 */
export function useWakeLock(): void {
  useEffect(() => {
    if (typeof navigator === "undefined" || !("wakeLock" in navigator)) return;
    let active = true;
    let sentinel: WakeLockSentinel | null = null;

    const acquire = async () => {
      try {
        const lock = await navigator.wakeLock.request("screen");
        if (active) sentinel = lock;
        else await lock.release();
      } catch {
        // Refused (battery saver, policy): nothing to do.
      }
    };
    const onVisible = () => {
      if (document.visibilityState === "visible" && (!sentinel || sentinel.released)) {
        void acquire();
      }
    };

    void acquire();
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      active = false;
      document.removeEventListener("visibilitychange", onVisible);
      void sentinel?.release().catch(() => undefined);
    };
  }, []);
}
