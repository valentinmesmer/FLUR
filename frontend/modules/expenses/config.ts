// SPDX-License-Identifier: MIT

/** The currencies a pot can use (backend `CURRENCIES`); all have two decimals. */
export const CURRENCIES = ["EUR", "CHF", "GBP", "USD", "PLN", "CZK", "SEK", "NOK", "DKK"] as const;

/** Fields of the expenses config (backend `Config`); a stored config may omit them. */
export interface ExpensesConfig extends Record<string, unknown> {
  currency?: string;
}

/** The currency of a pot: the configured one, euros by default. */
export function currencyOf(config: ExpensesConfig): string {
  return config.currency ?? "EUR";
}
