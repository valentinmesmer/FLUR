// SPDX-License-Identifier: MIT
"use client";

import { useId, useState } from "react";
import {
  Button,
  ConfirmDialog,
  DatePicker,
  Dialog,
  FormField,
  Input,
  RadioGroup,
  Select,
  useToast,
} from "@/components/ui";
import {
  type ModuleInstance,
  useActor,
  useInstanceMutation,
  useModuleErrorMessage,
  useModuleTranslations,
} from "@/module-sdk";
import { useDescribe } from "./describe";
import {
  type Entry,
  type EntryChange,
  type KindInfo,
  type NewEntry,
  REPEATS,
  type RepeatKey,
  type Scope,
} from "./entries";

type Instance = Pick<ModuleInstance, "id">;

interface NewEntryProps {
  instance: Instance;
  /** The kinds the caller can enter, in list order. */
  kinds: readonly KindInfo[];
  /** The day the form starts with. */
  day: string;
}

/** Dialog to add an entry of one of the kinds the caller can enter (`POST /entries`). */
export function NewEntryDialog({
  open,
  onOpenChange,
  ...props
}: NewEntryProps & { open: boolean; onOpenChange: (open: boolean) => void }) {
  // Mounted only while open, so every opening starts with an empty form.
  return open ? <NewEntryForm {...props} onDone={() => onOpenChange(false)} /> : null;
}

function NewEntryForm({ instance, kinds, day, onDone }: NewEntryProps & { onDone: () => void }) {
  const formId = useId();
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const actor = useActor();
  // Absences are entered far more often than the rest, so the form starts with one.
  const [kind, setKind] = useState(
    (kinds.find((candidate) => candidate.kind === "absence") ?? kinds[0])?.kind,
  );
  const [title, setTitle] = useState("");
  const [resident, setResident] = useState<string | undefined>(undefined);
  const [start, setStart] = useState(day);
  const [end, setEnd] = useState(day);
  const [repeat, setRepeat] = useState<Repeat>("never");
  const [until, setUntil] = useState("");
  const [titleError, setTitleError] = useState<string | undefined>(undefined);
  const add = useInstanceMutation<Entry, NewEntry>(instance, "/entries", { onSuccess: onDone });

  const info = kinds.find((candidate) => candidate.kind === kind);
  const shape = info?.shape;
  if (!info || !shape) return null;
  // The actor's own resident answers "for whom?"; only a kiosk or an unlinked user is asked.
  const askWho = shape.resident === "required" && actor.data !== undefined && !actor.data.resident;
  const residentId = resident ?? info.residents[0]?.id;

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
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={add.isPending || actor.isPending}
          >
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
          const text = title.trim();
          if (shape.title === "required" && text === "") {
            setTitleError(t("form.titleRequired"));
            return;
          }
          setTitleError(undefined);
          add.mutate({
            kind: info.kind,
            title: shape.title === "forbidden" || text === "" ? undefined : text,
            resident_id: askWho ? residentId : undefined,
            starts_on: start,
            ends_on: shape.spans_days ? end : undefined,
            recurrence:
              shape.repeatable && repeat !== "never"
                ? { ...REPEATS[repeat], until: until === "" ? undefined : until }
                : undefined,
          });
        }}
      >
        {kinds.length > 1 ? (
          <FormField label={t("form.kind")}>
            <Select
              value={info.kind}
              onValueChange={(value) => setKind(value as KindInfo["kind"])}
              options={kinds.map((candidate) => ({
                value: candidate.kind,
                label: t(`kind.${candidate.kind}`),
              }))}
            />
          </FormField>
        ) : null}
        {askWho ? (
          <FormField label={t("form.resident")} required>
            <Select
              value={residentId}
              onValueChange={setResident}
              options={info.residents.map((entry) => ({ value: entry.id, label: entry.name }))}
            />
          </FormField>
        ) : null}
        {shape.title !== "forbidden" ? (
          <FormField
            label={t(`form.title.${info.kind}`)}
            required={shape.title === "required"}
            error={titleError}
          >
            <Input
              value={title}
              maxLength={100}
              autoFocus
              onChange={(event) => setTitle(event.target.value)}
            />
          </FormField>
        ) : null}
        <DayFields
          spans={shape.spans_days}
          start={start}
          end={end}
          onStart={(value) => {
            setStart(value);
            if (end < value) setEnd(value);
          }}
          onEnd={setEnd}
        />
        {shape.repeatable ? (
          <RepeatFields
            repeat={repeat}
            until={until}
            start={start}
            onRepeat={setRepeat}
            onUntil={setUntil}
          />
        ) : null}
        {add.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {messageFor(add.error)}
          </p>
        ) : null}
      </form>
    </Dialog>
  );
}

type Repeat = "never" | RepeatKey;

/** How an entry repeats (one choice, like Apple's calendar) and, if it does, until when. */
function RepeatFields({
  repeat,
  until,
  start,
  onRepeat,
  onUntil,
}: {
  repeat: Repeat;
  until: string;
  start: string;
  onRepeat: (value: Repeat) => void;
  onUntil: (value: string) => void;
}) {
  const t = useModuleTranslations();
  return (
    <>
      <FormField label={t("form.repeat")}>
        <Select
          value={repeat}
          onValueChange={(value) => onRepeat(value as Repeat)}
          options={(["never", "daily", "weekly", "biweekly", "monthly"] as const).map((value) => ({
            value,
            label: t(`form.repeatOptions.${value}`),
          }))}
        />
      </FormField>
      {repeat !== "never" ? (
        <FormField label={t("form.until")} help={t("form.untilHelp")}>
          <DatePicker value={until} min={start} clearable onValueChange={onUntil} />
        </FormField>
      ) : null}
    </>
  );
}

/** One day, or from and to for an entry that lasts several days. */
function DayFields({
  spans,
  start,
  end,
  onStart,
  onEnd,
}: {
  spans: boolean;
  start: string;
  end: string;
  onStart: (value: string) => void;
  onEnd: (value: string) => void;
}) {
  const t = useModuleTranslations();
  return (
    <>
      <FormField label={spans ? t("form.from") : t("form.day")} required>
        <DatePicker value={start} onValueChange={(value) => value !== "" && onStart(value)} />
      </FormField>
      {spans ? (
        <FormField label={t("form.to")} required>
          <DatePicker
            value={end}
            min={start}
            onValueChange={(value) => value !== "" && onEnd(value)}
          />
        </FormField>
      ) : null}
    </>
  );
}

/** Dialog to change or delete an entry (`PATCH` and `DELETE /entries/{id}`). */
export function EditEntryDialog({
  instance,
  entry,
  info,
  name,
  scope,
  onClose,
}: {
  instance: Instance;
  entry: Entry | null;
  info: KindInfo | undefined;
  /** What the entry is called in the delete confirmation. */
  name: string;
  /** What a change of a series entry applies to at first; the list of series asks for the whole. */
  scope?: Scope;
  onClose: () => void;
}) {
  // Keyed by the entry, so every opening starts from its stored values.
  return entry?.id && info?.shape ? (
    <EditEntryForm
      key={entry.id}
      instance={instance}
      entry={entry}
      id={entry.id}
      info={info}
      name={name}
      initialScope={scope}
      onDone={onClose}
    />
  ) : null;
}

function EditEntryForm({
  instance,
  entry,
  id,
  info,
  name,
  initialScope = "this",
  onDone,
}: {
  instance: Instance;
  entry: Entry;
  id: string;
  info: KindInfo;
  name: string;
  initialScope?: Scope;
  onDone: () => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const shape = info.shape;
  const [title, setTitle] = useState(entry.title ?? "");
  const [start, setStart] = useState(entry.starts_on);
  const [end, setEnd] = useState(entry.ends_on);
  const [repeat, setRepeat] = useState<Repeat>("never");
  const [until, setUntil] = useState("");
  const [titleError, setTitleError] = useState<string | undefined>(undefined);
  const [confirming, setConfirming] = useState(false);
  const [scope, setScope] = useState<Scope>(initialScope);
  const describe = useDescribe();
  const formId = useId();
  const save = useInstanceMutation<Entry, EntryChange>(instance, `/entries/${id}`, {
    method: "PATCH",
    onSuccess: onDone,
  });
  const remove = useInstanceMutation<void>(instance, `/entries/${id}?scope=${scope}`, {
    method: "DELETE",
    onSuccess: onDone,
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });
  if (!shape) return null;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onDone();
      }}
      title={t("dialog.editTitle")}
      footer={
        <>
          <Button variant="secondary" onClick={onDone}>
            {t("dialog.cancel")}
          </Button>
          <Button variant="danger" onClick={() => setConfirming(true)}>
            {t("dialog.delete")}
          </Button>
          <Button type="submit" form={formId} variant="primary" disabled={save.isPending}>
            {t("dialog.save")}
          </Button>
        </>
      }
    >
      <form
        id={formId}
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          const text = title.trim();
          if (shape.title === "required" && text === "") {
            setTitleError(t("form.titleRequired"));
            return;
          }
          setTitleError(undefined);
          save.mutate({
            title: shape.title === "forbidden" ? undefined : text,
            starts_on: start,
            ends_on: shape.spans_days ? end : undefined,
            scope,
            recurrence:
              shape.repeatable && !entry.series_id && repeat !== "never"
                ? { ...REPEATS[repeat], until: until === "" ? undefined : until }
                : undefined,
          });
        }}
      >
        {entry.recurrence ? (
          <p className="text-sm text-text-muted">{describe.repeat(entry.recurrence)}</p>
        ) : null}
        {shape.title !== "forbidden" ? (
          <FormField
            label={t(`form.title.${entry.kind}`)}
            required={shape.title === "required"}
            error={titleError}
          >
            <Input
              value={title}
              maxLength={100}
              autoFocus
              onChange={(event) => setTitle(event.target.value)}
            />
          </FormField>
        ) : null}
        <DayFields
          spans={shape.spans_days}
          start={start}
          end={end}
          onStart={(value) => {
            setStart(value);
            if (end < value) setEnd(value);
          }}
          onEnd={setEnd}
        />
        {shape.repeatable && !entry.series_id ? (
          <RepeatFields
            repeat={repeat}
            until={until}
            start={start}
            onRepeat={setRepeat}
            onUntil={setUntil}
          />
        ) : null}
        {entry.series_id ? (
          <FormField label={t("form.scope")} layout="group">
            <RadioGroup
              value={scope}
              onValueChange={(value) => setScope(value as Scope)}
              options={(["this", "this_and_future", "series"] as const).map((value) => ({
                value,
                label: t(`form.scopeOptions.${value}`),
              }))}
            />
          </FormField>
        ) : null}
        {save.isError ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {messageFor(save.error)}
          </p>
        ) : null}
      </form>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        destructive
        objectName={name}
        title={t("dialog.deleteTitle")}
        description={
          scope === "this"
            ? t("dialog.deleteDescription", { name })
            : t(`dialog.deleteDescriptionScope.${scope}`, { name })
        }
        confirmLabel={t("dialog.deleteAction")}
        onConfirm={() => remove.mutateAsync()}
      />
    </Dialog>
  );
}
