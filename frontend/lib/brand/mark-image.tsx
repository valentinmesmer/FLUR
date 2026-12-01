// SPDX-License-Identifier: MIT
import { BRAND_COLORS } from "@/styles/brand";
import { MARK_GLYPH, MARK_RADIUS, MARK_VIEWBOX, type MarkShape } from "./mark";

/** Square pixel sizes of the PNG app icons. */
export const ICON_SIZES = { touch: 180, small: 192, large: 512 } as const;

/**
 * The monogram as a `next/og` image tree (PNG app icons): the same path as `markSvg`, at `size`
 * pixels. Inline styles, because `ImageResponse` renders outside the app's CSS.
 */
export function MarkImage({ size, shape }: { size: number; shape: MarkShape }) {
  return (
    <div
      style={{
        display: "flex",
        width: size,
        height: size,
        background: BRAND_COLORS.accent,
        borderRadius: shape === "rounded" ? (size * MARK_RADIUS) / 100 : 0,
      }}
    >
      <svg width={size} height={size} viewBox={MARK_VIEWBOX} aria-hidden="true">
        <path d={MARK_GLYPH} fill={BRAND_COLORS.accentContrast} />
      </svg>
    </div>
  );
}

/**
 * The PNG icons of the web app manifest, served at `/icons/<file>`: rounded for "any" (launcher,
 * install dialog), full bleed for "maskable" (Android cuts its own shape).
 */
export const APP_ICONS = {
  "icon-192.png": { size: ICON_SIZES.small, shape: "rounded", purpose: "any" },
  "icon-512.png": { size: ICON_SIZES.large, shape: "rounded", purpose: "any" },
  "icon-maskable-512.png": { size: ICON_SIZES.large, shape: "square", purpose: "maskable" },
} as const satisfies Record<
  string,
  { size: number; shape: MarkShape; purpose: "any" | "maskable" }
>;
