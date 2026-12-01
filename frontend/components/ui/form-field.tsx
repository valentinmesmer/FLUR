// SPDX-License-Identifier: MIT
"use client";

import { CircleAlert } from "lucide-react";
import { createContext, type ReactNode, useContext, useId } from "react";
import { cn } from "./cn";
import { Icon } from "./icon";

interface FieldContextValue {
  id: string;
  labelId: string;
  describedBy: string | undefined;
  invalid: boolean;
  required: boolean;
  disabled: boolean;
}

const FieldContext = createContext<FieldContextValue | null>(null);

/**
 * Props every form control takes from its surrounding `FormField` (id, description, invalid).
 * Explicit props on the control win. Outside a `FormField` this returns an empty object.
 */
export function useFieldControl(): Partial<{
  id: string;
  "aria-describedby": string;
  "aria-invalid": true;
  "aria-required": true;
  "aria-labelledby": string;
  disabled: true;
}> {
  const field = useContext(FieldContext);
  if (!field) return {};
  return {
    id: field.id,
    "aria-describedby": field.describedBy,
    "aria-invalid": field.invalid || undefined,
    "aria-required": field.required || undefined,
    "aria-labelledby": field.labelId,
    disabled: field.disabled || undefined,
  };
}

export interface FormFieldProps {
  label: string;
  /** Short hint shown below the control. */
  help?: string;
  /** Error message; marks the control invalid. Say what happened and what to do. */
  error?: string;
  required?: boolean;
  disabled?: boolean;
  /**
   * `stacked`: label above the control (Input, Textarea, Select, DatePicker, TimeInput).
   * `inline`: control first, label right of it (Checkbox, Switch).
   * `group`: `fieldset` with a legend (RadioGroup).
   */
  layout?: "stacked" | "inline" | "group";
  className?: string;
  children: ReactNode;
}

/** Label, help and error text wired to exactly one control (ids and ARIA are set for you). */
export function FormField({
  label,
  help,
  error,
  required = false,
  disabled = false,
  layout = "stacked",
  className,
  children,
}: FormFieldProps) {
  const base = useId();
  const id = `${base}-control`;
  const labelId = `${base}-label`;
  const helpId = help ? `${base}-help` : undefined;
  const errorId = error ? `${base}-error` : undefined;
  const describedBy = [helpId, errorId].filter(Boolean).join(" ") || undefined;
  const value: FieldContextValue = {
    id,
    labelId,
    describedBy,
    invalid: Boolean(error),
    required,
    disabled,
  };

  const labelContent = (
    <>
      {label}
      {required ? (
        <span aria-hidden="true" className="ml-1 text-text-muted">
          *
        </span>
      ) : null}
    </>
  );

  const messages = (
    <>
      {help ? (
        <p id={helpId} className="text-sm text-text-muted">
          {help}
        </p>
      ) : null}
      {error ? (
        <p id={errorId} className="flex items-start gap-2 text-sm font-semibold text-danger">
          <Icon icon={CircleAlert} className="mt-0.5" />
          <span>{error}</span>
        </p>
      ) : null}
    </>
  );

  if (layout === "group") {
    return (
      <FieldContext.Provider value={value}>
        <fieldset
          className={cn("flex min-w-0 flex-col gap-2", className)}
          aria-describedby={describedBy}
          disabled={disabled || undefined}
        >
          <legend id={labelId} className="mb-2 text-md font-semibold text-text">
            {labelContent}
          </legend>
          {children}
          {messages}
        </fieldset>
      </FieldContext.Provider>
    );
  }

  if (layout === "inline") {
    return (
      <FieldContext.Provider value={value}>
        <div className={cn("flex flex-col gap-1", className)}>
          <div className="flex min-h-control items-center gap-3">
            {children}
            <label
              id={labelId}
              htmlFor={id}
              className="text-md text-text aria-disabled:text-text-muted"
              aria-disabled={disabled || undefined}
            >
              {labelContent}
            </label>
          </div>
          {messages}
        </div>
      </FieldContext.Provider>
    );
  }

  return (
    <FieldContext.Provider value={value}>
      <div className={cn("flex flex-col gap-1", className)}>
        <label id={labelId} htmlFor={id} className="text-md font-semibold text-text">
          {labelContent}
        </label>
        {children}
        {messages}
      </div>
    </FieldContext.Provider>
  );
}
