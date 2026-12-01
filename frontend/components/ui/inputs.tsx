// SPDX-License-Identifier: MIT
"use client";

import * as CheckboxPrimitive from "@radix-ui/react-checkbox";
import * as RadioGroupPrimitive from "@radix-ui/react-radio-group";
import * as SelectPrimitive from "@radix-ui/react-select";
import * as SwitchPrimitive from "@radix-ui/react-switch";
import { Check, ChevronDown } from "lucide-react";
import { type ComponentProps, useId } from "react";
import { cn } from "./cn";
import { useFieldControl } from "./form-field";
import { Icon } from "./icon";

const fieldClass =
  "w-full rounded-sm border border-border-strong bg-surface px-3 text-md text-text placeholder:text-text-muted aria-invalid:border-danger aria-invalid:border-2 disabled:bg-surface-sunken disabled:text-text-muted";

/** Text input. Inside a `FormField` it takes id, description and invalid state from the field. */
export function Input({ className, ...props }: ComponentProps<"input">) {
  const field = useFieldControl();
  return <input {...field} {...props} className={cn(fieldClass, "h-control", className)} />;
}

export function Textarea({ className, rows = 4, ...props }: ComponentProps<"textarea">) {
  const field = useFieldControl();
  return (
    <textarea
      {...field}
      rows={rows}
      {...props}
      className={cn(fieldClass, "min-h-24 py-2", className)}
    />
  );
}

/** Native time input (`value` as `HH:MM`). */
export function TimeInput({ className, ...props }: Omit<ComponentProps<"input">, "type">) {
  return <Input type="time" className={cn("tabular-nums", className)} {...props} />;
}

export interface SelectOption {
  /** Must not be empty. */
  value: string;
  label: string;
  disabled?: boolean;
}

export interface SelectProps {
  options: readonly SelectOption[];
  value?: string;
  defaultValue?: string;
  onValueChange?: (value: string) => void;
  /** Text shown while no value is selected. */
  placeholder?: string;
  name?: string;
  disabled?: boolean;
  className?: string;
}

export function Select({
  options,
  value,
  defaultValue,
  onValueChange,
  placeholder,
  name,
  disabled,
  className,
}: SelectProps) {
  const field = useFieldControl();
  return (
    <SelectPrimitive.Root
      value={value}
      defaultValue={defaultValue}
      onValueChange={onValueChange}
      name={name}
      disabled={disabled ?? field.disabled}
    >
      <SelectPrimitive.Trigger
        id={field.id}
        aria-describedby={field["aria-describedby"]}
        aria-invalid={field["aria-invalid"]}
        aria-labelledby={field["aria-labelledby"]}
        className={cn(
          fieldClass,
          "flex h-control items-center justify-between gap-2 text-left data-placeholder:text-text-muted",
          className,
        )}
      >
        <SelectPrimitive.Value placeholder={placeholder} />
        <SelectPrimitive.Icon asChild>
          <Icon icon={ChevronDown} />
        </SelectPrimitive.Icon>
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal>
        <SelectPrimitive.Content
          position="popper"
          sideOffset={4}
          className="z-50 max-h-72 min-w-40 overflow-hidden rounded-md border border-border bg-surface text-text shadow-overlay animate-fade-in"
        >
          <SelectPrimitive.Viewport className="p-1">
            {options.map((option) => (
              <SelectPrimitive.Item
                key={option.value}
                value={option.value}
                disabled={option.disabled}
                className="relative flex min-h-control cursor-pointer select-none items-center rounded-sm py-2 pr-3 pl-8 text-md outline-none state-highlighted:bg-accent-soft state-disabled:text-text-muted"
              >
                <span className="absolute left-2 inline-flex items-center">
                  <SelectPrimitive.ItemIndicator>
                    <Icon icon={Check} />
                  </SelectPrimitive.ItemIndicator>
                </span>
                <SelectPrimitive.ItemText>{option.label}</SelectPrimitive.ItemText>
              </SelectPrimitive.Item>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  );
}

export function Checkbox({
  className,
  ...props
}: Omit<ComponentProps<typeof CheckboxPrimitive.Root>, "children">) {
  const field = useFieldControl();
  return (
    <CheckboxPrimitive.Root
      {...field}
      {...props}
      className={cn(
        "flex size-6 shrink-0 items-center justify-center rounded-sm border border-border-strong bg-surface text-accent-contrast transition-fast state-checked:border-accent state-checked:bg-accent disabled:bg-surface-sunken aria-invalid:border-danger aria-invalid:border-2",
        className,
      )}
    >
      <CheckboxPrimitive.Indicator>
        <Icon icon={Check} small />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}

export function Switch({
  className,
  ...props
}: Omit<ComponentProps<typeof SwitchPrimitive.Root>, "children">) {
  const field = useFieldControl();
  return (
    <SwitchPrimitive.Root
      {...field}
      {...props}
      className={cn(
        "inline-flex h-6 w-11 shrink-0 items-center rounded-full border border-border-strong bg-surface-sunken px-0.5 transition-fast state-checked:border-accent state-checked:bg-accent disabled:opacity-60",
        className,
      )}
    >
      <SwitchPrimitive.Thumb className="block size-4 rounded-full bg-text-muted transition-transform duration-150 state-checked:translate-x-5 state-checked:bg-accent-contrast" />
    </SwitchPrimitive.Root>
  );
}

export interface RadioOption {
  value: string;
  label: string;
  /** Optional second line. */
  description?: string;
  disabled?: boolean;
}

export interface RadioGroupProps
  extends Omit<ComponentProps<typeof RadioGroupPrimitive.Root>, "children"> {
  options: readonly RadioOption[];
}

/** Use inside `<FormField layout="group">` so the legend names the group. */
export function RadioGroup({ options, className, ...props }: RadioGroupProps) {
  const field = useFieldControl();
  const base = useId();
  return (
    <RadioGroupPrimitive.Root
      aria-labelledby={field["aria-labelledby"]}
      aria-describedby={field["aria-describedby"]}
      aria-invalid={field["aria-invalid"]}
      disabled={field.disabled}
      {...props}
      className={cn("flex flex-col gap-1", className)}
    >
      {options.map((option, index) => {
        const id = `${base}-${index}`;
        const descriptionId = option.description ? `${id}-description` : undefined;
        return (
          <div key={option.value} className="flex min-h-control items-start gap-3 py-2">
            <RadioGroupPrimitive.Item
              id={id}
              value={option.value}
              disabled={option.disabled}
              aria-describedby={descriptionId}
              className="mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-full border border-border-strong bg-surface transition-fast state-checked:border-accent disabled:bg-surface-sunken"
            >
              <RadioGroupPrimitive.Indicator className="block size-3 rounded-full bg-accent" />
            </RadioGroupPrimitive.Item>
            <div className="flex flex-col">
              <label htmlFor={id} className="text-md text-text">
                {option.label}
              </label>
              {option.description ? (
                <span id={descriptionId} className="text-sm text-text-muted">
                  {option.description}
                </span>
              ) : null}
            </div>
          </div>
        );
      })}
    </RadioGroupPrimitive.Root>
  );
}
