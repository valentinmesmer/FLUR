// SPDX-License-Identifier: MIT
import { type ClassValue, clsx } from "clsx";

/**
 * Joins class names. `className` props on UI components are for layout (width, margin, grid
 * placement) only; components do not merge conflicting utilities.
 */
export function cn(...values: ClassValue[]): string {
  return clsx(values);
}
