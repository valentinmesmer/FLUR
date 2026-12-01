// SPDX-License-Identifier: MIT
import { type ApiSchemas, useFormat } from "@/module-sdk";

export type Overview = ApiSchemas["ExpensesOverview"];
export type Entry = ApiSchemas["ExpensesEntry"];
export type EntryPage = ApiSchemas["Page_ExpensesEntry"];
export type EntryBody = ApiSchemas["ExpensesEntryBody"];
export type Settlement = ApiSchemas["ExpensesSettlement"];
export type Kind = ApiSchemas["ExpensesKind"];
export type Category = ApiSchemas["ExpensesCategory"];

/** The categories of an expense or income (backend `Category`), in the order of the picker. */
export const CATEGORIES: readonly Category[] = [
  "groceries",
  "household",
  "rent",
  "utilities",
  "leisure",
  "transport",
  "other",
];

/** The kinds a new entry can have, in the order of the picker. */
export const KINDS: readonly Kind[] = ["expense", "income", "transfer"];

/** Entries per page of the list (the shared pagination, rule EX11). */
export const PAGE_SIZE = 50;

/** Balances, settlement suggestions and the total of the pot. */
export const BALANCES_PATH = "/expenses/overview";

/** The query of one page of entries, newest first; `page` is 1-based like every list of the API. */
export function entriesPath(page: number): string {
  return `/expenses/entries?page=${page}&page_size=${PAGE_SIZE}`;
}

/** Today in the flat's zone as `YYYY-MM-DD` (the `en-CA` locale prints ISO dates). */
export function todayIn(timeZone: string): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone }).format(new Date());
}

/** The balance of a resident in cents: positive gets money back, negative owes (rule EX7). */
export function balanceOf(overview: Overview, residentId: string): number {
  return (
    overview.balances.find((balance) => balance.resident_id === residentId)?.balance_cents ?? 0
  );
}

/** The names of the residents listed in the balances (rule V3: those who moved out only while their balance is not 0). */
export function namesOf(overview: Overview | undefined): Map<string, string> {
  return new Map(
    (overview?.balances ?? []).map((balance) => [balance.resident_id, balance.name] as const),
  );
}

/** The settlements a resident is part of, as payer or as receiver. */
export function settlementsOf(overview: Overview, residentId: string): Settlement[] {
  return overview.settlements.filter(
    (settlement) => settlement.from_id === residentId || settlement.to_id === residentId,
  );
}

/** The body that records a suggested settlement as a transfer (rule EX6). */
export function transferBody(settlement: Settlement, spentOn: string): EntryBody {
  return {
    kind: "transfer",
    amount_cents: settlement.amount_cents,
    payer_id: settlement.from_id,
    spent_on: spentOn,
    split: "amounts",
    shares: [{ resident_id: settlement.to_id, amount_cents: settlement.amount_cents }],
  };
}

/** Formats cents as money in the pot's currency. The only place cents become a decimal number. */
export function useMoney(currency: string): (cents: number) => string {
  const { number } = useFormat();
  return (cents) => number(cents / 100, { style: "currency", currency });
}

/** The symbol of a currency ("€"), for the unit of a tile figure. */
export function useCurrencySymbol(currency: string): string {
  const { locale } = useFormat();
  const parts = new Intl.NumberFormat(locale, { style: "currency", currency }).formatToParts(0);
  return parts.find((part) => part.type === "currency")?.value ?? currency;
}
