// SPDX-License-Identifier: MIT
"use client";

import { Tile as TileView } from "@/components/ui";
import {
  type TileProps,
  useActor,
  useFormat,
  useInstanceQuery,
  useModuleTranslations,
} from "@/module-sdk";
import { currencyOf, type ExpensesConfig } from "./config";
import {
  BALANCES_PATH,
  balanceOf,
  namesOf,
  type Overview,
  settlementsOf,
  useCurrencySymbol,
  useMoney,
} from "./entries";

/**
 * The actor's own balance (a resident) or the open settlements of the pot (a kiosk or a user
 * without a linked resident): their total as the figure, each one as a line.
 */
export function Tile({ instance }: TileProps<ExpensesConfig>) {
  const t = useModuleTranslations();
  const { number } = useFormat();
  const query = useInstanceQuery<Overview>(instance, BALANCES_PATH);
  const actor = useActor();
  const currency = query.data?.currency ?? currencyOf(instance.config);
  const money = useMoney(currency);
  const symbol = useCurrencySymbol(currency);
  const overview = query.data;
  const own = actor.data?.resident?.id ?? null;
  const names = namesOf(overview);
  const nameOf = (id: string) => names.get(id) ?? "";

  let message: string | undefined;
  if (!overview) message = t("tile.unknown");
  else if (overview.balances.length === 0) message = t("tile.none");
  else if (overview.settlements.length === 0) message = t("tile.allEven");

  if (!overview || own === null) {
    const open = overview?.settlements ?? [];
    const totalCents = open.reduce((sum, s) => sum + s.amount_cents, 0);
    return (
      <TileView
        label={instance.name}
        loading={query.isPending || actor.isPending}
        message={message}
        figure={{
          value: number(totalCents / 100, { minimumFractionDigits: 2, maximumFractionDigits: 2 }),
          unit: symbol,
          caption: t("tile.openFigure"),
        }}
        summary={t("tile.summaryOpen", { count: open.length })}
        lines={open.map((s) => ({
          key: `${s.from_id}-${s.to_id}`,
          primary: t("entry.fromTo", { from: nameOf(s.from_id), to: nameOf(s.to_id) }),
          trailing: money(s.amount_cents),
        }))}
      />
    );
  }

  const balance = balanceOf(overview, own);
  const abs = number(Math.abs(balance) / 100, {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
  const state = balance > 0 ? "gets" : balance < 0 ? "owes" : "even";
  return (
    <TileView
      label={instance.name}
      message={message}
      figure={{
        value: abs,
        unit: symbol,
        caption: t(`tile.figure.${state}`),
        tone: balance > 0 ? "accent" : balance < 0 ? "danger" : "muted",
      }}
      summary={t(`tile.summary.${state}`, { amount: money(Math.abs(balance)) })}
      lines={settlementsOf(overview, own).map((s) => ({
        key: `${s.from_id}-${s.to_id}`,
        primary:
          s.from_id === own
            ? t("tile.to", { name: nameOf(s.to_id) })
            : t("tile.from", { name: nameOf(s.from_id) }),
        trailing: money(s.amount_cents),
      }))}
    />
  );
}
