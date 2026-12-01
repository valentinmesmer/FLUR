// SPDX-License-Identifier: MIT
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { BRAND_COLOR_TOKENS, BRAND_COLORS } from "./brand";
import { readThemeTokens } from "./contrast";

const tokens = readThemeTokens(readFileSync(join(process.cwd(), "styles/tokens.css"), "utf8"));

describe("brand colours", () => {
  it.each(Object.entries(BRAND_COLOR_TOKENS))("%s mirrors its token", (name, [theme, token]) => {
    const value = tokens[theme][token];
    expect(value?.toLowerCase()).toBe(BRAND_COLORS[name as keyof typeof BRAND_COLORS]);
  });
});
