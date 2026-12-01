// SPDX-License-Identifier: MIT
import type { LucideIcon } from "lucide-react";
import { cn } from "./cn";

export interface IconProps {
  /** A lucide icon component. */
  icon: LucideIcon;
  /** 16 px glyph for dense spots (inside a checkbox); default is 20 px (24 px kiosk). */
  small?: boolean;
  className?: string;
}

/** Decorative icon, stroke 1.75. Pair it with text or an accessible label. */
export function Icon({ icon: Glyph, small = false, className }: IconProps) {
  return (
    <Glyph
      aria-hidden="true"
      strokeWidth={1.75}
      className={cn("shrink-0", small ? "size-4" : "size-icon", className)}
    />
  );
}
