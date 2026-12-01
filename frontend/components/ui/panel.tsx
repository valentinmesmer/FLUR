// SPDX-License-Identifier: MIT
"use client";

import { ChevronDown, ChevronUp } from "lucide-react";
import { useTranslations } from "next-intl";
import { createContext, type ReactNode, useContext, useId, useState } from "react";
import { cn } from "./cn";
import { Icon } from "./icon";
import { IconButton } from "./icon-button";

const PanelContext = createContext(false);

/** True inside a `Panel`; states and tables use it to drop their own box. */
export function useInPanel(): boolean {
  return useContext(PanelContext);
}

const CollapseListenerContext = createContext<((collapsed: boolean) => void) | undefined>(
  undefined,
);

/**
 * Hosts that render panels they do not own (the dashboard grid around module widgets) listen to
 * their user-driven collapse toggles here; a `Panel`'s own `onCollapsedChange` takes precedence.
 */
export const PanelCollapseListener = CollapseListenerContext.Provider;

const HostTitleContext = createContext<string | undefined>(undefined);

/**
 * Hosts that show a module's name as the page title (the module page, the kiosk's open module)
 * pass it here. A `Panel` with exactly this title then leaves its heading out, so the name is
 * shown once; its action row stays.
 */
export const PanelHostTitle = HostTitleContext.Provider;

export interface PanelProps {
  title: string;
  /** Heading level of the title; pick the level that fits the page outline. */
  headingLevel?: 2 | 3;
  /** At most one primary action, shown in the header. */
  action?: ReactNode;
  collapsible?: boolean;
  defaultCollapsed?: boolean;
  /** Called with the new state after the user toggles the collapse button. */
  onCollapsedChange?: (collapsed: boolean) => void;
  /** `none` lets a `List` or `DataTable` run edge to edge. */
  padding?: "default" | "none";
  className?: string;
  children: ReactNode;
}

/** The widget container: header (title, optional action, collapse) and body. Never nested. */
export function Panel({
  title,
  headingLevel = 2,
  action,
  collapsible = false,
  defaultCollapsed = false,
  onCollapsedChange,
  padding = "default",
  className,
  children,
}: PanelProps) {
  const t = useTranslations("ui.panel");
  const nested = useContext(PanelContext);
  if (nested && process.env.NODE_ENV !== "production") {
    console.error("Panel must not be nested inside another Panel.");
  }
  const hostListener = useContext(CollapseListenerContext);
  const titledByHost = useContext(HostTitleContext) === title;
  // Nothing to show in the header: the host shows the title and there is no action or toggle.
  const headerless = titledByHost && !action && !collapsible;
  const [collapsed, setCollapsed] = useState(collapsible && defaultCollapsed);
  const toggle = () => {
    const next = !collapsed;
    setCollapsed(next);
    (onCollapsedChange ?? hostListener)?.(next);
  };
  const base = useId();
  const titleId = `${base}-title`;
  const bodyId = `${base}-body`;
  const Heading = headingLevel === 2 ? "h2" : "h3";

  return (
    <PanelContext.Provider value>
      <section
        aria-labelledby={titledByHost ? undefined : titleId}
        aria-label={titledByHost ? title : undefined}
        className={cn("rounded-md border border-border bg-surface", className)}
      >
        {headerless ? null : (
          <header className="flex min-h-control items-center justify-between gap-3 px-4 pt-3 pb-2">
            {titledByHost ? (
              <span />
            ) : (
              <Heading id={titleId} className="min-w-0 text-lg font-semibold text-text">
                {title}
              </Heading>
            )}
            <div className="flex shrink-0 items-center gap-2">
              {action}
              {collapsible ? (
                <IconButton
                  label={collapsed ? t("expand") : t("collapse")}
                  aria-expanded={!collapsed}
                  aria-controls={bodyId}
                  onClick={toggle}
                >
                  <Icon icon={collapsed ? ChevronDown : ChevronUp} />
                </IconButton>
              ) : null}
            </div>
          </header>
        )}
        <div
          id={bodyId}
          hidden={collapsed}
          className={cn(
            padding === "default" && "px-4 pt-2 pb-4",
            padding === "default" && headerless && "pt-4",
            padding === "none" && "pb-1",
          )}
        >
          {children}
        </div>
      </section>
    </PanelContext.Provider>
  );
}
