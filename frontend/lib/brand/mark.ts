// SPDX-License-Identifier: MIT
/**
 * The FLUR monogram as one vector source (brand.md › Name and marks): an "F" on a square, drawn on
 * a 100 × 100 grid. Every rendering (favicon, app icons, the `Monogram` component) uses this path,
 * so the mark looks the same at 16 px and at 512 px.
 *
 * The "F" is 40 wide and 56 high (stem 14, bars 13), shifted 2 units right of the geometric centre
 * because its mass sits on the left. Its corners lie 34.4 units from the centre, inside the 40-unit
 * safe circle of a maskable icon, so the same drawing works rounded and full bleed.
 */
export const MARK_VIEWBOX = "0 0 100 100";

/** The "F" glyph. */
export const MARK_GLYPH = "M32 22H72V35H46V44H68V57H46V78H32Z";

/** Corner radius of the rounded square: `--radius-sm` relative to a 32 px favicon (6/32). */
export const MARK_RADIUS = 18.75;

export type MarkShape = "rounded" | "square";

export interface MarkColors {
  square: string;
  glyph: string;
}

/**
 * The mark as SVG markup. `rounded` for favicons and "any" icons, `square` (full bleed) where the
 * system cuts the shape itself: Apple touch icons and maskable Android icons.
 */
export function markSvg(shape: MarkShape, colors: MarkColors, label = "FLUR"): string {
  const radius = shape === "rounded" ? ` rx="${MARK_RADIUS}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${MARK_VIEWBOX}" role="img" aria-label="${label}"><rect width="100" height="100"${radius} fill="${colors.square}"/><path d="${MARK_GLYPH}" fill="${colors.glyph}"/></svg>`;
}
