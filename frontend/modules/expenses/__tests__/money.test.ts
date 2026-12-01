// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { centsToInput, parseCents, parseWeight, weightedShares } from "../money";

describe("parseCents", () => {
  it.each([
    ["12", 1200],
    ["12,5", 1250],
    ["12,50", 1250],
    ["12.50", 1250],
    ["0,01", 1],
    ["0", 0],
    ["  7,05 ", 705],
    ["1000000", 100_000_000],
    ["1.234,56", 123_456],
    ["1.234.567,5", 123_456_750],
    ["999.999.999,99", 99_999_999_999],
  ])("%s is %d cents", (input, cents) => {
    expect(parseCents(input)).toBe(cents);
  });

  it.each([
    "",
    " ",
    "abc",
    "-5",
    "+5",
    "1,234",
    "1.234",
    "12.34.56",
    "1.23,4",
    "1234.567,8",
    "-1,50",
    "12,",
    ",5",
    "1e3",
    "12 €",
    "1 000",
  ])("%j is not an amount", (input) => {
    expect(parseCents(input)).toBeNull();
  });

  it("never goes through floating point (19,99 is exactly 1999)", () => {
    expect(parseCents("19,99")).toBe(1999);
    expect(parseCents("0,29")).toBe(29);
    expect(parseCents("1,15")).toBe(115);
  });
});

describe("centsToInput", () => {
  it.each([
    [1250, "12,50"],
    [5, "0,05"],
    [100, "1,00"],
    [-320, "-3,20"],
  ])("%d is %s and parses back", (cents, text) => {
    expect(centsToInput(cents)).toBe(text);
    if (cents >= 0) expect(parseCents(text)).toBe(cents);
  });
});

describe("weightedShares (same cases as the backend EG12)", () => {
  it.each([
    [1000, [2, 1], [667, 333]],
    [1000, [1, 1, 1], [334, 333, 333]],
    [1000, [3, 1], [750, 250]],
    [1, [1, 1], [1, 0]],
    [100, [1, 1, 1, 1, 1, 1, 1], [15, 15, 14, 14, 14, 14, 14]],
    [1000, [100, 1], [991, 9]],
    [100_000_000, [97, 100, 3], [48_500_000, 50_000_000, 1_500_000]],
  ])("%d in %j is %j and adds up", (amount, weights, expected) => {
    const parts = weightedShares(amount, weights);
    expect(parts).toEqual(expected);
    expect(parts.reduce((sum, part) => sum + part, 0)).toBe(amount);
  });

  it("gives nothing when nobody takes part", () => {
    expect(weightedShares(1000, [])).toEqual([]);
  });
});

describe("parseWeight", () => {
  it.each([
    ["1", { kind: "ok", weight: 1 }],
    [" 100 ", { kind: "ok", weight: 100 }],
    ["", { kind: "none" }],
    ["0", { kind: "none" }],
    ["101", { kind: "invalid" }],
    ["1,5", { kind: "invalid" }],
    ["-1", { kind: "invalid" }],
    ["abc", { kind: "invalid" }],
  ])("%j is %j", (input, expected) => {
    expect(parseWeight(input)).toEqual(expected);
  });
});
