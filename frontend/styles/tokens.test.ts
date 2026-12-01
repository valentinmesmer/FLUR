// SPDX-License-Identifier: MIT
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { colorTokens, contrastRatio, parseHex, readThemeTokens } from "./contrast";

const css = readFileSync(join(process.cwd(), "styles/tokens.css"), "utf8");
const tokens = readThemeTokens(css);
const CATEGORIES = ["slate", "green", "teal", "blue", "violet", "rose", "amber", "brown"];

/** `[foreground, background, minimum ratio]` pairs from the design-system doc. */
const BACKGROUNDS = ["--color-bg", "--color-surface", "--color-surface-sunken"] as const;

function pairs(): Array<[string, string, number]> {
  const list: Array<[string, string, number]> = [];
  for (const bg of BACKGROUNDS) {
    list.push(["--color-text", bg, 7]);
    list.push(["--color-text-muted", bg, 4.5]);
    list.push(["--color-accent", bg, 4.5]);
    list.push(["--color-warning", bg, 4.5]);
    list.push(["--color-danger", bg, 4.5]);
  }
  list.push(["--color-accent-contrast", "--color-accent", 4.5]);
  list.push(["--color-text", "--color-accent-soft", 7]);
  list.push(["--color-text-muted", "--color-accent-soft", 4.5]);
  list.push(["--color-accent", "--color-accent-soft", 4.5]);
  for (const name of CATEGORIES) {
    list.push([`--color-category-${name}-fg`, `--color-category-${name}-bg`, 4.5]);
    list.push([`--color-category-${name}-fg`, "--color-surface", 4.5]);
  }
  return list;
}

describe("contrast helpers", () => {
  it("matches the WCAG reference values", () => {
    expect(contrastRatio("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrastRatio("#777777", "#ffffff")).toBeCloseTo(4.48, 2);
    expect(contrastRatio("#ffffff", "#ffffff")).toBeCloseTo(1, 5);
  });

  it("parses short and long hex", () => {
    expect(parseHex("#fff")).toEqual([255, 255, 255]);
    expect(parseHex("#1d1c1a")).toEqual([29, 28, 26]);
    expect(() => parseHex("red")).toThrow();
  });
});

describe("token file", () => {
  it("declares every colour token of the doc in light and dark", () => {
    const light = Object.keys(colorTokens(tokens.light)).sort();
    expect(light.length).toBeGreaterThanOrEqual(12 + CATEGORIES.length * 2);
    expect(Object.keys(colorTokens(tokens.dark)).sort()).toEqual(light);
  });

  it("keeps the explicit and the system dark theme identical", () => {
    expect(colorTokens(tokens.darkSystem)).toEqual(colorTokens(tokens.dark));
  });

  it("only uses hex colours", () => {
    for (const map of [tokens.light, tokens.dark]) {
      for (const [name, value] of Object.entries(colorTokens(map))) {
        if (name === "--color-*") continue;
        expect(value, name).toMatch(/^#[0-9a-f]{6}$/i);
      }
    }
  });
});

describe.each([
  ["light", tokens.light],
  ["dark", tokens.dark],
] as const)("WCAG contrast (%s)", (_theme, map) => {
  it.each(pairs())("%s on %s is at least %s:1", (fg, bg, minimum) => {
    const foreground = map[fg];
    const background = map[bg];
    expect(foreground, fg).toBeDefined();
    expect(background, bg).toBeDefined();
    const ratio = contrastRatio(foreground as string, background as string);
    expect(ratio, `${fg} on ${bg} = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(minimum);
  });
});
