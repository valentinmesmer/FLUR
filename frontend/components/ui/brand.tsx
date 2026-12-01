// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { MARK_GLYPH, MARK_RADIUS, MARK_VIEWBOX } from "@/lib/brand/mark";
import { cn } from "./cn";

/** Wordmark: "FLUR" in 600 weight, letter spacing 0.08 em. */
export function Wordmark({ className }: { className?: string }) {
  const t = useTranslations("ui.brand");
  return <span className={cn("font-semibold tracking-wordmark", className)}>{t("wordmark")}</span>;
}

/**
 * The monogram: the "F" on a Flurgrün square, from the same vector as favicon and app icons
 * (`lib/brand/mark.ts`), so it is sharp at every size. Decorative; size it with `className`.
 */
export function Monogram({ className }: { className?: string }) {
  return (
    <svg
      viewBox={MARK_VIEWBOX}
      aria-hidden="true"
      focusable="false"
      className={cn("size-10 shrink-0", className)}
    >
      <rect width="100" height="100" rx={MARK_RADIUS} className="fill-accent" />
      <path d={MARK_GLYPH} className="fill-accent-contrast" />
    </svg>
  );
}
