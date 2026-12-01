// SPDX-License-Identifier: MIT
import { describe, expect, it, vi } from "vitest";
import common from "@/messages/de/common.json";

vi.mock("next-intl/server", () => ({
  getLocale: async () => "de",
  getTranslations: async () => (key: "name" | "tagline") => common.app[key],
}));

import manifest from "./manifest";

describe("web app manifest", () => {
  it("has what Android and desktop need to install FLUR standalone", async () => {
    const m = await manifest();
    expect(m).toMatchObject({
      id: "/",
      name: "FLUR",
      short_name: "FLUR",
      start_url: "/",
      scope: "/",
      display: "standalone",
      lang: "de",
    });
    expect(m.theme_color).toMatch(/^#[0-9a-f]{6}$/);
    expect(m.background_color).toMatch(/^#[0-9a-f]{6}$/);
  });

  it("lists 192 and 512 px icons and a maskable one, all served by the icons route", async () => {
    const icons = (await manifest()).icons ?? [];
    expect(icons.map((icon) => [icon.sizes, icon.purpose])).toEqual([
      ["192x192", "any"],
      ["512x512", "any"],
      ["512x512", "maskable"],
    ]);
    for (const icon of icons) expect(icon.src).toMatch(/^\/icons\/icon-.+\.png$/);
  });
});
