// SPDX-License-Identifier: MIT
"use client";

import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";
import { type ReactNode, useState } from "react";
import {
  BackLink,
  Button,
  ConfirmDialog,
  EmptyState,
  ErrorState,
  FormField,
  Input,
  PageHeader,
  Skeleton,
  SkeletonText,
  StaleNotice,
  Switch,
  useToast,
} from "@/components/ui";
import {
  isDryRunOk,
  useInstanceMutations,
  useInstances,
  useModuleTypes,
  useTenantInfo,
} from "@/components/view/queries";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { useRealtime } from "@/lib/realtime";
import type { ConfigFieldError, ConfigSchema, ModuleConfig, ModuleInstance } from "@/module-sdk";
import { findModule } from "@/modules/registry";
import { ConfigEditor } from "./ConfigEditor";
import { errorsAt, fieldErrorsOf } from "./errors";
import { InstanceSecrets } from "./InstanceSecrets";
import { useAdminTenant, useCodeMessage, useModulesBack, useTypeMeta } from "./use-admin";

/** Admin -> Modules -> one instance: name, enabled flag, configuration (form, YAML import/export), delete. */
export function InstanceEditor({ instanceId }: { instanceId: string }) {
  const t = useTranslations("modules.edit");
  const message = useErrorMessage();
  const codeMessage = useCodeMessage();
  const { tenantId, isAdmin } = useAdminTenant();
  useRealtime(tenantId);
  const instances = useInstances(tenantId);
  const types = useModuleTypes();
  const info = useTenantInfo(tenantId);
  const back = useModulesBack();

  // Every state below a title-less page keeps the way back, so nothing is a dead end.
  const framed = (body: ReactNode) => (
    <div className="flex flex-col gap-6">
      <BackLink href={back.href} label={back.label} />
      {body}
    </div>
  );

  if (isAdmin === false) return <EmptyState message={codeMessage("forbidden")} />;
  if ((instances.isError && !instances.data) || (types.isError && !types.data)) {
    const error = instances.isError ? instances.error : types.error;
    return framed(
      <ErrorState
        message={message(error)}
        onRetry={() => {
          void instances.refetch();
          void types.refetch();
        }}
      />,
    );
  }
  if (!instances.data || !types.data || !info.data) {
    return framed(
      <div aria-busy="true" className="flex flex-col gap-4">
        <Skeleton className="h-8 w-1/3" />
        <SkeletonText lines={4} />
      </div>,
    );
  }
  const instance = instances.data.find((entry) => entry.id === instanceId);
  if (!instance) return framed(<EmptyState message={t("notFound")} />);
  const module = findModule(instance.module_type);
  const type = types.data.find((entry) => entry.module_type === instance.module_type);
  if (!module || !type || !instance.available) {
    return (
      <div className="flex flex-col gap-6">
        <PageHeader title={instance.name} back={back} />
        <EmptyState message={t("unavailable")} />
      </div>
    );
  }
  return (
    <>
      {instances.isRefetchError ? <StaleNotice /> : null}
      <InstanceForm
        key={instance.id}
        tenantId={tenantId}
        timeZone={info.data.timezone}
        instance={instance}
        module={module}
        schema={type.config_schema}
        hasSecrets={type.secrets.length > 0}
      />
    </>
  );
}

interface InstanceFormProps {
  tenantId: string;
  timeZone: string;
  instance: ModuleInstance;
  module: NonNullable<ReturnType<typeof findModule>>;
  schema: ConfigSchema;
  hasSecrets: boolean;
}

function InstanceForm({
  tenantId,
  timeZone,
  instance,
  module,
  schema,
  hasSecrets,
}: InstanceFormProps) {
  const t = useTranslations("modules.edit");
  const message = useErrorMessage();
  const codeMessage = useCodeMessage();
  const typeMeta = useTypeMeta();
  const router = useRouter();
  const { toast } = useToast();
  const { membership } = useAdminTenant();
  const back = useModulesBack();
  const { update, remove } = useInstanceMutations(tenantId);
  const [name, setName] = useState(instance.name);
  const [enabled, setEnabled] = useState(instance.enabled);
  const [config, setConfig] = useState<ModuleConfig>(instance.config);
  const [base, setBase] = useState(instance);
  const [errors, setErrors] = useState<ConfigFieldError[]>([]);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const dirty =
    name !== base.name ||
    enabled !== base.enabled ||
    JSON.stringify(config) !== JSON.stringify(base.config);
  const changedElsewhere = instance.updated_at !== base.updated_at;
  const nameError = errorsAt(errors, "name")[0];
  const configErrors = errors.filter((error) => error.path !== "name");

  function run(dryRun: boolean) {
    setErrors([]);
    update.mutate(
      { id: instance.id, name: name.trim(), enabled, config, dryRun },
      {
        onSuccess: (result) => {
          if (isDryRunOk(result)) {
            toast({ title: t("checkOk") });
            return;
          }
          setBase(result);
          toast({ title: t("saved") });
        },
        onError: (error) => {
          const fields = fieldErrorsOf(error);
          setErrors(fields);
          toast({
            title: dryRun ? t("checkFailed") : t("saveFailed"),
            description:
              fields.length > 0 ? t("fixErrors", { count: fields.length }) : message(error),
            tone: "danger",
          });
        },
      },
    );
  }

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        title={instance.name}
        description={typeMeta(instance.module_type).name}
        back={back}
      />
      {changedElsewhere ? <StaleNotice message={t("changedElsewhere")} /> : null}
      <div className="grid max-w-detail grid-cols-1 gap-4">
        <FormField label={t("name")} error={nameError ? codeMessage(nameError.code) : undefined}>
          <Input value={name} maxLength={60} onChange={(event) => setName(event.target.value)} />
        </FormField>
        <FormField layout="inline" label={t("enabled")} help={t("enabledHelp")}>
          <Switch checked={enabled} onCheckedChange={setEnabled} />
        </FormField>
      </div>
      {hasSecrets ? (
        <div className="max-w-detail">
          <InstanceSecrets
            tenantId={tenantId}
            instanceId={instance.id}
            moduleType={instance.module_type}
          />
        </div>
      ) : null}
      <section aria-labelledby="config-title" className="flex max-w-detail flex-col gap-3">
        <h2 id="config-title" className="text-lg font-semibold text-text">
          {t("configTitle")}
        </h2>
        <ConfigEditor
          tenantId={tenantId}
          instanceId={instance.id}
          timeZone={timeZone}
          module={module}
          schema={schema}
          value={config}
          onChange={setConfig}
          errors={configErrors}
          fileName={instance.name}
        />
      </section>
      <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
        <Button variant="primary" disabled={!dirty || update.isPending} onClick={() => run(false)}>
          {t("save")}
        </Button>
        <Button variant="secondary" disabled={update.isPending} onClick={() => run(true)}>
          {t("check")}
        </Button>
        <Button variant="danger" onClick={() => setConfirmDelete(true)}>
          {t("delete")}
        </Button>
      </div>
      <ConfirmDialog
        destructive
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title={t("deleteConfirm.title")}
        description={t("deleteConfirm.description")}
        objectName={instance.name}
        confirmLabel={t("deleteConfirm.confirm")}
        onConfirm={async () => {
          try {
            await remove.mutateAsync(instance.id);
          } catch (error) {
            toast({ title: t("deleteFailed"), description: message(error), tone: "danger" });
            throw error;
          }
          router.push(`/t/${membership.slug}/admin/modules`);
        }}
      />
    </div>
  );
}
