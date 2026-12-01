// SPDX-License-Identifier: MIT
"use client";

import { useState } from "react";
import { Input } from "@/components/ui";

/**
 * A whole number between `min` and `max`. While typing the field may be empty or out of range;
 * the value that is saved is always valid, and the field shows it again when it loses focus.
 */
export function NumberInput({
  value,
  min,
  max,
  onValue,
  disabled,
  label,
}: {
  value: number;
  min: number;
  max: number;
  onValue: (value: number) => void;
  disabled?: boolean;
  label?: string;
}) {
  const [text, setText] = useState<string | null>(null);
  return (
    <Input
      aria-label={label}
      type="number"
      inputMode="numeric"
      min={min}
      max={max}
      value={text ?? value}
      disabled={disabled}
      onChange={(event) => {
        setText(event.target.value);
        const parsed = Number.parseInt(event.target.value, 10);
        if (!Number.isNaN(parsed)) onValue(Math.min(max, Math.max(min, parsed)));
      }}
      onBlur={() => setText(null)}
    />
  );
}
