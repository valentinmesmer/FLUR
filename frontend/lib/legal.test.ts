// SPDX-License-Identifier: MIT
import { afterEach, describe, expect, it, vi } from "vitest";
import { legalLinks, parseLegalUrl } from "./legal";

afterEach(() => {
  vi.unstubAllEnvs();
});

describe("parseLegalUrl", () => {
  it.each([
    [undefined, undefined],
    ["", undefined],
    ["   ", undefined],
    ["/impressum", undefined],
    ["javascript:alert(1)", undefined],
    ["mailto:ops@example.org", undefined],
    ["not a url", undefined],
    ["https://example.org/impressum", "https://example.org/impressum"],
    ["  https://example.org/datenschutz  ", "https://example.org/datenschutz"],
    ["http://localhost:3000/privacy", "http://localhost:3000/privacy"],
  ])("%j -> %j", (input, expected) => {
    expect(parseLegalUrl(input)).toBe(expected);
  });
});

describe("legalLinks", () => {
  it("reads both URLs from the environment", () => {
    vi.stubEnv("FLUR_IMPRINT_URL", "https://example.org/impressum");
    vi.stubEnv("FLUR_PRIVACY_URL", "https://example.org/datenschutz");
    expect(legalLinks()).toEqual({
      imprint: "https://example.org/impressum",
      privacy: "https://example.org/datenschutz",
    });
  });

  it("has no links when nothing is configured", () => {
    vi.stubEnv("FLUR_IMPRINT_URL", "");
    vi.stubEnv("FLUR_PRIVACY_URL", "");
    expect(legalLinks()).toEqual({ imprint: undefined, privacy: undefined });
  });
});
