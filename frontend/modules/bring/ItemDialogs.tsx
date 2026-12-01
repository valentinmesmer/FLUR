// SPDX-License-Identifier: MIT
"use client";

import { useId, useState } from "react";
import { Button, Dialog, FormField, Input } from "@/components/ui";
import {
  type ApiSchemas,
  type ModuleInstance,
  useInstanceMutation,
  useModuleErrorMessage,
  useModuleTranslations,
} from "@/module-sdk";
import { TagEditor } from "./TagEditor";

type Item = ApiSchemas["Item"];
type Instance = Pick<ModuleInstance, "id">;

/** Dialog to add an item with specification tags (`POST /items`, body `{name, specification}`). */
export function AddItemDialog({
  instance,
  open,
  onOpenChange,
}: {
  instance: Instance;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  // Mounted only while open, so every opening starts with an empty form.
  return open ? <AddItemForm instance={instance} onDone={() => onOpenChange(false)} /> : null;
}

function AddItemForm({ instance, onDone }: { instance: Instance; onDone: () => void }) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const [name, setName] = useState("");
  const [tags, setTags] = useState<string[]>([]);
  const [nameError, setNameError] = useState<string | undefined>(undefined);
  const formId = useId();
  const add = useInstanceMutation<void, { name: string; specification: string[] }>(
    instance,
    "/items",
    { onSuccess: () => onDone() },
  );

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onDone();
      }}
      title={t("dialog.addTitle")}
      footer={
        <>
          <Button variant="secondary" onClick={onDone}>
            {t("dialog.cancel")}
          </Button>
          <Button type="submit" form={formId} variant="primary" disabled={add.isPending}>
            {t("dialog.addAction")}
          </Button>
        </>
      }
    >
      <form
        id={formId}
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          const trimmed = name.trim();
          if (trimmed === "") {
            setNameError(t("form.nameRequired"));
            return;
          }
          setNameError(undefined);
          add.mutate({ name: trimmed, specification: tags });
        }}
      >
        <FormField label={t("form.name")} required error={nameError}>
          <Input
            value={name}
            maxLength={100}
            autoFocus
            onChange={(event) => setName(event.target.value)}
          />
        </FormField>
        <TagEditor tags={tags} onChange={setTags} disabled={add.isPending} />
        {add.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {messageFor(add.error)}
          </p>
        ) : null}
      </form>
    </Dialog>
  );
}

/** Dialog to replace the specification tags of one item (`PUT /items/{name}/specification`). */
export function EditSpecificationDialog({
  instance,
  item,
  onClose,
}: {
  instance: Instance;
  item: Item | null;
  onClose: () => void;
}) {
  return item ? (
    <EditSpecificationForm
      key={item.name}
      instance={instance}
      name={item.name}
      initial={item.specification}
      onDone={onClose}
    />
  ) : null;
}

function EditSpecificationForm({
  instance,
  name,
  initial,
  onDone,
}: {
  instance: Instance;
  name: string;
  initial: string[];
  onDone: () => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const [tags, setTags] = useState(initial);
  const formId = useId();
  const save = useInstanceMutation<void, { specification: string[] }>(
    instance,
    `/items/${encodeURIComponent(name)}/specification`,
    { method: "PUT", onSuccess: () => onDone() },
  );

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onDone();
      }}
      title={t("dialog.editTitle")}
      description={name}
      footer={
        <>
          <Button variant="secondary" onClick={onDone}>
            {t("dialog.cancel")}
          </Button>
          <Button type="submit" form={formId} variant="primary" disabled={save.isPending}>
            {t("dialog.editAction")}
          </Button>
        </>
      }
    >
      <form
        id={formId}
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          save.mutate({ specification: tags });
        }}
      >
        <TagEditor tags={tags} onChange={setTags} disabled={save.isPending} />
        {save.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {messageFor(save.error)}
          </p>
        ) : null}
      </form>
    </Dialog>
  );
}
