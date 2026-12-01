// SPDX-License-Identifier: MIT
"use client";

import { Plus, Trash2 } from "lucide-react";
import { Button, FormField, Icon, IconButton, Input, List, Select, Switch } from "@/components/ui";
import {
  ApiError,
  type ConfigFormProps,
  useModuleErrorMessage,
  useModuleTranslations,
} from "@/module-sdk";
import {
  type ChoresConfig,
  type FullConfig,
  type FullTask,
  newTask,
  WEEKDAYS,
  withDefaults,
} from "./config";
import { NumberInput } from "./NumberInput";

/**
 * Form of the cleaning plan (concept module-chores): rhythm of the rounds, catching up, how many
 * tasks a person gets, and the tasks with name, description and frequency. It edits the same object as the YAML tab; the stored config
 * may omit defaults, so every edit writes the complete object. Like every config it is saved with
 * the instance, also while the module is switched off.
 */
export function ConfigForm({ value, onChange, errors, disabled }: ConfigFormProps<ChoresConfig>) {
  const t = useModuleTranslations();
  const messageFor = useModuleErrorMessage();
  const config = withDefaults(value);

  const errorAt = (path: string) => {
    const found = errors.find((error) => error.path === path);
    return found
      ? messageFor(new ApiError({ status: 422, code: found.code, detail: null, meta: null }))
      : undefined;
  };
  const set = (next: FullConfig) => onChange(next);
  const setTask = (index: number, patch: Partial<FullTask>) =>
    set({
      ...config,
      tasks: config.tasks.map((task, position) =>
        position === index ? { ...task, ...patch } : task,
      ),
    });
  const addTask = () =>
    set({
      ...config,
      tasks: [
        ...config.tasks,
        newTask(
          "",
          config.tasks.map((task) => task.key),
        ),
      ],
    });
  const last = WEEKDAYS[(WEEKDAYS.indexOf(config.start_weekday) + config.length_days - 1) % 7];
  const catchUp = config.catch_up_days > 0;

  return (
    <div className="flex flex-col gap-6">
      <section className="flex flex-col gap-4">
        <p className="text-md font-semibold text-text">{t("form.rhythm")}</p>
        <div className="grid grid-cols-2 gap-4">
          <FormField label={t("form.startWeekday")} disabled={disabled}>
            <Select
              options={WEEKDAYS.map((day) => ({ value: day, label: t(`weekday.${day}`) }))}
              value={config.start_weekday}
              onValueChange={(day) =>
                set({ ...config, start_weekday: day as FullConfig["start_weekday"] })
              }
            />
          </FormField>
          <FormField
            label={t("form.lengthDays")}
            error={errorAt("length_days")}
            disabled={disabled}
          >
            <NumberInput
              min={1}
              max={56}
              value={config.length_days}
              onValue={(length_days) => set({ ...config, length_days })}
            />
          </FormField>
        </div>
        <p className="text-sm text-text" aria-live="polite">
          {config.length_days % 7 === 0
            ? t("form.previewWeeks", {
                start: t(`weekday.${config.start_weekday}`),
                end: t(`weekday.${last ?? "monday"}`),
              })
            : t("form.previewDays", { days: config.length_days })}
        </p>
        <p className="text-sm text-text-muted">{t("form.rhythmHelp")}</p>
        <FormField
          label={t("form.catchUp")}
          help={t("form.catchUpHelp")}
          layout="inline"
          disabled={disabled}
        >
          <Switch
            checked={catchUp}
            onCheckedChange={(on) => set({ ...config, catch_up_days: on ? 2 : 0 })}
          />
        </FormField>
        {catchUp ? (
          <FormField
            label={t("form.catchUpDays")}
            error={errorAt("catch_up_days")}
            disabled={disabled}
          >
            <NumberInput
              min={1}
              max={28}
              value={config.catch_up_days}
              onValue={(catch_up_days) => set({ ...config, catch_up_days })}
            />
          </FormField>
        ) : null}
        <FormField
          label={t("form.tasksPerPerson")}
          help={t("form.tasksPerPersonHelp")}
          error={errorAt("tasks_per_person")}
          disabled={disabled}
        >
          <NumberInput
            min={1}
            max={10}
            value={config.tasks_per_person}
            onValue={(tasks_per_person) => set({ ...config, tasks_per_person })}
          />
        </FormField>
      </section>

      <section className="flex flex-col gap-4 border-t border-border pt-4">
        <p className="text-md font-semibold text-text">{t("form.tasks")}</p>
        {errorAt("tasks") ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {errorAt("tasks")}
          </p>
        ) : null}
        {config.tasks.length > 0 ? (
          <div className="flex flex-col">
            <div aria-hidden="true" className="hidden gap-2 pb-1 text-sm text-text-muted sm:flex">
              <span className="min-w-0 flex-1">{t("task.name")}</span>
              <span className="min-w-0 flex-1">{t("task.description")}</span>
              <span className="w-32">{t("task.every")}</span>
              <span className="w-control" />
            </div>
            <List>
              {config.tasks.map((task, index) => (
                <li
                  key={task.key}
                  className="flex list-none flex-col gap-2 py-4 sm:flex-row sm:items-start sm:py-2"
                >
                  <div className="min-w-0 sm:flex-1">
                    <FieldCaption>{t("task.name")}</FieldCaption>
                    <Input
                      aria-label={t("task.name")}
                      value={task.name}
                      maxLength={60}
                      disabled={disabled}
                      onChange={(event) => setTask(index, { name: event.target.value })}
                    />
                    <FieldError message={errorAt(`tasks[${index}].name`)} />
                  </div>
                  <div className="min-w-0 sm:flex-1">
                    <FieldCaption>{t("task.description")}</FieldCaption>
                    <Input
                      aria-label={t("task.description")}
                      value={task.description ?? ""}
                      maxLength={200}
                      disabled={disabled}
                      onChange={(event) =>
                        setTask(index, { description: event.target.value || null })
                      }
                    />
                    <FieldError message={errorAt(`tasks[${index}].description`)} />
                  </div>
                  <div>
                    <div className="flex items-end gap-2 sm:items-start">
                      <div className="min-w-0 flex-1 sm:w-32 sm:flex-none">
                        <FieldCaption>{t("task.every")}</FieldCaption>
                        <NumberInput
                          label={t("task.every")}
                          min={1}
                          max={52}
                          disabled={disabled}
                          value={task.every_periods}
                          onValue={(every_periods) => setTask(index, { every_periods })}
                        />
                      </div>
                      <IconButton
                        label={t("task.remove", { name: task.name })}
                        disabled={disabled}
                        onClick={() =>
                          set({
                            ...config,
                            tasks: config.tasks.filter((_, position) => position !== index),
                          })
                        }
                      >
                        <Icon icon={Trash2} small />
                      </IconButton>
                    </div>
                    <FieldError message={errorAt(`tasks[${index}].every_periods`)} />
                  </div>
                </li>
              ))}
            </List>
          </div>
        ) : (
          <p className="text-sm text-text-muted">{t("form.noTasks")}</p>
        )}
        <div>
          <Button variant="secondary" disabled={disabled} onClick={addTask}>
            <Icon icon={Plus} small />
            {t("form.add")}
          </Button>
        </div>
        <p className="text-sm text-text-muted">{t("task.everyHelp")}</p>
      </section>
    </div>
  );
}

/** The visible label of a field on a phone; from `sm` the column headings replace it. */
function FieldCaption({ children }: { children: string }) {
  return (
    <span aria-hidden="true" className="block text-sm text-text-muted sm:hidden">
      {children}
    </span>
  );
}

function FieldError({ message }: { message: string | undefined }) {
  return message ? (
    <p role="alert" className="mt-1 text-sm text-danger">
      {message}
    </p>
  ) : null;
}
