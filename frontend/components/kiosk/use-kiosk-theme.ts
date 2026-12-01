// SPDX-License-Identifier: MIT
"use client";

import { useEffect, useState } from "react";
import { useTheme } from "@/components/ui";
import type { KioskSettings } from "@/components/view/queries";
import { kioskTheme, SCHEDULE_TICK_MS } from "./schedule";

/**
 * Keeps the theme on the kiosk schedule of the tenant view (K6): re-evaluated every 30 s and
 * applied through the design system's `setTransientTheme` (no `flur-theme` write). `settings: undefined` means "not loaded yet"
 * and changes nothing, so the screen never flips to the defaults before the real settings arrive.
 */
export function useKioskTheme(
  settings: KioskSettings | null | undefined,
  timeZone: string | undefined,
  loaded: boolean,
): void {
  const { theme, setTransientTheme } = useTheme();
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), SCHEDULE_TICK_MS);
    return () => clearInterval(timer);
  }, []);

  const desired = kioskTheme(settings, now, timeZone);
  useEffect(() => {
    if (loaded && theme !== desired) setTransientTheme(desired);
  }, [loaded, theme, desired, setTransientTheme]);
}
