// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import {
  auditCatalogKey,
  canMoveInAgain,
  canMoveOut,
  dateInZone,
  displayNameOf,
  formatDay,
  inviteLink,
  linkableResidents,
  occupiesOn,
  type ResidentView,
  residencyStatus,
  slugify,
  staysProblem,
} from "./domain";

const resident = (id: string, entry: string, exit?: string | null) =>
  residentWithStays(id, [{ entry_date: entry, exit_date: exit ?? null }]);

const residentWithStays = (id: string, stays: { entry_date: string; exit_date: string | null }[]) =>
  ({
    id,
    entry_date: stays[0]?.entry_date,
    exit_date: stays[stays.length - 1]?.exit_date ?? null,
    stays,
    first_name: id,
    last_name: "x",
    display_name: id,
  }) as ResidentView;

describe("occupiesOn (B1, B2)", () => {
  it("counts the move-out day as free", () => {
    const r = resident("r1", "2026-01-01", "2026-11-16");
    expect(occupiesOn(r, "2026-11-15")).toBe(true);
    expect(occupiesOn(r, "2026-11-16")).toBe(false);
  });

  it("keeps open-ended residents in the flat", () => {
    expect(occupiesOn(resident("r1", "2026-01-01"), "2026-11-12")).toBe(true);
  });
});

describe("residencies (E10)", () => {
  const twice = residentWithStays("r1", [
    { entry_date: "2023-10-01", exit_date: "2025-01-01" },
    { entry_date: "2026-03-01", exit_date: null },
  ]);

  it("occupies only inside a stay, not in the gap between two", () => {
    expect(occupiesOn(twice, "2025-06-01")).toBe(false);
    expect(occupiesOn(twice, "2026-11-12")).toBe(true);
  });

  it.each([
    ["living there", resident("r1", "2026-01-01"), "active"],
    ["gone", resident("r1", "2023-01-01", "2026-09-01"), "left"],
    ["moves in later and out again", resident("r1", "2027-01-01", "2027-06-01"), "upcoming"],
    ["back after a gap", twice, "active"],
  ])("%s", (_name, row, status) => {
    expect(residencyStatus(row, "2026-12-07")).toBe(status);
  });

  it("offers the move-out until the latest stay is over", () => {
    expect(canMoveOut(resident("r1", "2026-01-01"), "2026-12-07")).toBe(true);
    expect(canMoveOut(resident("r1", "2027-01-01", "2027-06-01"), "2026-12-07")).toBe(true);
    expect(canMoveOut(resident("r1", "2023-01-01", "2026-09-01"), "2026-12-07")).toBe(false);
  });

  it("offers moving in again only to residents who are gone", () => {
    expect(canMoveInAgain(resident("r1", "2023-01-01", "2026-09-01"), "2026-12-07")).toBe(true);
    expect(canMoveInAgain(resident("r1", "2026-01-01"), "2026-12-07")).toBe(false);
    expect(canMoveInAgain(resident("r1", "2027-01-01", "2027-06-01"), "2026-12-07")).toBe(false);
  });
});

describe("staysProblem", () => {
  const stay = (entry_date: string, exit_date = "") => ({ entry_date, exit_date });
  it("accepts ordered stays, also back to back and with an open last stay", () => {
    expect(staysProblem([stay("2026-01-01", "2026-06-01"), stay("2026-06-01")])).toBeNull();
    expect(staysProblem([stay("2026-06-01"), stay("2026-01-01", "2026-06-01")])).toBeNull();
  });
  it("names what is wrong", () => {
    expect(staysProblem([])).toBe("empty");
    expect(staysProblem([stay("")])).toBe("missingEntry");
    expect(staysProblem([stay("2026-06-02", "2026-06-01")])).toBe("beforeEntry");
    expect(staysProblem([stay("2026-01-01", "2026-06-02"), stay("2026-06-01")])).toBe("overlap");
    expect(staysProblem([stay("2026-01-01"), stay("2027-01-01")])).toBe("overlap");
  });
});

describe("dateInZone", () => {
  it("uses the tenant time zone, not the runtime zone", () => {
    // 23:30 UTC on 11 Nov is already 12 Nov in Berlin.
    const instant = new Date("2026-11-11T23:30:00Z");
    expect(dateInZone(instant, "Europe/Berlin")).toBe("2026-11-12");
    expect(dateInZone(instant, "UTC")).toBe("2026-11-11");
  });
});

describe("input rules", () => {
  it("maps audit keys to catalog keys and builds invitation links", () => {
    expect(auditCatalogKey("residents.resident.moved_in")).toBe("residents_resident_moved_in");
    expect(inviteLink("https://flur.example", "/invite/abc")).toBe(
      "https://flur.example/invite/abc",
    );
  });

  it("names members by display name, then e-mail, then id", () => {
    expect(displayNameOf({ display_name: "Anna", email: "a@x", user_id: "1" })).toBe("Anna");
    expect(displayNameOf({ display_name: null, email: "a@x", user_id: "1" })).toBe("a@x");
    expect(displayNameOf({ user_id: "1" })).toBe("1");
  });
});

describe("slugify", () => {
  it("turns a street address into a flat slug", () => {
    expect(slugify("Schleißheimerstraße 88")).toBe("schleissheimerstrasse-88");
    expect(slugify("  Äpfelweg 3a, Hinterhaus ")).toBe("aepfelweg-3a-hinterhaus");
  });

  it("drops other diacritics and collapses separators", () => {
    expect(slugify("Café  --  Nº 7")).toBe("cafe-n-7");
  });

  it("caps the length at 40 and never ends with a dash", () => {
    const slug = slugify(`${"a".repeat(39)} b`);
    expect(slug.length).toBeLessThanOrEqual(40);
    expect(slug.endsWith("-")).toBe(false);
  });

  it("is empty for input without usable characters", () => {
    expect(slugify("!!!")).toBe("");
  });
});

describe("formatDay", () => {
  it("formats a valid day in UTC", () => {
    expect(formatDay("2026-11-16", "en-US")).toBe("Nov 16, 2026");
  });

  it("returns an empty string instead of throwing for a cleared date input", () => {
    expect(formatDay("", "de")).toBe("");
  });
});

describe("linkable residents", () => {
  it("offers only current residents without an account", () => {
    const rows = [
      resident("r1", "2026-01-01"),
      resident("r2", "2025-01-01", "2025-12-31"),
      resident("r3", "2026-01-01"),
      resident("r4", "2027-01-01"),
    ];
    const members = [{ resident_id: "r3" }, { resident_id: null }, {}];
    expect(linkableResidents(rows, members, "2026-11-20").map((row) => row.id)).toEqual(["r1"]);
  });

  it.each([
    ["moved-out", "r2"],
    ["future", "r4"],
    ["present", "r3"],
  ])("keeps the %s resident the edited record is linked to (V1)", (_, current) => {
    const rows = [
      resident("r1", "2026-01-01"),
      resident("r2", "2025-01-01", "2026-09-01"),
      resident("r3", "2026-01-01"),
      resident("r4", "2027-01-01"),
    ];
    const members = [{ resident_id: current }];
    const ids = linkableResidents(rows, members, "2026-11-26", current).map((row) => row.id);
    expect(ids).toContain(current);
    expect(ids.filter((id) => id !== current)).toEqual(["r1", "r3"].filter((id) => id !== current));
  });
});
