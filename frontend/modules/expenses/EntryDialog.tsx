// SPDX-License-Identifier: MIT
"use client";

import { type ReactNode, useId, useState } from "react";
import {
  Button,
  Checkbox,
  ConfirmDialog,
  cn,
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
  useFormat,
  useInstanceMutation,
  useModuleErrorMessage,
  useModuleTranslations,
  useResidents,
} from "@/module-sdk";
import { type Entry, type EntryBody, KINDS, type Kind, todayIn, useMoney } from "./entries";
import { centsToInput, MAX_AMOUNT_CENTS, parseCents, parseWeight, weightedShares } from "./money";

type Instance = Pick<ModuleInstance, "id">;
type Split = EntryBody["split"];

/** The field errors of a `422` response (`meta.errors`), empty for any other error. */
function fieldErrors(error: unknown): { path: string; code: string }[] {
  const list = (error as { meta?: { errors?: unknown } } | null)?.meta?.errors;
  return Array.isArray(list)
    ? list.filter(
        (item): item is { path: string; code: string } =>
          typeof item?.path === "string" && typeof item?.code === "string",
      )
    : [];
}

/** One row of a split: the name always keeps its column, the input has a fixed one. */
function SplitRow({
  name,
  dimmed = false,
  hint,
  children,
}: {
  name: string;
  dimmed?: boolean;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className={cn("flex items-center gap-3", dimmed && "opacity-60")}>
      <span className="min-w-0 flex-1 truncate text-md text-text" title={name}>
        {name}
      </span>
      {hint !== undefined ? (
        <span className="w-20 shrink-0 text-right text-sm tabular-nums text-text-muted">
          {hint}
        </span>
      ) : null}
      <div className="w-24 shrink-0">{children}</div>
    </div>
  );
}

interface Person {
  id: string;
  name: string;
}

/**
 * Dialog to add an expense (`entry` is `null`) or to change or delete an entry
 * (`POST` / `PUT` / `DELETE /expenses/entries`). The form is mounted only while the dialog is open,
 * so every opening starts from the entry or an empty form.
 */
export function EntryDialog({
  instance,
  currency,
  entry,
  open,
  onOpenChange,
}: {
  instance: Instance;
  currency: string;
  entry: Entry | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const t = useModuleTranslations();
  const title = !entry
    ? t("dialog.addTitle")
    : entry.kind === "transfer"
      ? t("dialog.editTransferTitle")
      : entry.kind === "income"
        ? t("dialog.editIncomeTitle")
        : t("dialog.editTitle");
  // Mounted only while open.
  if (!open) return null;
  return (
    <EntryForm
      key={entry?.id ?? "new"}
      title={title}
      instance={instance}
      currency={currency}
      entry={entry}
      onDone={() => onOpenChange(false)}
    />
  );
}

/** The dialog with the form; it renders the dialog itself so the footer sees the save state. */
function EntryForm({
  title: dialogTitle,
  instance,
  currency,
  entry,
  onDone,
}: {
  title: string;
  instance: Instance;
  currency: string;
  entry: Entry | null;
  onDone: () => void;
}) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const { toast } = useToast();
  const { timeZone } = useFormat();
  const money = useMoney(currency);
  const actor = useActor();
  const residents = useResidents();

  const [chosenKind, setKind] = useState<Kind>("expense");
  const kind = entry?.kind ?? chosenKind;
  // Rule V1: residents living in the flat today, plus everybody the entry already involves, who
  // may have moved out, so that saving does not drop them.
  const people: Person[] = (residents.data ?? []).map((r) => ({ id: r.id, name: r.displayName }));
  const involved = entry
    ? [
        { id: entry.payer_id, name: entry.payer_name },
        ...entry.shares.map((s) => ({ id: s.resident_id, name: s.name })),
      ]
    : [];
  for (const person of involved) {
    if (!people.some((known) => known.id === person.id)) people.push(person);
  }
  const ownId = actor.data?.resident?.id ?? people[0]?.id ?? "";

  const [title, setTitle] = useState(entry?.title ?? "");
  const [amount, setAmount] = useState(entry ? centsToInput(entry.amount_cents) : "");
  const [spentOn, setSpentOn] = useState(entry?.spent_on ?? todayIn(timeZone));
  const [payer, setPayer] = useState(entry?.payer_id);
  const [split, setSplit] = useState<Split>(entry?.split ?? "equal");
  const [chosen, setChosen] = useState<ReadonlySet<string> | undefined>(
    entry?.split === "equal" ? new Set(entry.shares.map((s) => s.resident_id)) : undefined,
  );
  const [parts, setParts] = useState<Readonly<Record<string, string>>>(
    entry?.split === "amounts" && entry.kind !== "transfer"
      ? Object.fromEntries(entry.shares.map((s) => [s.resident_id, centsToInput(s.amount_cents)]))
      : {},
  );
  // Everybody has one part until it is changed; an entry reopens with its own parts only.
  const [weights, setWeights] = useState<Readonly<Record<string, string>>>(
    entry?.split === "shares"
      ? Object.fromEntries(entry.shares.map((s) => [s.resident_id, String(s.weight ?? 1)]))
      : {},
  );
  const [receiver, setReceiver] = useState(
    kind === "transfer" ? entry?.shares[0]?.resident_id : undefined,
  );
  // A new expense or income starts with the usual case (me, today, equal, everybody) folded away.
  const [opened, setOpened] = useState(false);
  const [errors, setErrors] = useState<Readonly<Record<string, string>>>({});
  const [confirming, setConfirming] = useState(false);
  const formId = useId();

  const save = useInstanceMutation<Entry, EntryBody>(
    instance,
    entry ? `/expenses/entries/${entry.id}` : "/expenses/entries",
    { method: entry ? "PUT" : "POST", onSuccess: onDone },
  );
  const remove = useInstanceMutation<void>(instance, `/expenses/entries/${entry?.id ?? ""}`, {
    method: "DELETE",
    onSuccess: onDone,
    onError: (error) => toast({ title: messageFor(error), tone: "danger" }),
  });

  const payerId = payer ?? ownId;
  const weightText = (id: string) => weights[id] ?? (entry?.split === "shares" ? "" : "1");
  // Everybody living in the flat is preselected for a new equal split.
  const participants = chosen ?? new Set(people.map((person) => person.id));
  const total = parseCents(amount);
  const distributed = people.reduce(
    (sum, person) => sum + (parseCents(parts[person.id] ?? "") ?? 0),
    0,
  );
  const remaining = total === null ? null : total - distributed;
  // Live amounts of a split by shares: the backend algorithm over the valid, non-zero parts.
  const weightInputs = people.map((person) => parseWeight(weightText(person.id)));
  const sharing = people.flatMap((person, index) => {
    const input = weightInputs[index];
    return input?.kind === "ok" ? [{ id: person.id, weight: input.weight }] : [];
  });
  const previewParts =
    total === null || total < 1 || total > MAX_AMOUNT_CENTS
      ? []
      : weightedShares(
          total,
          sharing.map((entry) => entry.weight),
        );
  const previewOf = (id: string): string => {
    const at = sharing.findIndex((entry) => entry.id === id);
    const cents = at < 0 ? undefined : previewParts[at];
    return cents === undefined ? t("form.noShare") : money(cents);
  };
  // A rejected split (422) is shown at the split section, not as a generic message.
  const splitRejection = save.isError
    ? fieldErrors(save.error).find((error) => /^(shares|weights|participants)/.test(error.path))
    : undefined;
  const rejectionText = !splitRejection
    ? undefined
    : splitRejection.code === "split_mismatch"
      ? t("form.splitMismatch")
      : splitRejection.code === "unknown_resident"
        ? t("form.unknownResident")
        : splitRejection.path.startsWith("weights")
          ? t("form.weightInvalid")
          : splitRejection.code === "required"
            ? t("form.noParticipants")
            : messageFor(save.error);

  function submit() {
    const found: Record<string, string> = {};
    if (kind === "expense" && title.trim() === "") found.title = t("form.titleRequired");
    if (total === null || total < 1 || total > MAX_AMOUNT_CENTS) {
      found.amount = t("form.amountInvalid");
    }
    const base = {
      kind,
      amount_cents: total ?? 0,
      payer_id: payerId,
      spent_on: spentOn,
    };
    let body: EntryBody | undefined;
    if (kind === "transfer") {
      if (!receiver || receiver === payerId) found.receiver = t("form.receiverInvalid");
      body = {
        ...base,
        title: undefined,
        split: "amounts",
        shares: [{ resident_id: receiver ?? "", amount_cents: total ?? 0 }],
      };
    } else if (split === "equal") {
      if (participants.size === 0) found.split = t("form.noParticipants");
      body = {
        ...base,
        title: title.trim(),
        split: "equal",
        participants: people.filter((p) => participants.has(p.id)).map((p) => p.id),
      };
    } else if (split === "shares") {
      const parsed = people.map((person) => ({
        person,
        input: parseWeight(weightText(person.id)),
      }));
      const given = parsed.flatMap(({ person, input }) =>
        input.kind === "ok" ? [{ resident_id: person.id, weight: input.weight }] : [],
      );
      if (parsed.some(({ input }) => input.kind === "invalid")) {
        found.split = t("form.weightInvalid");
      } else if (given.length === 0) {
        found.split = t("form.noParticipants");
      }
      body = { ...base, title: title.trim(), split: "shares", weights: given };
    } else {
      const given = people.filter((person) => (parts[person.id] ?? "").trim() !== "");
      if (given.some((person) => parseCents(parts[person.id] ?? "") === null)) {
        found.split = t("form.shareInvalid");
      } else if (remaining !== 0) {
        found.split = t("form.splitMismatch");
      }
      body = {
        ...base,
        title: title.trim(),
        split: "amounts",
        shares: given.map((person) => ({
          resident_id: person.id,
          amount_cents: parseCents(parts[person.id] ?? "") ?? 0,
        })),
      };
    }
    setErrors(found);
    if (Object.keys(found).length === 0 && body) save.mutate(body);
  }

  // A kiosk has nobody of its own, so the payer must be chosen, not assumed.
  const noOwnResident = !actor.isPending && !actor.data?.resident;
  const detailsVisible =
    kind === "transfer" ||
    entry !== null ||
    opened ||
    noOwnResident ||
    Boolean(errors.split || rejectionText);
  const name = entry?.title ?? t("entry.transfer");
  const peopleOptions = people.map((person) => ({ value: person.id, label: person.name }));

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onDone();
      }}
      title={dialogTitle}
      footer={
        <>
          {entry ? (
            <Button variant="danger" className="sm:mr-auto" onClick={() => setConfirming(true)}>
              {t("dialog.delete")}
            </Button>
          ) : null}
          <Button variant="secondary" onClick={onDone}>
            {t("dialog.cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={save.isPending || actor.isPending}
          >
            {entry ? t("dialog.save") : t("dialog.addAction")}
          </Button>
        </>
      }
    >
      <form
        id={formId}
        className="flex flex-col gap-4"
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        {entry ? null : (
          <FormField label={t("form.kind")} layout="group">
            <RadioGroup
              value={kind}
              className="flex-row flex-wrap gap-x-6"
              onValueChange={(value) => setKind(value as Kind)}
              options={KINDS.map((value) => ({ value, label: t(`form.kindOptions.${value}`) }))}
            />
          </FormField>
        )}
        {kind !== "transfer" ? (
          <FormField label={t("form.title")} required error={errors.title}>
            <Input
              value={title}
              maxLength={80}
              autoFocus
              onChange={(event) => setTitle(event.target.value)}
            />
          </FormField>
        ) : null}
        <FormField label={t("form.amount", { currency })} required error={errors.amount}>
          <Input
            value={amount}
            inputMode="decimal"
            autoFocus={kind === "transfer"}
            onChange={(event) => setAmount(event.target.value)}
          />
        </FormField>
        {detailsVisible ? (
          <>
            <FormField label={t("form.date")} required>
              <DatePicker
                value={spentOn}
                onValueChange={(value) => value !== "" && setSpentOn(value)}
              />
            </FormField>
            <FormField label={kind === "income" ? t("form.payerIncome") : t("form.payer")} required>
              <Select value={payerId} onValueChange={setPayer} options={peopleOptions} />
            </FormField>
          </>
        ) : null}
        {kind === "transfer" ? (
          <FormField label={t("form.receiver")} required error={errors.receiver}>
            <Select
              value={receiver}
              onValueChange={setReceiver}
              options={peopleOptions.filter((option) => option.value !== payerId)}
            />
          </FormField>
        ) : !detailsVisible ? (
          <div className="flex items-center justify-between gap-3">
            <p className="text-md text-text-muted">
              {t(kind === "income" ? "form.summaryIncome" : "form.summary", {
                name: people.find((person) => person.id === payerId)?.name ?? "",
                count: participants.size,
              })}
            </p>
            <Button variant="secondary" onClick={() => setOpened(true)}>
              {t("form.customize")}
            </Button>
          </div>
        ) : (
          <>
            <FormField label={t("form.split")} layout="group">
              <RadioGroup
                value={split}
                onValueChange={(value) => setSplit(value as Split)}
                options={(["equal", "shares", "amounts"] as const).map((value) => ({
                  value,
                  label: t(`form.splitOptions.${value}`),
                }))}
              />
            </FormField>
            {split === "equal" ? (
              <fieldset className="flex flex-col gap-1">
                <legend className="text-md font-semibold text-text">
                  {t("form.participants")}
                </legend>
                {people.map((person) => (
                  <div key={person.id} className="flex min-h-control items-center gap-3">
                    <Checkbox
                      id={`participant-${person.id}`}
                      checked={participants.has(person.id)}
                      onCheckedChange={(checked) => {
                        const next = new Set(participants);
                        if (checked) next.add(person.id);
                        else next.delete(person.id);
                        setChosen(next);
                      }}
                    />
                    <label htmlFor={`participant-${person.id}`} className="text-md text-text">
                      {person.name}
                    </label>
                  </div>
                ))}
              </fieldset>
            ) : split === "shares" ? (
              <div className="flex flex-col gap-2">
                {people.map((person, index) => {
                  const input = weightInputs[index];
                  return (
                    <SplitRow
                      key={person.id}
                      name={person.name}
                      dimmed={input?.kind === "none"}
                      hint={
                        input?.kind === "invalid" ? t("form.invalidShort") : previewOf(person.id)
                      }
                    >
                      <Input
                        className="text-right tabular-nums"
                        inputMode="numeric"
                        maxLength={3}
                        aria-label={t("form.weightOf", { name: person.name })}
                        aria-invalid={input?.kind === "invalid" || undefined}
                        value={weightText(person.id)}
                        onChange={(event) =>
                          setWeights({ ...weights, [person.id]: event.target.value })
                        }
                      />
                    </SplitRow>
                  );
                })}
                <p className="text-sm text-text-muted">{t("form.weightHint")}</p>
              </div>
            ) : (
              <div className="flex flex-col gap-2">
                {people.map((person) => {
                  const text = parts[person.id] ?? "";
                  return (
                    <SplitRow key={person.id} name={person.name}>
                      <Input
                        className="text-right tabular-nums"
                        inputMode="decimal"
                        aria-label={t("form.amountOf", { name: person.name })}
                        aria-invalid={
                          (text.trim() !== "" && parseCents(text) === null) || undefined
                        }
                        value={text}
                        onChange={(event) =>
                          setParts({ ...parts, [person.id]: event.target.value })
                        }
                      />
                    </SplitRow>
                  );
                })}
                <p className="text-sm text-text-muted" aria-live="polite">
                  {remaining === null
                    ? t("form.needTotal")
                    : remaining === 0
                      ? t("form.distributed")
                      : remaining > 0
                        ? t("form.remaining", { amount: money(remaining) })
                        : t("form.over", { amount: money(-remaining) })}
                </p>
              </div>
            )}
            {errors.split || rejectionText ? (
              <p role="alert" className="text-sm font-semibold text-danger">
                {errors.split ?? rejectionText}
              </p>
            ) : null}
          </>
        )}
        {save.isError && !rejectionText ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {messageFor(save.error)}
          </p>
        ) : null}
      </form>
      {entry ? (
        <ConfirmDialog
          open={confirming}
          onOpenChange={setConfirming}
          destructive
          objectName={name}
          title={t("dialog.deleteTitle")}
          description={t("dialog.deleteDescription", { name })}
          confirmLabel={t("dialog.deleteAction")}
          onConfirm={() => remove.mutateAsync()}
        />
      ) : null}
    </Dialog>
  );
}
