// SPDX-License-Identifier: MIT
/** WCAG 2.x contrast helpers and a reader for `tokens.css`. */

export type Rgb = [number, number, number];

export function parseHex(hex: string): Rgb {
  const value = hex.trim().replace(/^#/, "");
  const full =
    value.length === 3
      ? value
          .split("")
          .map((c) => c + c)
          .join("")
      : value;
  if (!/^[0-9a-f]{6}$/i.test(full)) throw new Error(`not a hex colour: ${hex}`);
  return [0, 2, 4].map((i) => Number.parseInt(full.slice(i, i + 2), 16)) as Rgb;
}

export function relativeLuminance([r, g, b]: Rgb): number {
  const channel = (v: number) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

export function contrastRatio(a: string, b: string): number {
  const la = relativeLuminance(parseHex(a));
  const lb = relativeLuminance(parseHex(b));
  const [hi, lo] = la >= lb ? [la, lb] : [lb, la];
  return (hi + 0.05) / (lo + 0.05);
}

export type TokenMap = Record<string, string>;

function declarations(block: string): TokenMap {
  const tokens: TokenMap = {};
  for (const match of block.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) {
    const [, name, value] = match;
    if (name && value) tokens[name] = value.trim();
  }
  return tokens;
}

/** Extracts the body of the first block that starts with `opener` (brace matching). */
function blockBody(css: string, opener: string): string {
  const start = css.indexOf(opener);
  if (start < 0) throw new Error(`block not found: ${opener}`);
  const open = css.indexOf("{", start);
  let depth = 0;
  for (let i = open; i < css.length; i++) {
    if (css[i] === "{") depth++;
    else if (css[i] === "}" && --depth === 0) return css.slice(open + 1, i);
  }
  throw new Error(`unterminated block: ${opener}`);
}

export interface ThemeTokens {
  light: TokenMap;
  dark: TokenMap;
  /** Dark values declared for `prefers-color-scheme` (must equal `dark`). */
  darkSystem: TokenMap;
}

export function readThemeTokens(css: string): ThemeTokens {
  const light = declarations(blockBody(css, "@theme static"));
  const dark = declarations(blockBody(css, ':root[data-theme="dark"]'));
  const mediaBody = blockBody(css, "@media (prefers-color-scheme: dark)");
  const darkSystem = declarations(blockBody(mediaBody, ':root:not([data-theme="light"])'));
  return { light, dark, darkSystem };
}

export function colorTokens(map: TokenMap): TokenMap {
  return Object.fromEntries(Object.entries(map).filter(([name]) => name.startsWith("--color-")));
}
