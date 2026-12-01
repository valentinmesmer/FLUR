// SPDX-License-Identifier: MIT
"use client";

import * as DialogPrimitive from "@radix-ui/react-dialog";
import type { ReactNode } from "react";
import { OverlayBody, OverlayFooter, OverlayHeader, overlayScrimClass } from "./overlay";

export interface SheetProps {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Element that opens the sheet (rendered as the trigger, must be a single button). */
  trigger?: ReactNode;
  title: string;
  description?: string;
  children?: ReactNode;
  footer?: ReactNode;
}

/** Full screen on the phone, bottom sheet from 640 px, side sheet from 900 px. Same behaviour as `Dialog`. */
export function Sheet({
  open,
  onOpenChange,
  trigger,
  title,
  description,
  children,
  footer,
}: SheetProps) {
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      {trigger ? <DialogPrimitive.Trigger asChild>{trigger}</DialogPrimitive.Trigger> : null}
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className={overlayScrimClass} />
        <DialogPrimitive.Content
          {...(description ? {} : { "aria-describedby": undefined })}
          className="fixed inset-0 z-50 flex h-dvh flex-col overflow-hidden bg-surface animate-slide-up sm:top-auto sm:h-auto sm:max-h-9/10 sm:rounded-t-md sm:border sm:border-border sm:shadow-overlay md:top-0 md:left-auto md:max-h-none md:w-96 md:max-w-full md:rounded-t-none md:rounded-l-md md:animate-slide-in-right"
        >
          <OverlayHeader title={title} description={description} />
          <OverlayBody>
            <div className="flex-1">{children}</div>
          </OverlayBody>
          {footer ? <OverlayFooter>{footer}</OverlayFooter> : null}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
