// SPDX-License-Identifier: MIT
"use client";

import Form from "@rjsf/core";
import type {
  ArrayFieldItemButtonsTemplateProps,
  ArrayFieldItemTemplateProps,
  ArrayFieldTemplateProps,
  BaseInputTemplateProps,
  ErrorSchema,
  FieldTemplateProps,
  IconButtonProps,
  ObjectFieldTemplateProps,
  RegistryWidgetsType,
  RJSFSchema,
  TemplatesType,
  WidgetProps,
} from "@rjsf/utils";
import validator from "@rjsf/validator-ajv8";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { useTranslations } from "next-intl";
import { useMemo } from "react";
import {
  Button,
  Checkbox,
  FormField,
  Icon,
  IconButton,
  Input,
  RadioGroup,
  Select,
  Switch,
  Textarea,
} from "@/components/ui";
import type { ConfigFieldError, ConfigSchema, ModuleConfig } from "@/module-sdk";
import { useModuleTranslations } from "@/module-sdk";
import { errorsAt, toErrorTree } from "./errors";
import { prepareSchema, type SchemaCatalog } from "./schema";

function BaseInputTemplate({
  value,
  onChange,
  onBlur,
  onFocus,
  type,
  schema,
  disabled,
  readonly,
  placeholder,
  options,
}: BaseInputTemplateProps) {
  const numeric = schema.type === "number" || schema.type === "integer";
  const inputType = numeric ? "number" : type === "text" || type === undefined ? "text" : type;
  return (
    <Input
      type={inputType}
      value={value ?? ""}
      placeholder={placeholder}
      disabled={disabled}
      readOnly={readonly}
      inputMode={schema.type === "integer" ? "numeric" : undefined}
      min={schema.minimum}
      max={schema.maximum}
      step={schema.type === "integer" ? 1 : undefined}
      className={numeric ? "tabular-nums" : undefined}
      onChange={(event) => {
        const raw = event.target.value;
        if (raw === "") return onChange(options.emptyValue);
        onChange(numeric ? Number(raw) : raw);
      }}
      onBlur={(event) => onBlur("", event.target.value)}
      onFocus={(event) => onFocus("", event.target.value)}
    />
  );
}

function TextareaWidget({ value, onChange, disabled, readonly, options }: WidgetProps) {
  return (
    <Textarea
      value={value ?? ""}
      disabled={disabled}
      readOnly={readonly}
      onChange={(event) =>
        onChange(event.target.value === "" ? options.emptyValue : event.target.value)
      }
    />
  );
}

function CheckboxWidget({ value, onChange, disabled, readonly }: WidgetProps) {
  return (
    <Switch checked={Boolean(value)} disabled={disabled || readonly} onCheckedChange={onChange} />
  );
}

function SelectWidget({ value, onChange, disabled, readonly, options }: WidgetProps) {
  const choices = (options.enumOptions ?? []).map((option) => ({
    value: String(option.value),
    label: option.label,
  }));
  return (
    <Select
      options={choices}
      value={value === undefined || value === null ? undefined : String(value)}
      disabled={disabled || readonly}
      onValueChange={(next) => {
        const match = options.enumOptions?.find((option) => String(option.value) === next);
        onChange(match ? match.value : next);
      }}
    />
  );
}

function RadioWidget({ value, onChange, disabled, readonly, options }: WidgetProps) {
  const choices = (options.enumOptions ?? []).map((option) => ({
    value: String(option.value),
    label: option.label,
  }));
  return (
    <RadioGroup
      options={choices}
      value={value === undefined || value === null ? "" : String(value)}
      disabled={disabled || readonly}
      onValueChange={(next) => {
        const match = options.enumOptions?.find((option) => String(option.value) === next);
        onChange(match ? match.value : next);
      }}
    />
  );
}

function CheckboxesWidget({ id, value, onChange, disabled, readonly, options }: WidgetProps) {
  const selected: unknown[] = Array.isArray(value) ? value : [];
  return (
    <div className="flex flex-col gap-1">
      {(options.enumOptions ?? []).map((option, index) => {
        const checked = selected.includes(option.value);
        const optionId = `${id}-${index}`;
        return (
          <div key={String(option.value)} className="flex min-h-control items-center gap-3">
            <Checkbox
              id={optionId}
              checked={checked}
              disabled={disabled || readonly}
              onCheckedChange={(next) => {
                const order = (options.enumOptions ?? []).map((entry) => entry.value);
                const values = next
                  ? [...selected, option.value]
                  : selected.filter((entry) => entry !== option.value);
                onChange(order.filter((entry) => values.includes(entry)));
              }}
            />
            <label htmlFor={optionId} className="text-md text-text">
              {option.label}
            </label>
          </div>
        );
      })}
    </div>
  );
}

const widgets: RegistryWidgetsType = {
  TextareaWidget,
  CheckboxWidget,
  SelectWidget,
  RadioWidget,
  CheckboxesWidget,
};

function FieldTemplate({
  schema,
  label,
  children,
  rawErrors,
  rawDescription,
  required,
  hidden,
  disabled,
  displayLabel,
}: FieldTemplateProps) {
  if (hidden) return <div hidden>{children}</div>;
  const error = rawErrors?.[0];
  if (schema.type === "boolean") {
    return (
      <FormField
        layout="inline"
        label={label}
        help={rawDescription}
        error={error}
        disabled={disabled}
      >
        {children}
      </FormField>
    );
  }
  if (!displayLabel) {
    return (
      <>
        {children}
        {error ? <p className="text-sm font-semibold text-danger">{error}</p> : null}
      </>
    );
  }
  // Only multi-select arrays reach this point as arrays: a group of checkboxes.
  const group = schema.type === "array";
  return (
    <FormField
      layout={group ? "group" : "stacked"}
      label={label}
      help={rawDescription}
      error={error}
      required={required}
      disabled={disabled}
    >
      {children}
    </FormField>
  );
}

function ObjectFieldTemplate({
  title,
  properties,
  fieldPathId,
  errorSchema,
  description,
}: ObjectFieldTemplateProps) {
  const root = fieldPathId.path.length === 0;
  const errors = errorSchema?.__errors;
  const body = (
    <div className="flex flex-col gap-4">
      {properties
        .filter((property) => !property.hidden)
        .map((property) => (
          <div key={property.name}>{property.content}</div>
        ))}
    </div>
  );
  if (root) return body;
  const isItem = typeof fieldPathId.path[fieldPathId.path.length - 1] === "number";
  if (isItem) return body;
  return (
    <fieldset className="flex min-w-0 flex-col gap-3 border-l-2 border-border pl-4">
      <legend className="mb-1 text-md font-semibold text-text">{title}</legend>
      {typeof description === "string" ? (
        <p className="text-sm text-text-muted">{description}</p>
      ) : null}
      {errors?.map((message) => (
        <p key={message} className="text-sm font-semibold text-danger">
          {message}
        </p>
      ))}
      {body}
    </fieldset>
  );
}

function ArrayFieldTemplate({
  title,
  items,
  canAdd,
  onAddClick,
  schema,
  errorSchema,
  disabled,
  readonly,
}: ArrayFieldTemplateProps) {
  const t = useTranslations("modules.editor");
  const errors = errorSchema?.__errors;
  return (
    <fieldset className="flex min-w-0 flex-col gap-3">
      <legend className="mb-1 text-md font-semibold text-text">{title}</legend>
      {typeof schema.description === "string" ? (
        <p className="text-sm text-text-muted">{schema.description}</p>
      ) : null}
      {errors?.map((message) => (
        <p key={message} className="text-sm font-semibold text-danger">
          {message}
        </p>
      ))}
      {items.length === 0 ? <p className="text-md text-text-muted">{t("emptyList")}</p> : null}
      <div className="flex flex-col gap-3">{items}</div>
      {canAdd && !disabled && !readonly ? (
        <Button variant="secondary" className="self-start" onClick={onAddClick}>
          <Icon icon={Plus} />
          {t("addItem")}
        </Button>
      ) : null}
    </fieldset>
  );
}

function ArrayFieldItemTemplate({
  children,
  buttonsProps,
  index,
  hasToolbar,
}: ArrayFieldItemTemplateProps) {
  const t = useTranslations("modules.editor");
  return (
    <div className="flex flex-col gap-3 rounded-sm border border-border p-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-sm font-semibold text-text-muted tabular-nums">
          {t("itemNumber", { number: index + 1 })}
        </span>
        {hasToolbar ? <ArrayFieldItemButtons {...buttonsProps} /> : null}
      </div>
      {children}
    </div>
  );
}

function ArrayFieldItemButtons({
  hasMoveUp,
  hasMoveDown,
  hasRemove,
  onMoveUpItem,
  onMoveDownItem,
  onRemoveItem,
  disabled,
  readonly,
}: ArrayFieldItemButtonsTemplateProps) {
  const t = useTranslations("modules.editor");
  const off = disabled || readonly;
  return (
    <div className="flex items-center gap-1">
      {hasMoveUp ? (
        <IconButton label={t("moveUp")} disabled={off} onClick={onMoveUpItem}>
          <Icon icon={ArrowUp} />
        </IconButton>
      ) : null}
      {hasMoveDown ? (
        <IconButton label={t("moveDown")} disabled={off} onClick={onMoveDownItem}>
          <Icon icon={ArrowDown} />
        </IconButton>
      ) : null}
      {hasRemove ? (
        <IconButton label={t("removeItem")} disabled={off} onClick={onRemoveItem}>
          <Icon icon={Trash2} />
        </IconButton>
      ) : null}
    </div>
  );
}

function NoButton(_props: IconButtonProps) {
  return null;
}

const templates: Partial<TemplatesType> = {
  BaseInputTemplate,
  FieldTemplate,
  ObjectFieldTemplate,
  ArrayFieldTemplate,
  ArrayFieldItemTemplate,
  ArrayFieldItemButtonsTemplate: ArrayFieldItemButtons,
  // Errors and help are rendered by `FieldTemplate` through `FormField`.
  FieldErrorTemplate: () => null,
  FieldHelpTemplate: () => null,
  DescriptionFieldTemplate: () => null,
  TitleFieldTemplate: () => null,
  ErrorListTemplate: () => null,
  ButtonTemplates: {
    SubmitButton: () => null,
    AddButton: NoButton,
    CopyButton: NoButton,
    RemoveButton: NoButton,
    MoveUpButton: NoButton,
    MoveDownButton: NoButton,
    ClearButton: NoButton,
  },
};

export interface SchemaFormProps {
  schema: ConfigSchema;
  value: ModuleConfig;
  onChange: (next: ModuleConfig) => void;
  /** Server problems of the last save or check, shown at the fields they name. */
  errors?: readonly ConfigFieldError[];
  /** Text for an error code. */
  messageFor: (code: string) => string;
  disabled?: boolean;
}

/**
 * Generic configuration form generated from the module's JSON Schema (`@rjsf/core` with
 * `components/ui` widgets). Labels, help and option names come from the module catalog
 * (`config.<path>.label|help|options.<value>`), falling back to the schema. It edits the same
 * object as the YAML tab and never validates itself: the server (and the YAML tab's schema
 * check) decide.
 */
export function SchemaForm({
  schema,
  value,
  onChange,
  errors = [],
  messageFor,
  disabled,
}: SchemaFormProps) {
  const t = useModuleTranslations();
  const prepared = useMemo(() => {
    const catalog: SchemaCatalog = {
      label: (path) => (t.has(`config.${path}.label`) ? t(`config.${path}.label`) : undefined),
      help: (path) => (t.has(`config.${path}.help`) ? t(`config.${path}.help`) : undefined),
      option: (path, option) =>
        t.has(`config.${path}.options.${option}`)
          ? t(`config.${path}.options.${option}`)
          : undefined,
    };
    return prepareSchema(schema, catalog) as RJSFSchema;
  }, [schema, t]);
  const extraErrors = useMemo(() => toErrorTree(errors, messageFor), [errors, messageFor]);
  const rootErrors = errorsAt(errors, "");

  return (
    <div className="flex flex-col gap-4">
      {rootErrors.map((error) => (
        <p key={error.code} role="alert" className="text-md font-semibold text-danger">
          {messageFor(error.code)}
        </p>
      ))}
      <Form
        tagName="div"
        schema={prepared}
        formData={value}
        validator={validator}
        templates={templates}
        widgets={widgets}
        extraErrors={extraErrors as ErrorSchema}
        showErrorList={false}
        noHtml5Validate
        liveOmit={false}
        omitExtraData={false}
        disabled={disabled}
        onChange={(event) => onChange((event.formData ?? {}) as ModuleConfig)}
      />
    </div>
  );
}
