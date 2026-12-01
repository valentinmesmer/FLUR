// SPDX-License-Identifier: MIT
"use client";

import { useLocale, useTranslations } from "next-intl";
import { type FormEvent, useState } from "react";
import { formatDay } from "@/components/admin/domain";
import {
  Badge,
  Button,
  ConfirmDialog,
  ErrorState,
  FormField,
  Input,
  Panel,
  Skeleton,
  useToast,
} from "@/components/ui";
import {
  type InstanceSecret,
  useInstanceSecretMutations,
  useInstanceSecrets,
} from "@/components/view/queries";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { ModuleHost, useModuleTranslations } from "@/module-sdk";

export interface InstanceSecretsProps {
  tenantId: string;
  instanceId: string;
  moduleType: string;
}

/**
 * The secrets of one module instance (Admin -> Modules -> instance). The module declares the
 * names; a value is sent once and never shown again.
 */
export function InstanceSecrets({ tenantId, instanceId, moduleType }: InstanceSecretsProps) {
  const t = useTranslations("modules.secrets");
  const message = useErrorMessage();
  const secrets = useInstanceSecrets(tenantId, instanceId);

  if (secrets.isError && !secrets.data) {
    return <ErrorState message={message(secrets.error)} onRetry={() => secrets.refetch()} />;
  }
  if (!secrets.data) return <Skeleton className="h-24" />;
  if (secrets.data.length === 0) return null;
  return (
    <ModuleHost tenantId={tenantId} actorKind="user" moduleType={moduleType}>
      <Panel title={t("title")}>
        <div className="flex flex-col gap-6">
          <p className="text-sm text-text-muted">{t("description")}</p>
          {secrets.data.map((secret) => (
            <SecretField
              key={secret.name}
              tenantId={tenantId}
              instanceId={instanceId}
              secret={secret}
            />
          ))}
        </div>
      </Panel>
    </ModuleHost>
  );
}

function SecretField({
  tenantId,
  instanceId,
  secret,
}: {
  tenantId: string;
  instanceId: string;
  secret: InstanceSecret;
}) {
  const t = useTranslations("modules.secrets");
  const moduleT = useModuleTranslations();
  const locale = useLocale();
  const message = useErrorMessage();
  const { toast } = useToast();
  const { put, remove } = useInstanceSecretMutations(tenantId, instanceId);
  const [value, setValue] = useState("");
  const [confirmRemove, setConfirmRemove] = useState(false);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (value === "") return;
    put.mutate(
      { name: secret.name, value },
      {
        onSuccess: () => {
          // The value leaves the form as soon as it is stored.
          setValue("");
          toast({ title: t("saved") });
        },
      },
    );
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      <FormField
        label={moduleT(`secrets.${secret.name}.label`)}
        help={moduleT(`secrets.${secret.name}.help`)}
        error={put.isError ? message(put.error) : undefined}
      >
        <Input
          type="password"
          value={value}
          onChange={(event) => setValue(event.target.value)}
          autoComplete="new-password"
          maxLength={4096}
          placeholder={secret.set ? t("replacePlaceholder") : undefined}
        />
      </FormField>
      <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
        <Button type="submit" variant="primary" disabled={value === "" || put.isPending}>
          {secret.set ? t("replace") : t("save")}
        </Button>
        {secret.set ? (
          <>
            <Button variant="secondary" onClick={() => setConfirmRemove(true)}>
              {t("remove")}
            </Button>
            <span className="self-start sm:self-auto">
              <Badge tone="neutral">
                {t("setOn", { date: formatDay((secret.updated_at ?? "").slice(0, 10), locale) })}
              </Badge>
            </span>
          </>
        ) : (
          <span className="self-start sm:self-auto">
            <Badge tone="danger">{t("notSet")}</Badge>
          </span>
        )}
      </div>
      <ConfirmDialog
        destructive
        open={confirmRemove}
        onOpenChange={setConfirmRemove}
        title={t("removeTitle")}
        description={t("removeDescription")}
        objectName={moduleT(`secrets.${secret.name}.label`)}
        confirmLabel={t("remove")}
        onConfirm={async () => {
          try {
            await remove.mutateAsync(secret.name);
            toast({ title: t("removed") });
          } catch (error) {
            toast({ title: message(error), tone: "danger" });
            throw error;
          }
        }}
      />
    </form>
  );
}
