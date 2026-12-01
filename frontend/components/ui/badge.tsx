// SPDX-License-Identifier: MIT
import { cva, type VariantProps } from "class-variance-authority";
import type { ReactNode } from "react";
import { cn } from "./cn";

const badgeVariants = cva(
  "inline-flex items-center rounded-sm border px-2 text-xs font-semibold whitespace-nowrap",
  {
    variants: {
      tone: {
        warning: "border-warning text-warning",
        danger: "border-danger text-danger",
        neutral: "border-border-strong text-text-muted",
      },
    },
    defaultVariants: { tone: "neutral" },
  },
);

export interface BadgeProps extends VariantProps<typeof badgeVariants> {
  /** The status in words ("Überfällig"); the word carries the status, the tone only reinforces it. */
  children: ReactNode;
  className?: string;
}

/** Status only: delayed or overdue (`warning`), cancelled or failed (`danger`), paused (`neutral`). */
export function Badge({ tone = "neutral", children, className }: BadgeProps) {
  return <span className={cn(badgeVariants({ tone }), className)}>{children}</span>;
}
