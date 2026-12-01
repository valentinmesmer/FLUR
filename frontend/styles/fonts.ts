// SPDX-License-Identifier: MIT
import localFont from "next/font/local";

/** Atkinson Hyperlegible Next (SIL OFL, see fonts/OFL.txt): all UI text. 400 and 600 only. */
export const fontSans = localFont({
  src: [
    { path: "./fonts/atkinson-hyperlegible-next-latin-400-normal.woff2", weight: "400" },
    { path: "./fonts/atkinson-hyperlegible-next-latin-600-normal.woff2", weight: "600" },
  ],
  variable: "--font-atkinson-next",
  display: "swap",
});

/** Atkinson Hyperlegible Mono: YAML editor and identifiers. */
export const fontMono = localFont({
  src: [
    { path: "./fonts/atkinson-hyperlegible-mono-latin-400-normal.woff2", weight: "400" },
    { path: "./fonts/atkinson-hyperlegible-mono-latin-600-normal.woff2", weight: "600" },
  ],
  variable: "--font-atkinson-mono",
  display: "swap",
});
