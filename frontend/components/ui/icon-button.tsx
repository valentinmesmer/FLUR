// SPDX-License-Identifier: MIT
import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";

const iconButtonVariants = cva(
  "inline-flex size-control shrink-0 items-center justify-center rounded-sm border transition-fast disabled:opacity-60",
  {
    variants: {
      variant: {
        ghost: "border-transparent bg-transparent text-text hover:bg-surface-sunken",
        secondary: "border-border-strong bg-surface text-text hover:bg-surface-sunken",
      },
    },
    defaultVariants: { variant: "ghost" },
  },
);

export type IconButtonProps = Omit<ComponentProps<"button">, "aria-label" | "children"> &
  VariantProps<typeof iconButtonVariants> & {
    /** Accessible name; required because the button shows only an icon. */
    label: string;
    /** An `Icon` element. */
    children: ReactNode;
  };

export function IconButton({
  label,
  variant,
  className,
  type = "button",
  children,
  ...props
}: IconButtonProps) {
  return (
    <button
      type={type}
      aria-label={label}
      className={cn(iconButtonVariants({ variant }), className)}
      {...props}
    >
      {children}
    </button>
  );
}
