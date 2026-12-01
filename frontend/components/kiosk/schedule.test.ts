// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { kioskTheme, msUntil, parseClock, secondsOfDay } from "./schedule";

const BERLIN = "Europe/Berlin";
/** 13 Nov 2026 is CET (UTC+1): local 21:59 is 20:59 UTC. */
const at = (utc: string) => new Date(utc);

describe("parseClock", () => {
  it("reads HH:MM and rejects everything else", () => {
    expect(parseClock("00:00")).toBe(0);
    expect(parseClock("22:00")).toBe(1320);
    expect(parseClock("23:59")).toBe(1439);
    for (const bad of ["24:00", "6:00", "22:60", "2200", "", undefined]) {
      expect(parseClock(bad)).toBeNull();
    }
  });
});

describe("secondsOfDay", () => {
  it("uses the tenant time zone, not UTC", () => {
    expect(secondsOfDay(at("2026-11-13T20:59:30Z"), BERLIN)).toBe(21 * 3600 + 59 * 60 + 30);
    expect(secondsOfDay(at("2026-11-13T20:59:30Z"), "UTC")).toBe(20 * 3600 + 59 * 60 + 30);
  });

  it("falls back to the device zone for an unknown zone", () => {
    expect(() => secondsOfDay(at("2026-11-13T12:00:00Z"), "Not/AZone")).not.toThrow();
  });
});

describe("kioskTheme (auto, 22:00-06:00 tenant time, K6)", () => {
  const auto = { theme: "auto" as const, dark_from: "22:00", dark_to: "06:00" };
  // Golden times in Europe/Berlin, given in UTC.
  const cases: [string, "light" | "dark"][] = [
    ["2026-11-13T20:59:00Z", "light"], // 21:59
    ["2026-11-13T21:00:00Z", "dark"], // 22:00
    ["2026-11-13T23:30:00Z", "dark"], // 00:30 next day
    ["2026-11-14T04:59:00Z", "dark"], // 05:59
    ["2026-11-14T05:00:00Z", "light"], // 06:00 (end is exclusive)
    ["2026-11-14T11:00:00Z", "light"], // 12:00
  ];
  it.each(cases)("%s is %s", (utc, expected) => {
    expect(kioskTheme(auto, at(utc), BERLIN)).toBe(expected);
  });

  it("follows the tenant zone: 22:30 in UTC is 23:30 in Berlin (dark either way)", () => {
    expect(kioskTheme(auto, at("2026-11-13T22:30:00Z"), "UTC")).toBe("dark");
    expect(kioskTheme(auto, at("2026-11-13T22:30:00Z"), BERLIN)).toBe("dark");
    // 21:30 UTC is 22:30 in Berlin (dark), but 21:30 in UTC (light).
    expect(kioskTheme(auto, at("2026-11-13T21:30:00Z"), BERLIN)).toBe("dark");
    expect(kioskTheme(auto, at("2026-11-13T21:30:00Z"), "UTC")).toBe("light");
  });

  it("fixed choices ignore the time", () => {
    expect(kioskTheme({ ...auto, theme: "light" }, at("2026-11-14T00:30:00Z"), BERLIN)).toBe(
      "light",
    );
    expect(kioskTheme({ ...auto, theme: "dark" }, at("2026-11-13T12:00:00Z"), BERLIN)).toBe("dark");
  });

  it("a window inside one day does not wrap", () => {
    const window = { theme: "auto" as const, dark_from: "13:00", dark_to: "15:00" };
    expect(kioskTheme(window, at("2026-11-13T11:30:00Z"), BERLIN)).toBe("light"); // 12:30 Berlin
    expect(kioskTheme(window, at("2026-11-13T12:30:00Z"), BERLIN)).toBe("dark"); // 13:30 Berlin
    expect(kioskTheme(window, at("2026-11-13T13:30:00Z"), BERLIN)).toBe("dark"); // 14:30 Berlin
    expect(kioskTheme(window, at("2026-11-13T14:00:00Z"), BERLIN)).toBe("light"); // 15:00 Berlin
  });

  it("equal or malformed times never darken the screen", () => {
    const same = { theme: "auto" as const, dark_from: "10:00", dark_to: "10:00" };
    expect(kioskTheme(same, at("2026-11-13T09:30:00Z"), BERLIN)).toBe("light");
    const broken = { theme: "auto" as const, dark_from: "25:00", dark_to: "06:00" };
    expect(kioskTheme(broken, at("2026-11-13T21:30:00Z"), BERLIN)).toBe("light");
  });

  it("missing settings use the defaults", () => {
    expect(kioskTheme(null, at("2026-11-13T21:30:00Z"), BERLIN)).toBe("dark");
    expect(kioskTheme(undefined, at("2026-11-13T12:00:00Z"), BERLIN)).toBe("light");
    expect(kioskTheme({}, at("2026-11-13T21:30:00Z"), BERLIN)).toBe("dark");
  });
});

describe("msUntil (daily reload at 04:00, K6)", () => {
  it("counts down to the next 04:00 tenant time", () => {
    // 03:59:50 Berlin
    expect(msUntil(at("2026-11-14T02:59:50Z"), BERLIN, "04:00")).toBe(10_000);
    // 04:00:01 Berlin: the next reload is tomorrow
    expect(msUntil(at("2026-11-14T03:00:01Z"), BERLIN, "04:00")).toBe(86_399_000);
  });

  it("exactly 04:00 means a full day, so a reload never repeats", () => {
    expect(msUntil(at("2026-11-14T03:00:00Z"), BERLIN, "04:00")).toBe(86_400_000);
  });

  it("keeps milliseconds", () => {
    expect(msUntil(at("2026-11-14T02:59:59.500Z"), BERLIN, "04:00")).toBe(500);
  });
});
