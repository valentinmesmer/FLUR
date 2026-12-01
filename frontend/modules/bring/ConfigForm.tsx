// SPDX-License-Identifier: MIT
"use client";

import { useState } from "react";
import { Button, FormField, Input, List, ListRow, Switch } from "@/components/ui";
import {
  ApiError,
  type ApiSchemas,
  type ConfigFormProps,
  useModuleErrorMessage,
  useModuleTranslations,
} from "@/module-sdk";
import type { BringConfig } from "./config";

type ListInfo = ApiSchemas["ListInfo"];

/**
 * Form of the Bring! configuration (concept module-bring). The password is the instance's
 * `password` secret (set beside the config); the lists of the account come from the config helper.
 */
export function ConfigForm({
  instanceId,
  value,
  onChange,
  errors,
  helpers,
  disabled,
}: ConfigFormProps<BringConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const [lists, setLists] = useState<ListInfo[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const errorAt = (path: string) => {
    const found = errors.find((error) => error.path === path);
    return found
      ? messageFor(new ApiError({ status: 422, code: found.code, detail: null, meta: null }))
      : undefined;
  };
  const email = value.email.trim();
  const ready = email !== "";
  const chosen = lists?.find((entry) => entry.list_uuid === value.list_uuid);

  async function loadLists() {
    setLoading(true);
    setFailure(null);
    try {
      setLists(await helpers.post<ListInfo[]>("/lists", { instance_id: instanceId, email }));
    } catch (caught) {
      setLists(null);
      setFailure(messageFor(caught));
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="flex flex-col gap-6">
      <FormField
        label={t("form.email")}
        help={t("form.emailHelp")}
        error={errorAt("email")}
        required
        disabled={disabled}
      >
        <Input
          type="email"
          autoComplete="off"
          value={value.email}
          onChange={(event) => onChange({ ...value, email: event.target.value })}
        />
      </FormField>

      <div className="flex flex-col gap-3 border-t border-border pt-4">
        <p className="text-md font-semibold text-text">{t("form.list")}</p>
        <p className="text-sm text-text-muted">{t("form.listHelp")}</p>
        <p aria-live="polite" className="text-md text-text">
          {chosen
            ? t("form.chosen", { name: chosen.name })
            : value.list_uuid
              ? t("form.chosen", { name: value.list_uuid })
              : t("form.noneChosen")}
        </p>
        {errorAt("list_uuid") ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {errorAt("list_uuid")}
          </p>
        ) : null}
        <div>
          <Button
            variant="secondary"
            disabled={disabled || !ready || loading}
            onClick={() => void loadLists()}
          >
            {t("form.loadLists")}
          </Button>
        </div>
        {loading ? <p className="text-sm text-text-muted">{t("form.loading")}</p> : null}
        {failure ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {failure}
          </p>
        ) : null}
        {lists ? (
          lists.length === 0 ? (
            <p className="text-sm text-text-muted">{t("form.noLists")}</p>
          ) : (
            <List aria-label={t("form.list")}>
              {lists.map((entry) => (
                <ListRow
                  key={entry.list_uuid}
                  selected={entry.list_uuid === value.list_uuid}
                  onSelect={
                    disabled ? undefined : () => onChange({ ...value, list_uuid: entry.list_uuid })
                  }
                >
                  {entry.name}
                </ListRow>
              ))}
            </List>
          )
        ) : null}
      </div>

      <FormField label={t("form.showRecently")} layout="inline" disabled={disabled}>
        <Switch
          checked={value.show_recently ?? false}
          onCheckedChange={(show_recently) => onChange({ ...value, show_recently })}
        />
      </FormField>
    </div>
  );
}
