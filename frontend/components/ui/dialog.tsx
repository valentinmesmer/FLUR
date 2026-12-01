// SPDX-License-Identifier: MIT
"use client";

import * as DialogPrimitive from "@radix-ui/react-dialog";
import { useTranslations } from "next-intl";
import { type ReactNode, useRef, useState } from "react";
import { Button } from "./button";
import { OverlayBody, OverlayFooter, OverlayHeader, overlayScrimClass } from "./overlay";

const dialogSurfaceClass =
  "fixed inset-0 z-50 flex h-dvh flex-col overflow-hidden bg-surface animate-slide-up sm:inset-auto sm:top-1/2 sm:left-1/2 sm:h-auto sm:max-h-9/10 sm:w-11/12 sm:max-w-md sm:-translate-x-1/2 sm:-translate-y-1/2 sm:rounded-md sm:border sm:border-border sm:shadow-overlay sm:animate-fade-in";

export interface DialogProps {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Element that opens the dialog (rendered as the trigger, must be a single button). */
  trigger?: ReactNode;
  title: string;
  description?: string;
  children?: ReactNode;
  /** Buttons, right-aligned. */
  footer?: ReactNode;
}

/**
 * Modal for confirmations and short forms: full screen on the phone, centred from 640 px. Focus is
 * trapped; Escape closes. A form puts its buttons in `footer` (`<Button type="submit" form={id}>`).
 */
export function Dialog({
  open,
  onOpenChange,
  trigger,
  title,
  description,
  children,
  footer,
}: DialogProps) {
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      {trigger ? <DialogPrimitive.Trigger asChild>{trigger}</DialogPrimitive.Trigger> : null}
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className={overlayScrimClass} />
        <DialogPrimitive.Content
          {...(description ? {} : { "aria-describedby": undefined })}
          className={dialogSurfaceClass}
        >
          <OverlayHeader title={title} description={description} />
          <OverlayBody>{children}</OverlayBody>
          {footer ? <OverlayFooter>{footer}</OverlayFooter> : null}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

interface ConfirmDialogBase {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  /** What happens and what the consequences are. */
  description: string;
  /** Verb phrase for the confirm button ("Raum löschen"), never "OK" or "Ja". */
  confirmLabel: string;
  /** Defaults to the shared "cancel" text. */
  cancelLabel?: string;
  /**
   * Runs on confirm. The dialog closes when it resolves and stays open when it throws; handle and
   * report errors (toast) inside.
   */
  onConfirm: () => void | Promise<void>;
}

export type ConfirmDialogProps =
  | (ConfirmDialogBase & {
      destructive: true;
      /** Destructive confirms always name the object that is affected. */
      objectName: string;
    })
  | (ConfirmDialogBase & { destructive?: false; objectName?: string });

/** Confirmation. Destructive: red button, names the object, focus starts on "cancel". */
export function ConfirmDialog(props: ConfirmDialogProps) {
  const { open, onOpenChange, title, description, confirmLabel, cancelLabel, onConfirm } = props;
  const t = useTranslations("ui.common");
  const [pending, setPending] = useState(false);
  const cancelRef = useRef<HTMLButtonElement>(null);

  async function confirm() {
    setPending(true);
    try {
      await onConfirm();
      onOpenChange(false);
    } catch {
      // The caller reports the failure; the dialog stays open so the user can retry.
    } finally {
      setPending(false);
    }
  }

  return (
    <DialogPrimitive.Root open={open} onOpenChange={pending ? undefined : onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className={overlayScrimClass} />
        <DialogPrimitive.Content
          role="alertdialog"
          onOpenAutoFocus={(event) => {
            if (props.destructive) {
              event.preventDefault();
              cancelRef.current?.focus();
            }
          }}
          className={dialogSurfaceClass}
        >
          <OverlayHeader title={title} description={description} />
          <OverlayBody>
            {props.objectName ? (
              <p className="rounded-sm border border-border bg-surface-sunken px-3 py-2 text-md font-semibold text-text">
                {props.objectName}
              </p>
            ) : null}
          </OverlayBody>
          <OverlayFooter>
            <Button
              ref={cancelRef}
              variant="secondary"
              disabled={pending}
              onClick={() => onOpenChange(false)}
            >
              {cancelLabel ?? t("cancel")}
            </Button>
            <Button
              variant={props.destructive ? "danger" : "primary"}
              disabled={pending}
              onClick={confirm}
            >
              {confirmLabel}
            </Button>
          </OverlayFooter>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
