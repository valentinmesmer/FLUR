// SPDX-License-Identifier: MIT
"use client";

import { Pencil, Undo2 } from "lucide-react";
import { type ReactNode, useState } from "react";
import {
  Button,
  Checkbox,
  EmptyState,
  ErrorState,
  Icon,
  IconButton,
  List,
  ListRow,
  Panel,
  SkeletonText,
  useToast,
} from "@/components/ui";
import {
  type ApiSchemas,
  useFormat,
  useInstanceMutation,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  type WidgetProps,
} from "@/module-sdk";
import type { BringConfig } from "./config";
import { AddItemDialog, EditSpecificationDialog } from "./ItemDialogs";
import { sortItems } from "./items";

type ListContents = ApiSchemas["ListContents"];
type Item = ApiSchemas["Item"];

/** Names are compared case-insensitively (rule BR4). */
const sameName = (a: string, b: string) => a.toLocaleLowerCase() === b.toLocaleLowerCase();

/** The item moved from the to-buy list to the recently bought list, as the cache shows it at once. */
export function markBought(list: ListContents | undefined, name: string): ListContents | undefined {
  const item = list?.purchase.find((entry) => sameName(entry.name, name));
  if (!list || !item) return list;
  return {
    ...list,
    purchase: list.purchase.filter((entry) => entry !== item),
    recently: [item, ...list.recently],
  };
}

/** The item moved back to the to-buy list (undo). */
export function restoreItem(
  list: ListContents | undefined,
  name: string,
): ListContents | undefined {
  const item = list?.recently.find((entry) => sameName(entry.name, name));
  if (!list || !item) return list;
  return {
    ...list,
    recently: list.recently.filter((entry) => entry !== item),
    purchase: [item, ...list.purchase],
  };
}

/**
 * The shared shopping list: alphabetical to-buy list, tap to mark bought (optimistic, with undo),
 * add and edit items (concept module-bring). Loading, empty and error states are rendered here.
 */
export function Widget({ instance }: WidgetProps<BringConfig>) {
  const t = useModuleTranslations();
  const format = useFormat();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const list = useInstanceQuery<ListContents>(instance, "/list");
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<Item | null>(null);

  const restore = useInstanceMutation<void, { name: string }, ListContents>(
    instance,
    ({ name }) => `/items/${encodeURIComponent(name)}/restore`,
    {
      optimistic: {
        path: "/list",
        update: (current, variables) => restoreItem(current, variables.name),
      },
      onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
    },
  );
  const buy = useInstanceMutation<void, { name: string }, ListContents>(
    instance,
    ({ name }) => `/items/${encodeURIComponent(name)}/purchased`,
    {
      optimistic: {
        path: "/list",
        update: (current, variables) => markBought(current, variables.name),
      },
      onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
      onSuccess: (_data, variables) =>
        toast({
          title: t("widget.bought", { name: variables.name }),
          actionLabel: t("widget.undo"),
          onAction: () => restore.mutate({ name: variables.name }),
        }),
    },
  );

  const data = list.data;
  let body: ReactNode;
  if (!data) {
    body = list.isError ? (
      <ErrorState
        message={messageFor(list.error)}
        onRetry={() => {
          void list.refetch();
        }}
      />
    ) : (
      <SkeletonText lines={3} />
    );
  } else {
    const items = sortItems(data.purchase, format.locale);
    body = (
      <div className="flex flex-col gap-4">
        {items.length === 0 ? (
          <EmptyState
            message={t("widget.empty")}
            action={
              <Button variant="secondary" onClick={() => setAdding(true)}>
                {t("widget.add")}
              </Button>
            }
          />
        ) : (
          <List aria-label={instance.name}>
            {items.map((item) => (
              <ListRow
                key={item.name}
                leading={
                  <Checkbox
                    aria-label={t("widget.buy", { name: item.name })}
                    checked={false}
                    disabled={buy.isPending}
                    onCheckedChange={() => buy.mutate({ name: item.name })}
                  />
                }
                secondary={
                  item.specification.length > 0 ? item.specification.join(", ") : undefined
                }
                trailing={
                  <IconButton
                    label={t("widget.editSpecification", { name: item.name })}
                    onClick={() => setEditing(item)}
                  >
                    <Icon icon={Pencil} small />
                  </IconButton>
                }
              >
                {item.name}
              </ListRow>
            ))}
          </List>
        )}
        {items.length > 0 ? (
          <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
            <Button variant="secondary" onClick={() => setAdding(true)}>
              {t("widget.add")}
            </Button>
          </div>
        ) : null}
        {instance.config.show_recently && data.recently.length > 0 ? (
          <section className="flex flex-col gap-2 border-t border-border pt-4">
            <p className="text-sm font-semibold text-text-muted">{t("widget.recently")}</p>
            <List>
              {data.recently.map((item) => (
                <ListRow
                  key={item.name}
                  trailing={
                    <IconButton
                      label={t("widget.restore")}
                      onClick={() => restore.mutate({ name: item.name })}
                    >
                      <Icon icon={Undo2} small />
                    </IconButton>
                  }
                >
                  {item.name}
                </ListRow>
              ))}
            </List>
          </section>
        ) : null}
      </div>
    );
  }

  return (
    <Panel title={instance.name}>
      {body}
      <AddItemDialog instance={instance} open={adding} onOpenChange={setAdding} />
      <EditSpecificationDialog
        instance={instance}
        item={editing}
        onClose={() => setEditing(null)}
      />
    </Panel>
  );
}
