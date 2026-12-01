// SPDX-License-Identifier: MIT
import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "./cn";

/**
 * Class names of a button; use it to style links (`<Link className={buttonVariants({...})}>`).
 * `primary` is the one accent action per view, `danger` is for destructive actions.
 * Height is a minimum: a long label wraps instead of sticking out. For previous/next use `Stepper`.
 */
export const buttonVariants = cva(
  "inline-flex max-w-full items-center justify-center gap-2 rounded-sm border text-center leading-tight transition-fast disabled:opacity-60",
  {
    variants: {
      variant: {
        primary: "border-accent bg-accent font-semibold text-accent-contrast hover:opacity-90",
        secondary: "border-border-strong bg-surface text-text hover:bg-surface-sunken",
        ghost: "border-transparent bg-transparent text-text hover:bg-surface-sunken",
        danger: "border-danger bg-surface text-danger hover:bg-surface-sunken",
      },
      size: {
        md: "min-h-control px-3 py-1 text-sm sm:px-4",
        lg: "min-h-14 px-6 py-2 text-lg",
      },
    },
    defaultVariants: { variant: "secondary", size: "md" },
  },
);

export type ButtonProps = ComponentProps<"button"> & VariantProps<typeof buttonVariants>;

export function Button({ variant, size, className, type = "button", ...props }: ButtonProps) {
  return (
    <button type={type} className={cn(buttonVariants({ variant, size }), className)} {...props} />
  );
}
