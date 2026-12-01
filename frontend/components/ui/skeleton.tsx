// SPDX-License-Identifier: MIT
"use client";

import { useEffect, useState } from "react";
import { cn } from "./cn";

/** Milliseconds a skeleton stays invisible, so quick loads never flash a placeholder. */
export const SKELETON_DELAY_MS = 300;

export interface SkeletonProps {
  /** Size and shape through width and height utilities, matching the final layout. */
  className?: string;
  /** Override only in tests. */
  delay?: number;
}

/**
 * Flat placeholder block. It occupies its space immediately but becomes visible only after
 * 300 ms. Static, no shimmer. Mark the loading region with `aria-busy` on the parent.
 */
export function Skeleton({ className, delay = SKELETON_DELAY_MS }: SkeletonProps) {
  const [visible, setVisible] = useState(delay <= 0);
  useEffect(() => {
    if (delay <= 0) return;
    const timer = setTimeout(() => setVisible(true), delay);
    return () => clearTimeout(timer);
  }, [delay]);
  return (
    <div
      aria-hidden="true"
      data-skeleton=""
      data-visible={visible}
      className={cn("rounded-sm bg-surface-sunken", !visible && "invisible", className)}
    />
  );
}

/** A block of text lines; the last line is shorter. */
export function SkeletonText({ lines = 3, delay }: { lines?: number; delay?: number }) {
  return (
    <div className="flex flex-col gap-2" aria-hidden="true">
      {Array.from({ length: lines }, (_, index) => (
        <Skeleton
          // biome-ignore lint/suspicious/noArrayIndexKey: static placeholder lines
          key={index}
          delay={delay}
          className={cn("h-4", index === lines - 1 && lines > 1 ? "w-2/3" : "w-full")}
        />
      ))}
    </div>
  );
}
