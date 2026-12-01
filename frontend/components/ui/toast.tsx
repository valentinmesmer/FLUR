// SPDX-License-Identifier: MIT
"use client";

import * as ToastPrimitive from "@radix-ui/react-toast";
import { TriangleAlert, X } from "lucide-react";
import { useTranslations } from "next-intl";
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
} from "react";
import { Icon } from "./icon";

export interface ToastOptions {
  /** Short feedback sentence ("Aufgabe gelöscht"). */
  title: string;
  description?: string;
  /** `danger` for failures. */
  tone?: "default" | "danger";
  /** Offer an undo (or retry) where possible. */
  actionLabel?: string;
  onAction?: () => void;
  /** Milliseconds; defaults to 5000 (8000 with an action). */
  duration?: number;
}

interface ToastItem extends ToastOptions {
  id: number;
}

interface ToastApi {
  toast: (options: ToastOptions) => number;
  dismiss: (id: number) => void;
}

const ToastContext = createContext<ToastApi | null>(null);

export function useToast(): ToastApi {
  const api = useContext(ToastContext);
  if (!api) throw new Error("useToast requires <ToastProvider>.");
  return api;
}

/** Mount once near the root (inside the intl provider). Provides `useToast()` and the viewport. */
export function ToastProvider({ children }: { children: ReactNode }) {
  const t = useTranslations("ui.toast");
  const [items, setItems] = useState<ToastItem[]>([]);
  const counter = useRef(0);

  const dismiss = useCallback((id: number) => {
    setItems((current) => current.filter((item) => item.id !== id));
  }, []);

  const toast = useCallback((options: ToastOptions) => {
    counter.current += 1;
    const id = counter.current;
    setItems((current) => [...current, { ...options, id }]);
    return id;
  }, []);

  const api = useMemo(() => ({ toast, dismiss }), [toast, dismiss]);

  return (
    <ToastContext.Provider value={api}>
      <ToastPrimitive.Provider swipeDirection="right" label={t("region")}>
        {children}
        {items.map((item) => (
          <ToastPrimitive.Root
            key={item.id}
            duration={item.duration ?? (item.actionLabel ? 8000 : 5000)}
            onOpenChange={(open) => {
              if (!open) dismiss(item.id);
            }}
            className="pointer-events-auto flex items-center gap-3 rounded-md border border-border-strong bg-surface py-1 pr-1 pl-4 text-text shadow-overlay animate-slide-up"
          >
            {item.tone === "danger" ? (
              <Icon icon={TriangleAlert} small className="shrink-0 text-danger" />
            ) : null}
            <div className="flex min-w-0 flex-1 flex-col py-2">
              <ToastPrimitive.Title className="text-sm font-semibold">
                {item.title}
              </ToastPrimitive.Title>
              {item.description ? (
                <ToastPrimitive.Description className="text-sm text-text-muted">
                  {item.description}
                </ToastPrimitive.Description>
              ) : null}
            </div>
            {item.actionLabel ? (
              <ToastPrimitive.Action altText={item.actionLabel} asChild>
                <button
                  type="button"
                  className="min-h-control shrink-0 rounded-sm px-2 text-sm font-semibold text-accent"
                  onClick={item.onAction}
                >
                  {item.actionLabel}
                </button>
              </ToastPrimitive.Action>
            ) : null}
            <ToastPrimitive.Close asChild>
              <button
                type="button"
                aria-label={t("dismiss")}
                className="inline-flex size-control shrink-0 items-center justify-center rounded-sm text-text-muted"
              >
                <Icon icon={X} small />
              </button>
            </ToastPrimitive.Close>
          </ToastPrimitive.Root>
        ))}
        <ToastPrimitive.Viewport className="fixed inset-x-0 bottom-toast z-60 m-0 flex list-none flex-col gap-2 px-3 md:right-4 md:bottom-4 md:left-auto md:w-96 md:px-0" />
      </ToastPrimitive.Provider>
    </ToastContext.Provider>
  );
}
