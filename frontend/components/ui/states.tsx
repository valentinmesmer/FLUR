// SPDX-License-Identifier: MIT
"use client";

import { CircleAlert, Clock } from "lucide-react";
import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { Button } from "./button";
import { cn } from "./cn";
import { Icon } from "./icon";
import { useInPanel } from "./panel";

export interface EmptyStateProps {
  /** One sentence: what is missing and why that is fine. */
  message: string;
  /** One action, usually a `Button`. */
  action?: ReactNode;
  className?: string;
}

export function EmptyState({ message, action, className }: EmptyStateProps) {
  const inPanel = useInPanel();
  return (
    <div className={cn("flex flex-col items-start gap-3", inPanel ? "py-2" : "py-4", className)}>
      <p className="text-md text-text-muted">{message}</p>
      {action}
    </div>
  );
}

export interface ErrorStateProps {
  /** What happened and what to do; never "Oops". */
  message: string;
  onRetry?: () => void;
  /** Defaults to the shared "retry" text. */
  retryLabel?: string;
  className?: string;
}

export function ErrorState({ message, onRetry, retryLabel, className }: ErrorStateProps) {
  const t = useTranslations("ui.common");
  const inPanel = useInPanel();
  return (
    <div
      role="alert"
      className={cn("flex flex-col items-start gap-3", inPanel ? "py-2" : "py-4", className)}
    >
      <p className="flex items-start gap-2 text-md text-text">
        <Icon icon={CircleAlert} className="mt-0.5 text-danger" />
        <span>{message}</span>
      </p>
      {onRetry ? (
        <Button variant="secondary" onClick={onRetry}>
          {retryLabel ?? t("retry")}
        </Button>
      ) : null}
    </div>
  );
}

export interface StaleNoticeProps {
  /** Overrides the default text, e.g. with the time of the last update. */
  message?: string;
  className?: string;
}

/** Quiet indicator above stale data ("last data" stays visible). */
export function StaleNotice({ message, className }: StaleNoticeProps) {
  const t = useTranslations("ui.state");
  return (
    <p role="status" className={cn("flex items-center gap-2 text-sm text-text-muted", className)}>
      <Icon icon={Clock} small />
      <span>{message ?? t("stale")}</span>
    </p>
  );
}
