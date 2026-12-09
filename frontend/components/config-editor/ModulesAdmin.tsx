// SPDX-License-Identifier: MIT
"use client";

import { Plus } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";
import { useId, useState } from "react";
import {
  Badge,
  Button,
  buttonVariants,
  Dialog,
  EmptyState,
  ErrorState,
  FormField,
  Icon,
  Input,
  List,
  ListRow,
  PageHeader,
  Panel,
  RadioGroup,
  Skeleton,
  SkeletonText,
  StaleNotice,
} from "@/components/ui";
import { useInstanceMutations, useInstances, useModuleTypes } from "@/components/view/queries";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { useRealtime } from "@/lib/realtime";
import { findModule } from "@/modules/registry";
import { errorsAt, fieldErrorsOf } from "./errors";
import { useAdminTenant, useCodeMessage, useTypeMeta } from "./use-admin";

/** Admin -> Modules: all instances of the flat and a dialog to create one. */
export function ModulesAdmin() {
  const t = useTranslations("modules.list");
  const message = useErrorMessage();
  const codeMessage = useCodeMessage();
  const typeMeta = useTypeMeta();
  const { membership, tenantId, isAdmin } = useAdminTenant();
  useRealtime(tenantId);
  const instances = useInstances(tenantId);
  const [creating, setCreating] = useState(false);

  if (isAdmin === false) return <EmptyState message={codeMessage("forbidden")} />;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={t("title")}
        description={t("description")}
        actions={
          <Button variant="primary" onClick={() => setCreating(true)}>
            <Icon icon={Plus} />
            {t("create")}
          </Button>
        }
      />
      {instances.isRefetchError ? <StaleNotice /> : null}
      {instances.isError && !instances.data ? (
        <ErrorState message={message(instances.error)} onRetry={() => instances.refetch()} />
      ) : !instances.data ? (
        <div aria-busy="true" className="flex flex-col gap-3">
          <Skeleton className="h-12" />
          <SkeletonText lines={2} />
        </div>
      ) : instances.data.length === 0 ? (
        <EmptyState message={t("empty")} />
      ) : (
        <Panel title={t("listTitle")} padding="none">
          <List>
            {instances.data.map((instance) => (
              <ListRow
                key={instance.id}
                secondary={typeMeta(instance.module_type).name}
                trailing={
                  <span className="flex flex-col items-end gap-1 sm:flex-row sm:items-center sm:gap-2">
                    {!instance.available ? (
                      <Badge tone="danger">{t("unavailable")}</Badge>
                    ) : !instance.enabled ? (
                      <Badge tone="neutral">{t("disabled")}</Badge>
                    ) : null}
                    <Link
                      href={`/t/${membership.slug}/admin/modules/${instance.id}`}
                      aria-label={t("edit", { name: instance.name })}
                      className={buttonVariants({ variant: "secondary" })}
                    >
                      {t("editShort")}
                    </Link>
                  </span>
                }
              >
                {instance.name}
              </ListRow>
            ))}
          </List>
        </Panel>
      )}
      <CreateInstanceDialog
        open={creating}
        onOpenChange={setCreating}
        tenantId={tenantId}
        slug={membership.slug}
      />
    </div>
  );
}

function CreateInstanceDialog({
  open,
  onOpenChange,
  tenantId,
  slug,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  tenantId: string;
  slug: string;
}) {
  const t = useTranslations("modules.create");
  const message = useErrorMessage();
  const codeMessage = useCodeMessage();
  const typeMeta = useTypeMeta();
  const router = useRouter();
  const types = useModuleTypes();
  const instances = useInstances(tenantId);
  const { create } = useInstanceMutations(tenantId);
  const [type, setType] = useState<string | undefined>();
  const [name, setName] = useState("");
  const formId = useId();

  // A type that requires other modules (e.g. the evaluation) is offered once the flat has an
  // enabled instance of each of them.
  const present = new Set(
    (instances.data ?? []).filter((i) => i.enabled && i.available).map((i) => i.module_type),
  );
  const options = (types.data ?? [])
    .filter((entry) => findModule(entry.module_type))
    .map((entry) => {
      const meta = typeMeta(entry.module_type);
      const missing = entry.requires.filter((required) => !present.has(required));
      return {
        value: entry.module_type,
        label: meta.name,
        description:
          missing.length > 0
            ? t("requires", { names: missing.map((name) => typeMeta(name).name).join(", ") })
            : meta.description,
        disabled: missing.length > 0,
      };
    });
  const selected = type ?? options.find((option) => !option.disabled)?.value;
  const errors = fieldErrorsOf(create.error);
  const nameError = errorsAt(errors, "name")[0];

  function submit() {
    if (!selected) return;
    create.mutate(
      { module_type: selected, name: name.trim() },
      {
        onSuccess: (instance) => {
          onOpenChange(false);
          setName("");
          router.push(`/t/${slug}/admin/modules/${instance.id}`);
        },
      },
    );
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) create.reset();
        onOpenChange(next);
      }}
      title={t("title")}
      description={t("description")}
      footer={
        <>
          <Button variant="secondary" onClick={() => onOpenChange(false)}>
            {t("cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={!selected || name.trim() === "" || create.isPending}
          >
            {t("submit")}
          </Button>
        </>
      }
    >
      {types.isError ? (
        <ErrorState message={message(types.error)} onRetry={() => types.refetch()} />
      ) : (
        <form
          id={formId}
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault();
            if (name.trim() !== "" && !create.isPending) submit();
          }}
        >
          {/* The name first: the list of types is long, a field below it goes unseen. */}
          <FormField
            label={t("name")}
            help={t("nameHelp")}
            error={
              nameError
                ? codeMessage(nameError.code)
                : create.isError && errors.length === 0
                  ? message(create.error)
                  : undefined
            }
          >
            <Input value={name} maxLength={60} onChange={(event) => setName(event.target.value)} />
          </FormField>
          <FormField layout="group" label={t("type")}>
            <RadioGroup options={options} value={selected ?? ""} onValueChange={setType} />
          </FormField>
        </form>
      )}
    </Dialog>
  );
}
