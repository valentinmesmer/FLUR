// SPDX-License-Identifier: MIT
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { BRAND_COLORS } from "@/styles/brand";
import { MARK_GLYPH, markSvg } from "./mark";

/** The corner points of the "F" path, which uses only M (x y), H (x) and V (y) commands. */
function glyphPoints(path: string): Array<[number, number]> {
  const points: Array<[number, number]> = [];
  let x = 0;
  let y = 0;
  for (const [, command, first, second] of path.matchAll(/([MHV])([\d.]+)(?:\s([\d.]+))?/g)) {
    if (command === "M") {
      x = Number(first);
      y = Number(second);
    } else if (command === "H") x = Number(first);
    else y = Number(first);
    points.push([x, y]);
  }
  return points;
}

describe("monogram", () => {
  it("the favicon file is the shared vector, rounded", () => {
    const file = readFileSync(join(process.cwd(), "app/icon.svg"), "utf8").trim();
    expect(file).toBe(
      markSvg("rounded", { square: BRAND_COLORS.accent, glyph: BRAND_COLORS.accentContrast }),
    );
  });

  it("the full-bleed variant has no corner radius", () => {
    expect(markSvg("square", { square: "a", glyph: "b" })).not.toContain("rx=");
  });

  it("keeps the F inside the maskable safe circle (radius 40 around the centre)", () => {
    const points = glyphPoints(MARK_GLYPH);
    expect(points).toHaveLength(10);
    for (const [x, y] of points) {
      expect(Math.hypot(x - 50, y - 50)).toBeLessThan(40);
    }
  });
});
