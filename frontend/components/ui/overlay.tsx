// SPDX-License-Identifier: MIT
"use client";

/** Shared pieces of Dialog and Sheet (both are Radix Dialog). Not exported from the barrel. */
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { Icon } from "./icon";
import { IconButton } from "./icon-button";

export const overlayScrimClass = "fixed inset-0 z-40 bg-text/40 animate-fade-in";

export interface OverlayHeaderProps {
  title: string;
  description?: string;
}

export function OverlayHeader({ title, description }: OverlayHeaderProps) {
  const t = useTranslations("ui.common");
  return (
    <div className="flex shrink-0 items-start justify-between gap-3 border-b border-border px-4 pt-safe-3 pb-3 sm:border-b-0 sm:px-6 sm:pt-6 sm:pb-0">
      <div className="flex min-w-0 flex-col justify-center gap-1 py-2">
        <DialogPrimitive.Title className="text-lg font-semibold text-text">
          {title}
        </DialogPrimitive.Title>
        {description ? (
          <DialogPrimitive.Description className="text-md text-text-muted">
            {description}
          </DialogPrimitive.Description>
        ) : null}
      </div>
      <DialogPrimitive.Close asChild>
        <IconButton label={t("close")} className="-mr-2">
          <Icon icon={X} />
        </IconButton>
      </DialogPrimitive.Close>
    </div>
  );
}

/** Scrollable middle part; header and footer stay put. */
export function OverlayBody({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto overscroll-contain p-4 sm:p-6">
      {children}
    </div>
  );
}

/** Sticky at the bottom of the surface; stacked, full-width actions on the phone. */
export function OverlayFooter({ children }: { children: ReactNode }) {
  return (
    <div className="flex shrink-0 flex-col-reverse gap-2 border-t border-border bg-surface px-4 pt-3 pb-safe-3 sm:flex-row sm:flex-wrap sm:justify-end sm:border-t-0 sm:px-6 sm:pt-0 sm:pb-6">
      {children}
    </div>
  );
}
