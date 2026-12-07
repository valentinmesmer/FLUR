// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { parseEnabledLocales } from "./config";
import { loadCoreMessages, loadModuleMessages } from "./messages";
import { matchLocale, parseAcceptLanguage, resolveLocale } from "./resolve";

const enabled = ["de", "en"];

describe("parseEnabledLocales", () => {
  it("defaults to de", () => {
    expect(parseEnabledLocales(undefined)).toEqual(["de"]);
    expect(parseEnabledLocales("  ")).toEqual(["de"]);
  });

  it("splits, trims, lower-cases and de-duplicates", () => {
    expect(parseEnabledLocales("de, EN,de")).toEqual(["de", "en"]);
  });
});

describe("parseAcceptLanguage", () => {
  it("orders by quality and drops q=0", () => {
    expect(parseAcceptLanguage("en;q=0.5, fr;q=0, de-AT, es;q=0.7")).toEqual(["de-AT", "es", "en"]);
  });

  it("handles missing header", () => {
    expect(parseAcceptLanguage(null)).toEqual([]);
  });
});

describe("matchLocale", () => {
  it("matches region variants to the base locale", () => {
    expect(matchLocale("de-AT", enabled)).toBe("de");
    expect(matchLocale("EN_us", enabled)).toBe("en");
    expect(matchLocale("fr", enabled)).toBeUndefined();
  });
});

describe("resolveLocale", () => {
  it("prefers user locale over tenant locale over Accept-Language", () => {
    expect(
      resolveLocale({ userLocale: "en", tenantLocale: "de", acceptLanguage: "de", enabled }),
    ).toBe("en");
    expect(resolveLocale({ tenantLocale: "en", acceptLanguage: "de", enabled })).toBe("en");
    expect(resolveLocale({ acceptLanguage: "en-GB,de;q=0.5", enabled })).toBe("en");
  });

  it("skips sources that are not enabled", () => {
    expect(
      resolveLocale({ userLocale: "fr", tenantLocale: "it", acceptLanguage: "en", enabled }),
    ).toBe("en");
  });

  it("falls back to the first enabled locale", () => {
    expect(resolveLocale({ acceptLanguage: "fr", enabled })).toBe("de");
    expect(resolveLocale({ enabled: ["en", "de"] })).toBe("en");
  });

  it("with only de enabled always resolves to de", () => {
    expect(resolveLocale({ userLocale: "en", acceptLanguage: "en", enabled: ["de"] })).toBe("de");
  });
});

describe("message loading", () => {
  it("loads core catalogs per area and skips missing areas", async () => {
    const messages = await loadCoreMessages("de");
    expect(messages.common).toBeDefined();
    expect(messages.errors).toBeDefined();
    const onlyCommon = async (_locale: string, area: string) => {
      if (area === "common") return { default: { a: "b" } };
      throw new Error("not found");
    };
    expect(await loadCoreMessages("de", onlyCommon)).toEqual({ common: { a: "b" } });
  });

  it("namespaces module catalogs under modules.<type>", async () => {
    const importer = async (type: string, locale: string) => {
      if (type === "clock" && locale === "de") return { default: { title: "Uhr" } };
      throw new Error("not found");
    };
    expect(await loadModuleMessages("de", ["clock", "shopping"], importer)).toEqual({
      modules: { clock: { title: "Uhr" } },
    });
    expect(await loadModuleMessages("de", [], importer)).toEqual({});
  });
});
