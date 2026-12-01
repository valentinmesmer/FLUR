// SPDX-License-Identifier: MIT
import type { MetadataRoute } from "next";
import { getLocale, getTranslations } from "next-intl/server";
import { APP_ICONS } from "@/lib/brand/mark-image";
import { BRAND_COLORS } from "@/styles/brand";

/**
 * The web app manifest (`/manifest.webmanifest`): makes FLUR installable on Android and desktop
 * (Chrome, Edge, Samsung Internet) and names it on iOS. Opens on `/`, which leads to the last flat,
 * standalone without browser chrome; no service worker (concept frontend-architecture › PWA).
 */
export default async function manifest(): Promise<MetadataRoute.Manifest> {
  const locale = await getLocale();
  const t = await getTranslations("common.app");
  return {
    id: "/",
    name: t("name"),
    short_name: t("name"),
    description: t("tagline"),
    lang: locale,
    dir: "ltr",
    start_url: "/",
    scope: "/",
    display: "standalone",
    background_color: BRAND_COLORS.background,
    theme_color: BRAND_COLORS.surfaceLight,
    categories: ["lifestyle", "productivity"],
    icons: Object.entries(APP_ICONS).map(([file, icon]) => ({
      src: `/icons/${file}`,
      sizes: `${icon.size}x${icon.size}`,
      type: "image/png",
      purpose: icon.purpose,
    })),
  };
}
