// SPDX-License-Identifier: MIT
"use client";

import { useLocale } from "next-intl";
import { browserTimeZone, createFormatter } from "@/lib/format";
import { dateInZone } from "./domain";
import { useTenantView } from "./queries";

/** Today as `YYYY-MM-DD` in the flat's time zone (browser zone until the flat has loaded). */
export function useTodayInTenantZone(): string {
  const { data } = useTenantView();
  return dateInZone(new Date(), data?.timezone ?? browserTimeZone());
}

/**
 * Date-time formatter for platform views (`/admin/...`), which have no flat and therefore no
 * flat time zone: the browser zone and the active locale.
 */
export function usePlatformFormat() {
  const locale = useLocale();
  return createFormatter({ locale, timeZone: browserTimeZone() });
}

/** Date-time formatter in the flat's time zone and the active locale. */
export function useTenantFormat() {
  const locale = useLocale();
  const { data } = useTenantView();
  return createFormatter({ locale, timeZone: data?.timezone ?? browserTimeZone() });
}
