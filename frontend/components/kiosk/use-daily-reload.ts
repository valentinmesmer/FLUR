// SPDX-License-Identifier: MIT
"use client";

import { useEffect } from "react";
import { msUntil, RELOAD_AT } from "./schedule";

/**
 * Reloads the kiosk page once a day at 04:00 tenant time (K6): memory and any drifted state are
 * cleared while nobody looks. Waits until the tenant time zone is known.
 */
export function useDailyReload(timeZone: string | undefined): void {
  useEffect(() => {
    if (!timeZone) return;
    const timer = setTimeout(
      () => window.location.reload(),
      msUntil(new Date(), timeZone, RELOAD_AT),
    );
    return () => clearTimeout(timer);
  }, [timeZone]);
}
