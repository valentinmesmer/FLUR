// SPDX-License-Identifier: MIT
"use client";

import { Trash2 } from "lucide-react";
import { type ReactNode, useId, useState } from "react";
import {
  Button,
  Checkbox,
  EmptyState,
  ErrorState,
  Icon,
  IconButton,
  Input,
  List,
  ListRow,
  Panel,
  SkeletonText,
  useToast,
} from "@/components/ui";
import {
  useInstanceMutation,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  type WidgetProps,
} from "@/module-sdk";
import type { ShoppingConfig } from "./config";
import { type Item, LIST_PATH, type List as ShoppingList, splitItems } from "./items";
import { useTick } from "./tick";

/**
 * The shared shopping list (concept module-shopping): add an item, tick it off or back, remove it.
 * What is ticked off moves to its own section "Heute gekauft", with who bought it, until the day is over. Loading, empty and error states
 * are rendered here.
 */
export function Widget({ instance }: WidgetProps<ShoppingConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const query = useInstanceQuery<ShoppingList>(instance, LIST_PATH);
  const { open, done } = splitItems(query.data);

  let body: ReactNode;
  if (!query.data) {
    body = query.isError ? (
      <ErrorState
        message={messageFor(query.error)}
        onRetry={() => {
          void query.refetch();
        }}
      />
    ) : (
      <SkeletonText lines={3} />
    );
  } else if (open.length + done.length === 0) {
    body = <EmptyState message={t("widget.empty")} />;
  } else {
    body = (
      <div className="flex flex-col gap-6">
        <section className="flex flex-col gap-2">
          <h3 className="text-sm font-medium text-text-muted">{t("widget.toBuy")}</h3>
          {open.length === 0 ? (
            <EmptyState message={t("widget.nothingToBuy")} />
          ) : (
            <List aria-label={t("widget.toBuy")}>
              {open.map((item) => (
                <ItemRow key={item.id} instance={instance} item={item} />
              ))}
            </List>
          )}
        </section>
        {done.length > 0 ? (
          <section className="flex flex-col gap-2">
            <h3 className="text-sm font-medium text-text-muted">{t("widget.bought")}</h3>
            <List aria-label={t("widget.bought")}>
              {done.map((item) => (
                <ItemRow key={item.id} instance={instance} item={item} />
              ))}
            </List>
          </section>
        ) : null}
      </div>
    );
  }

  return (
    <Panel title={instance.name}>
      <div className="flex flex-col gap-4">
        <AddItem instance={instance} />
        {body}
      </div>
    </Panel>
  );
}

function AddItem({ instance }: { instance: WidgetProps<ShoppingConfig>["instance"] }) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const [name, setName] = useState("");
  const inputId = useId();
  const add = useInstanceMutation<Item, { name: string }>(instance, LIST_PATH, {
    onSuccess: () => setName(""),
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });

  return (
    <form
      className="flex gap-2"
      onSubmit={(event) => {
        event.preventDefault();
        const trimmed = name.trim();
        if (trimmed !== "") add.mutate({ name: trimmed });
      }}
    >
      <Input
        id={inputId}
        aria-label={t("widget.name")}
        placeholder={t("widget.name")}
        value={name}
        maxLength={100}
        onChange={(event) => setName(event.target.value)}
      />
      <Button type="submit" variant="primary" disabled={add.isPending || name.trim() === ""}>
        {t("widget.add")}
      </Button>
    </form>
  );
}

function ItemRow({
  instance,
  item,
}: {
  instance: WidgetProps<ShoppingConfig>["instance"];
  item: Item;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const tick = useTick(instance, item);
  const remove = useInstanceMutation<void, void, ShoppingList>(instance, `/items/${item.id}`, {
    method: "DELETE",
    optimistic: {
      path: LIST_PATH,
      update: (current) =>
        current && { items: current.items.filter((entry) => entry.id !== item.id) },
    },
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });

  return (
    <ListRow
      leading={
        <Checkbox
          aria-label={t(item.done ? "widget.untick" : "widget.tick", { name: item.name })}
          checked={item.done}
          disabled={tick.isPending}
          onCheckedChange={() => tick.mutate({ done: !item.done })}
        />
      }
      secondary={
        item.done && item.bought_by ? t("widget.boughtBy", { name: item.bought_by }) : undefined
      }
      trailing={
        <IconButton
          label={t("widget.remove", { name: item.name })}
          disabled={remove.isPending}
          onClick={() => remove.mutate()}
        >
          <Icon icon={Trash2} small />
        </IconButton>
      }
    >
      <span className={item.done ? "text-text-muted line-through" : undefined}>{item.name}</span>
    </ListRow>
  );
}
