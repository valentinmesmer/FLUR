// SPDX-License-Identifier: MIT
"use client";

import { Plus } from "lucide-react";
import { type ReactNode, useState } from "react";
import {
  Button,
  cn,
  EmptyState,
  ErrorState,
  Icon,
  List,
  ListRow,
  Panel,
  SkeletonText,
  StaleNotice,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  useToast,
} from "@/components/ui";
import {
  useActor,
  useFormat,
  useInstanceMutation,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  type WidgetProps,
} from "@/module-sdk";
import { currencyOf, type ExpensesConfig } from "./config";
import { EntryDialog } from "./EntryDialog";
import {
  BALANCES_PATH,
  type Entry,
  type EntryBody,
  type EntryPage,
  entriesPath,
  namesOf,
  type Overview,
  PAGE_SIZE,
  type Settlement,
  todayIn,
  transferBody,
  useMoney,
} from "./entries";

/**
 * Splitting shared costs (concept module-expenses): the balances of the residents with the
 * suggested settlement, and the list of entries. Everything is an entry; recording a suggested
 * settlement is an ordinary transfer, undone by deleting it. Loading, empty, error and stale
 * states are rendered here.
 */
export function Widget({ instance }: WidgetProps<ExpensesConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const overview = useInstanceQuery<Overview>(instance, BALANCES_PATH);
  const [dialog, setDialog] = useState<{ entry: Entry | null } | null>(null);
  const currency = overview.data?.currency ?? currencyOf(instance.config);

  let balances: ReactNode;
  if (!overview.data) {
    balances = overview.isError ? (
      <ErrorState
        message={messageFor(overview.error)}
        onRetry={() => {
          void overview.refetch();
        }}
      />
    ) : (
      <SkeletonText lines={4} />
    );
  } else {
    balances = (
      <div className="flex flex-col gap-4">
        {overview.isError ? <StaleNotice message={t("widget.stale")} /> : null}
        <Balances
          instance={instance}
          overview={overview.data}
          onAdd={() => setDialog({ entry: null })}
        />
      </div>
    );
  }

  return (
    <Panel title={instance.name}>
      <Tabs defaultValue="balances">
        {/* The toolbar: the view switch and the one action share a line (stacked on the phone). */}
        <div className="flex flex-col gap-2 sm:flex-row sm:justify-between">
          <TabsList aria-label={t("widget.views")}>
            <TabsTrigger value="balances">{t("widget.tabBalances")}</TabsTrigger>
            <TabsTrigger value="entries">{t("widget.tabEntries")}</TabsTrigger>
          </TabsList>
          <Button variant="primary" onClick={() => setDialog({ entry: null })}>
            <Icon icon={Plus} small />
            {t("widget.add")}
          </Button>
        </div>
        <TabsContent value="balances">{balances}</TabsContent>
        <TabsContent value="entries">
          <Entries
            instance={instance}
            currency={currency}
            onAdd={() => setDialog({ entry: null })}
            onEdit={(entry) => setDialog({ entry })}
          />
        </TabsContent>
      </Tabs>
      <EntryDialog
        instance={instance}
        currency={currency}
        entry={dialog?.entry ?? null}
        open={dialog !== null}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
      />
    </Panel>
  );
}

function Balances({
  instance,
  overview,
  onAdd,
}: {
  instance: WidgetProps<ExpensesConfig>["instance"];
  overview: Overview;
  onAdd: () => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const { timeZone } = useFormat();
  const money = useMoney(overview.currency);
  const actor = useActor();
  const own = actor.data?.resident?.id;
  const ownBalance = overview.balances.find((balance) => balance.resident_id === own);
  const totalSpent = overview.total_spent_cents;
  const names = namesOf(overview);
  const nameOf = (id: string) => names.get(id) ?? "";

  const remove = useInstanceMutation<void, string>(instance, (id) => `/expenses/entries/${id}`, {
    method: "DELETE",
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });
  const record = useInstanceMutation<Entry, EntryBody>(instance, "/expenses/entries", {
    onSuccess: (created) =>
      toast({
        title: t("widget.recorded"),
        actionLabel: t("widget.undo"),
        onAction: () => remove.mutate(created.id),
      }),
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });

  if (overview.balances.length === 0) {
    return (
      <EmptyState
        message={t("widget.empty")}
        action={
          <Button variant="secondary" onClick={onAdd}>
            {t("widget.add")}
          </Button>
        }
      />
    );
  }

  return (
    <div className="flex flex-col gap-4">
      <List aria-label={t("widget.tabBalances")}>
        {overview.balances.map((balance) => (
          <ListRow
            key={balance.resident_id}
            selected={balance.resident_id === own}
            secondary={t(balance.resident_id === own ? "balance.youStats" : "balance.stats", {
              paid: money(balance.paid_cents),
              share: money(balance.share_cents),
            })}
            trailing={
              <span
                className={cn(
                  "text-md font-semibold",
                  balance.balance_cents > 0 && "text-accent",
                  balance.balance_cents < 0 && "text-danger",
                )}
              >
                {balance.balance_cents > 0
                  ? t("balance.gets", { amount: money(balance.balance_cents) })
                  : balance.balance_cents < 0
                    ? t("balance.owes", { amount: money(-balance.balance_cents) })
                    : t("balance.even")}
              </span>
            }
          >
            {balance.name}
            {balance.moved_out ? (
              <span className="font-normal text-text-muted"> · {t("balance.movedOut")}</span>
            ) : null}
          </ListRow>
        ))}
      </List>
      <section className="flex flex-col gap-2" aria-label={t("widget.stats")}>
        <p className="text-md font-semibold text-text">{t("widget.stats")}</p>
        <List aria-label={t("widget.stats")}>
          <ListRow trailing={<span className="text-md text-text">{money(totalSpent)}</span>}>
            {t("widget.statsTotal")}
          </ListRow>
          {ownBalance ? (
            <>
              <ListRow
                selected
                trailing={
                  <span className="text-md text-text">{money(ownBalance.share_cents)}</span>
                }
              >
                {t("widget.statsMine")}
              </ListRow>
              <ListRow
                selected
                trailing={<span className="text-md text-text">{money(ownBalance.paid_cents)}</span>}
              >
                {t("widget.statsPaid")}
              </ListRow>
            </>
          ) : null}
        </List>
      </section>
      <section className="flex flex-col gap-2" aria-label={t("widget.settleTitle")}>
        <p className="text-md font-semibold text-text">{t("widget.settleTitle")}</p>
        {overview.settlements.length === 0 ? (
          <p className="text-md text-text-muted">{t("widget.settled")}</p>
        ) : (
          <List aria-label={t("widget.settleTitle")}>
            {overview.settlements.map((settlement) => (
              <SettlementRow
                key={`${settlement.from_id}-${settlement.to_id}`}
                settlement={settlement}
                from={nameOf(settlement.from_id)}
                to={nameOf(settlement.to_id)}
                amount={money(settlement.amount_cents)}
                disabled={record.isPending}
                onRecord={() => record.mutate(transferBody(settlement, todayIn(timeZone)))}
              />
            ))}
          </List>
        )}
      </section>
    </div>
  );
}

function SettlementRow({
  settlement,
  from,
  to,
  amount,
  disabled,
  onRecord,
}: {
  settlement: Settlement;
  from: string;
  to: string;
  amount: string;
  disabled: boolean;
  onRecord: () => void;
}) {
  const t = useModuleTranslations();
  const pair = t("entry.pays", { from, to });
  return (
    <ListRow
      key={`${settlement.from_id}-${settlement.to_id}`}
      secondary={amount}
      trailing={
        <Button
          variant="secondary"
          disabled={disabled}
          aria-label={t("widget.recordFor", { from, to })}
          onClick={onRecord}
        >
          {t("widget.record")}
        </Button>
      }
    >
      {pair}
    </ListRow>
  );
}

function Entries({
  instance,
  currency,
  onAdd,
  onEdit,
}: {
  instance: WidgetProps<ExpensesConfig>["instance"];
  currency: string;
  onAdd: () => void;
  onEdit: (entry: Entry) => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const [pages, setPages] = useState(1);
  const first = useInstanceQuery<EntryPage>(instance, entriesPath(1));

  if (!first.data) {
    return first.isError ? (
      <ErrorState
        message={messageFor(first.error)}
        onRetry={() => {
          void first.refetch();
        }}
      />
    ) : (
      <SkeletonText lines={5} />
    );
  }
  if (first.data.total === 0) {
    return (
      <EmptyState
        message={t("widget.noEntries")}
        action={
          <Button variant="secondary" onClick={onAdd}>
            {t("widget.add")}
          </Button>
        }
      />
    );
  }
  return (
    <div className="flex flex-col gap-4">
      {first.isError ? <StaleNotice message={t("widget.stale")} /> : null}
      <List aria-label={t("widget.tabEntries")}>
        {pageNumbers(pages).map((page) => (
          <EntryRows
            key={page}
            instance={instance}
            page={page}
            initial={page === 1 ? first.data : undefined}
            currency={currency}
            onEdit={onEdit}
          />
        ))}
      </List>
      {pages * PAGE_SIZE < first.data.total ? (
        <Button variant="secondary" onClick={() => setPages(pages + 1)}>
          {t("widget.loadMore")}
        </Button>
      ) : null}
    </div>
  );
}

/** The numbers of the first `count` pages (1-based). */
function pageNumbers(count: number): number[] {
  const result: number[] = [];
  for (let page = 1; page <= count; page += 1) result.push(page);
  return result;
}

/** The rows of one page; a page after the first loads its own query. */
function EntryRows({
  instance,
  page,
  initial,
  currency,
  onEdit,
}: {
  instance: WidgetProps<ExpensesConfig>["instance"];
  page: number;
  initial: EntryPage | undefined;
  currency: string;
  onEdit: (entry: Entry) => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { date } = useFormat();
  const money = useMoney(currency);
  const query = useInstanceQuery<EntryPage>(instance, entriesPath(page));
  const data = query.data ?? initial;
  if (!data) {
    return (
      <li>
        {query.isError ? (
          <ErrorState
            message={messageFor(query.error)}
            onRetry={() => {
              void query.refetch();
            }}
          />
        ) : (
          <SkeletonText lines={3} />
        )}
      </li>
    );
  }
  return (
    <>
      {data.items.map((entry) => {
        const day = date(`${entry.spent_on}T12:00:00Z`, {
          day: "2-digit",
          month: "2-digit",
          timeZone: "UTC",
        });
        // The names come with the entry, so they are real also for residents who moved out (V4).
        const transferParties = { from: entry.payer_name, to: entry.shares[0]?.name ?? "" };
        const who = {
          name: entry.payer_name,
          count: entry.shares.length,
          date: day,
        };
        const detail =
          entry.kind === "income" ? t("entry.receivedBy", who) : t("entry.paidBy", who);
        const secondary =
          entry.kind === "transfer"
            ? t("entry.transferDetail", { ...transferParties, date: day })
            : entry.category
              ? t("entry.withCategory", {
                  category: t(`entry.category.${entry.category}`),
                  text: detail,
                })
              : detail;
        return (
          <ListRow
            key={entry.id}
            onSelect={() => onEdit(entry)}
            secondary={secondary}
            trailing={
              <span
                className={cn(
                  "text-md font-semibold",
                  entry.kind === "income" ? "text-accent" : "text-text",
                )}
              >
                {entry.kind === "income"
                  ? t("entry.income", { amount: money(entry.amount_cents) })
                  : money(entry.amount_cents)}
              </span>
            }
          >
            {entry.kind === "transfer" ? (entry.title ?? t("entry.transfer")) : entry.title}
          </ListRow>
        );
      })}
    </>
  );
}
