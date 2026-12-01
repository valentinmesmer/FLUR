// SPDX-License-Identifier: MIT
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "./cn";

const initialsVariants = cva(
  "inline-flex shrink-0 select-none items-center justify-center rounded-full border font-semibold tabular-nums",
  {
    variants: {
      size: {
        sm: "size-8 text-xs",
        md: "size-control text-sm",
        lg: "size-14 text-md",
      },
      own: {
        true: "border-accent bg-accent-soft text-text",
        false: "border-border-strong bg-surface-sunken text-text",
      },
    },
    defaultVariants: { size: "md", own: false },
  },
);

/** First letter of the first and of the last word, upper-case; a single word gives one letter. */
export function getInitials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const first = words[0];
  if (!first) return "?";
  const last = words.length > 1 ? words[words.length - 1] : undefined;
  const letter = (word: string) => Array.from(word.replace(/^[^\p{L}\p{N}]+/u, ""))[0] ?? "";
  const result = `${letter(first)}${last ? letter(last) : ""}`.toLocaleUpperCase();
  return result || "?";
}

export interface InitialsProps extends Omit<VariantProps<typeof initialsVariants>, "own"> {
  name: string;
  /** Marks the avatar of the signed-in resident ("yours"). */
  own?: boolean;
  /** Hide from assistive technology when the name is printed next to the avatar. */
  decorative?: boolean;
  className?: string;
}

/** Resident avatar from initials; neutral colours, the accent only marks "yours". */
export function Initials({
  name,
  size,
  own = false,
  decorative = false,
  className,
}: InitialsProps) {
  const classes = cn(initialsVariants({ size, own }), className);
  if (decorative) {
    return (
      <span aria-hidden="true" className={classes}>
        {getInitials(name)}
      </span>
    );
  }
  return (
    <span role="img" aria-label={name} className={classes}>
      <span aria-hidden="true">{getInitials(name)}</span>
    </span>
  );
}
