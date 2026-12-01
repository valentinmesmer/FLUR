// SPDX-License-Identifier: MIT
"use client";

import { ArrowDown, ArrowUp } from "lucide-react";
import { useId } from "react";
import { FormField, Icon, IconButton, List, ListRow, Select, Switch } from "@/components/ui";
import {
  ApiError,
  type ConfigFormProps,
  useModuleErrorMessage,
  useModuleTranslations,
} from "@/module-sdk";
import {
  type AnalyticsConfig,
  orderedSections,
  PERIODS,
  type Period,
  withSections,
} from "./config";

/**
 * Form of the evaluations (concept module-analytics): the period the view opens with and one row
 * per evaluation with a switch (shown or not) and arrows for the order. The stored config is the
 * ordered list of the evaluations that are switched on.
 */
export function ConfigForm({
  value,
  onChange,
  errors,
  disabled,
}: ConfigFormProps<AnalyticsConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const rows = orderedSections(value);
  const enabledCount = rows.filter((row) => row.on).length;
  const errorAt = (path: string) => {
    const found = errors.find((error) => error.path === path);
    return found
      ? messageFor(new ApiError({ status: 422, code: found.code, detail: null, meta: null }))
      : undefined;
  };

  const headingId = useId();
  const sectionsError =
    errorAt("sections") ?? (enabledCount === 0 ? t("config.sections.none") : undefined);

  return (
    <div className="flex flex-col gap-6">
      <FormField
        label={t("config.default_period.label")}
        help={t("config.default_period.help")}
        error={errorAt("default_period")}
        disabled={disabled}
      >
        <Select
          value={value.default_period ?? "since_move_in"}
          onValueChange={(period) => onChange({ ...value, default_period: period as Period })}
          options={PERIODS.map((period) => ({
            value: period,
            label: t(`config.default_period.options.${period}`),
          }))}
        />
      </FormField>
      <fieldset aria-labelledby={headingId} className="flex min-w-0 flex-col gap-2">
        <div>
          <p id={headingId} className="text-md font-medium text-text">
            {t("config.sections.label")}
          </p>
          <p className="text-sm text-text-muted">{t("config.sections.help")}</p>
        </div>
        <List>
          {rows.map((row, index) => {
            const name = t(`config.sections.items.options.${row.id}`);
            const first = index === 0;
            const lastOn = index === enabledCount - 1;
            return (
              <ListRow
                key={row.id}
                leading={
                  <Switch
                    aria-label={name}
                    checked={row.on}
                    disabled={disabled}
                    onCheckedChange={(on) => onChange(withSections(value, { id: row.id, on }))}
                  />
                }
                trailing={
                  row.on ? (
                    <>
                      <IconButton
                        label={t("config.sections.up", { name })}
                        disabled={disabled || first}
                        onClick={() => onChange(withSections(value, { id: row.id, move: -1 }))}
                      >
                        <Icon icon={ArrowUp} />
                      </IconButton>
                      <IconButton
                        label={t("config.sections.down", { name })}
                        disabled={disabled || lastOn}
                        onClick={() => onChange(withSections(value, { id: row.id, move: 1 }))}
                      >
                        <Icon icon={ArrowDown} />
                      </IconButton>
                    </>
                  ) : null
                }
              >
                <span className={row.on ? "text-text" : "text-text-muted"}>{name}</span>
              </ListRow>
            );
          })}
        </List>
        {sectionsError ? <p className="text-sm text-danger">{sectionsError}</p> : null}
      </fieldset>
    </div>
  );
}
