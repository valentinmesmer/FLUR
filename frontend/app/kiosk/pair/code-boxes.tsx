// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { type ClipboardEvent, type KeyboardEvent, useId, useRef } from "react";
import { Input } from "@/components/ui";
import { CODE_LENGTH, normalizeCode } from "@/lib/kiosk/pairing";

/** Stable keys, one per box position. */
const BOXES = Array.from({ length: CODE_LENGTH }, (_, index) => `box-${index}`);

/** Letters and digits only, upper case; what a pairing code consists of. */
function clean(input: string): string {
  return normalizeCode(input).replace(/[^A-Z0-9]/g, "");
}

/**
 * One box per character of the pairing code, like a 2FA field: typing moves on, backspace goes
 * back, a pasted code fills all boxes. `value` holds at most `CODE_LENGTH` characters.
 */
export function CodeBoxes({
  value,
  onChange,
  onComplete,
}: {
  value: string;
  onChange: (value: string) => void;
  /** Called with the full code when the last box is filled. */
  onComplete?: (value: string) => void;
}) {
  const t = useTranslations("kiosk.pair");
  const base = useId();
  const refs = useRef<(HTMLInputElement | null)[]>([]);

  function focus(index: number) {
    const box = refs.current[Math.max(0, Math.min(CODE_LENGTH - 1, index))];
    box?.focus();
    box?.select();
  }

  /** Writes `typed` into the boxes from `index` on; keeps the other characters. */
  function put(index: number, typed: string) {
    const chars = clean(typed);
    if (!chars) return;
    const padded = value.padEnd(CODE_LENGTH, " ").split("");
    for (const [offset, char] of [...chars].entries()) {
      if (index + offset < CODE_LENGTH) padded[index + offset] = char;
    }
    const next = padded.join("").trimEnd();
    onChange(next);
    focus(index + chars.length);
    if (clean(next).length === CODE_LENGTH && !next.includes(" ")) onComplete?.(next);
  }

  function onKeyDown(index: number, event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Backspace") {
      event.preventDefault();
      const padded = value.padEnd(CODE_LENGTH, " ").split("");
      const target = value[index]?.trim() ? index : index - 1;
      if (target < 0) return;
      padded[target] = " ";
      onChange(padded.join("").trimEnd());
      focus(target);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      focus(index - 1);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      focus(index + 1);
    }
  }

  function onPaste(index: number, event: ClipboardEvent<HTMLInputElement>) {
    event.preventDefault();
    put(index, event.clipboardData.getData("text"));
  }

  return (
    <div className="flex w-full items-center gap-3">
      {[BOXES.slice(0, CODE_LENGTH / 2), BOXES.slice(CODE_LENGTH / 2)].map((group, groupIndex) => (
        <div key={group[0]} className="grid min-w-0 flex-1 grid-cols-4 gap-2">
          {group.map((key, offset) => {
            const index = groupIndex * (CODE_LENGTH / 2) + offset;
            return (
              <Input
                key={key}
                id={`${base}-${index}`}
                ref={(node) => {
                  refs.current[index] = node;
                }}
                // The shared FormField label is the group's legend; each box names its position.
                aria-labelledby={undefined}
                aria-label={t("charLabel", { index: index + 1, total: CODE_LENGTH })}
                value={value[index]?.trim() ?? ""}
                onChange={(event) => put(index, event.target.value)}
                onKeyDown={(event) => onKeyDown(index, event)}
                onPaste={(event) => onPaste(index, event)}
                onFocus={(event) => event.target.select()}
                className="h-16 min-w-0 px-0 text-center font-mono text-2xl font-semibold uppercase"
                autoComplete={index === 0 ? "one-time-code" : "off"}
                autoCapitalize="characters"
                autoCorrect="off"
                spellCheck={false}
                inputMode="text"
                enterKeyHint="go"
                autoFocus={index === 0}
              />
            );
          })}
        </div>
      ))}
    </div>
  );
}
