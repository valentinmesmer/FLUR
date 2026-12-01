// SPDX-License-Identifier: MIT
/**
 * Brand colours that browsers and operating systems need outside CSS: app icons, the web app
 * manifest and `theme-color`. They mirror tokens in `tokens.css` (brand.md › Colour roles);
 * `brand.test.ts` keeps them equal, so `tokens.css` stays the one place to change a colour.
 */
export const BRAND_COLORS = {
  /** Flurgrün (`--color-accent`, light): the icon square. */
  accent: "#2f6b4f",
  /** `--color-accent-contrast` (light): the "F" on the square. */
  accentContrast: "#ffffff",
  /** Papier (`--color-bg`, light): splash background of the installed app. */
  background: "#f4f2ed",
  /** Blatt (`--color-surface`): the phone top bar, so the system bar continues it. */
  surfaceLight: "#fbfaf7",
  surfaceDark: "#1c1b19",
} as const;

/** Which token each brand colour mirrors, and from which theme. */
export const BRAND_COLOR_TOKENS = {
  accent: ["light", "--color-accent"],
  accentContrast: ["light", "--color-accent-contrast"],
  background: ["light", "--color-bg"],
  surfaceLight: ["light", "--color-surface"],
  surfaceDark: ["dark", "--color-surface"],
} as const satisfies Record<keyof typeof BRAND_COLORS, readonly ["light" | "dark", string]>;
