// SPDX-License-Identifier: MIT

/** Largest amount of an entry in cents (backend `MAX_AMOUNT_CENTS`, rule EX1). */
export const MAX_AMOUNT_CENTS = 100_000_000;

const AMOUNT = /^(\d{1,9})(?:[.,](\d{1,2}))?$/;
/** German grouping with a decimal comma: "1.234,56", "1.234.567,5". */
const GROUPED = /^(\d{1,3}(?:\.\d{3})+),(\d{1,2})$/;

/**
 * Parses what a person types ("12", "12,5", "12.50", "1.234,56") into whole cents, without floats
 * (rule EX1). Anything else (signs, a third decimal, "1,234", letters, nothing) is `null`.
 */
export function parseCents(input: string): number | null {
  const text = input.trim();
  const grouped = GROUPED.exec(text);
  const match = grouped ?? AMOUNT.exec(text);
  if (!match) return null;
  const whole = Number((match[1] ?? "").replaceAll(".", ""));
  const fraction = Number((match[2] ?? "").padEnd(2, "0"));
  return whole * 100 + fraction;
}

/** Cents as an input value ("1250" becomes "12,50"); the form is German-only for now. */
export function centsToInput(cents: number): string {
  const sign = cents < 0 ? "-" : "";
  const abs = Math.abs(cents);
  return `${sign}${Math.floor(abs / 100)},${String(abs % 100).padStart(2, "0")}`;
}

/**
 * Divides `amount` cents proportionally to `weights`: every part gets `amount * weight / sum`
 * rounded down, then the leftover cents go one each to the first parts. The same algorithm as
 * the backend (`weighted_shares`, rule EX4a), so the preview equals what is stored.
 */
export function weightedShares(amount: number, weights: readonly number[]): number[] {
  const total = weights.reduce((sum, weight) => sum + weight, 0);
  if (total <= 0) return [];
  const parts = weights.map((weight) => Math.floor((amount * weight) / total));
  let rest = amount - parts.reduce((sum, part) => sum + part, 0);
  return parts.map((part) => {
    if (rest <= 0) return part;
    rest -= 1;
    return part + 1;
  });
}

/** Smallest and largest weight of a resident (backend `WEIGHT_RANGE`). */
export const WEIGHT_MIN = 1;
export const WEIGHT_MAX = 100;

/** What a person typed as parts: nothing or 0 (not involved), a valid weight, or garbage. */
export type WeightInput = { kind: "none" } | { kind: "ok"; weight: number } | { kind: "invalid" };

/** Parses the parts of one resident: blank or 0 leaves them out, 1 to 100 is a weight. */
export function parseWeight(input: string): WeightInput {
  const text = input.trim();
  if (text === "" || /^0{1,3}$/.test(text)) return { kind: "none" };
  if (!/^\d{1,3}$/.test(text)) return { kind: "invalid" };
  const weight = Number(text);
  return weight >= WEIGHT_MIN && weight <= WEIGHT_MAX
    ? { kind: "ok", weight }
    : { kind: "invalid" };
}
