// SPDX-License-Identifier: MIT
"use client";

import { ArrowUpRight, Check, ChevronRight, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { cn } from "./cn";
import { Icon } from "./icon";

/*
 * App navigation, one look everywhere (design-system.md › Navigation):
 * - `Sidebar` from 900 px: sections with small headings, rows with icon and label; the current
 *   row has a soft accent fill, an accent icon and semibold text (shape, colour and weight).
 * - `TabBar` below 900 px: the areas as equal tabs at the screen bottom, icon above label; the
 *   current tab is accent with a semibold label. No edges, no fills.
 * - `SectionStrip` below 900 px: the pages of the open area as a row of chips under the top bar,
 *   scrolling sideways; the current chip is filled with the accent.
 * - `NavGroups variant="inset"` for lists inside sheets and on index pages: grouped rows on a
 *   surface card with hairlines between them, a chevron for links, a check for the current entry.
 */

export interface NavLinkItem {
  href: string;
  label: string;
  icon?: LucideIcon;
  /** True for the entry of the current route (derive it from the pathname in the caller). */
  current?: boolean;
  /** Opens another site in a new tab. */
  external?: boolean;
}

export interface NavSection {
  /** Small heading above the rows; omit for an untitled group. */
  title?: string;
  items: readonly NavLinkItem[];
}

const sidebarRow =
  "flex h-control items-center gap-3 rounded-sm px-3 text-md text-text transition-fast hover:bg-surface current-page:bg-accent-soft current-page:font-semibold";

const insetRow =
  "flex min-h-control items-center gap-3 px-4 py-2 text-md text-text transition-fast hover:bg-bg current-page:font-semibold";

function NavRow({
  item,
  variant,
  onNavigate,
}: {
  item: NavLinkItem;
  variant: "sidebar" | "inset";
  onNavigate?: () => void;
}) {
  const className = variant === "sidebar" ? sidebarRow : insetRow;
  const content = (
    <>
      {item.icon ? (
        <Icon
          icon={item.icon}
          className={cn("shrink-0", item.current ? "text-accent" : "text-text-muted")}
        />
      ) : null}
      <span className="min-w-0 flex-1 truncate">{item.label}</span>
      {variant === "inset" ? (
        <Icon
          icon={item.external ? ArrowUpRight : item.current ? Check : ChevronRight}
          className={cn("shrink-0", item.current ? "text-accent" : "text-text-muted")}
        />
      ) : null}
    </>
  );
  if (item.external) {
    return (
      <a
        href={item.href}
        target="_blank"
        rel="noopener noreferrer"
        className={className}
        onClick={onNavigate}
      >
        {content}
      </a>
    );
  }
  return (
    <Link
      href={item.href}
      aria-current={item.current ? "page" : undefined}
      className={className}
      onClick={onNavigate}
    >
      {content}
    </Link>
  );
}

export interface NavGroupsProps {
  sections: readonly NavSection[];
  /** `sidebar`: rows on the page background; `inset`: grouped rows on a surface card. */
  variant?: "sidebar" | "inset";
  /** Called after a row is chosen (closes the sheet the list sits in). */
  onNavigate?: () => void;
  className?: string;
}

/** Sections of navigation rows; the shared body of the sidebar, the "more" sheet and index pages. */
export function NavGroups({ sections, variant = "inset", onNavigate, className }: NavGroupsProps) {
  const inset = variant === "inset";
  return (
    <div className={cn("flex flex-col", inset ? "gap-6" : "gap-5", className)}>
      {sections
        .filter((section) => section.items.length > 0)
        .map((section, index) => (
          <section
            key={section.title ?? `section-${index}`}
            aria-label={section.title}
            className="flex flex-col gap-1"
          >
            {section.title ? (
              <h2
                className={cn(
                  "font-semibold text-text-muted",
                  inset ? "px-4 text-sm" : "px-3 text-xs",
                )}
              >
                {section.title}
              </h2>
            ) : null}
            <ul
              className={cn(
                "flex flex-col",
                inset &&
                  "divide-y divide-border overflow-hidden rounded-md border border-border bg-surface",
                !inset && "gap-0.5",
              )}
            >
              {section.items.map((item) => (
                <li key={item.href}>
                  <NavRow item={item} variant={variant} onNavigate={onNavigate} />
                </li>
              ))}
            </ul>
          </section>
        ))}
    </div>
  );
}

export interface SidebarProps {
  /** Accessible name of the navigation landmark. */
  label: string;
  /** Top slot: the flat switcher in a flat, the wordmark elsewhere. */
  header: ReactNode;
  sections: readonly NavSection[];
  /** Bottom slot: the account. */
  footer?: ReactNode;
}

/** The navigation from 900 px: a column on the page background with a hairline to the content. */
export function Sidebar({ label, header, sections, footer }: SidebarProps) {
  return (
    <aside className="sticky top-0 hidden h-dvh w-64 shrink-0 flex-col gap-6 border-r border-border bg-bg px-3 py-4 md:flex">
      <div className="px-3">{header}</div>
      <nav aria-label={label} className="min-h-0 flex-1 overflow-y-auto">
        <NavGroups sections={sections} variant="sidebar" />
      </nav>
      {footer ? <div className="border-t border-border pt-3">{footer}</div> : null}
    </aside>
  );
}

/**
 * The entry shown as current: the tapped one at once, and it stays until the route reaches it, so
 * quick taps never flash back to an entry passed on the way. A route that moves anywhere else
 * (redirect, other link) or browser back/forward drops the tapped entry. Call `tap` from
 * `onNavigate`, which modified clicks (new tab) do not fire.
 */
function useShownCurrent(items: readonly NavLinkItem[]) {
  const routeHref = items.find((item) => item.current)?.href;
  const [state, setState] = useState<{ route?: string; taps: readonly string[] }>({
    route: routeHref,
    taps: [],
  });
  // Adjusted during render, so no frame shows an outdated entry.
  if (state.route !== routeHref) {
    const at = routeHref ? state.taps.lastIndexOf(routeHref) : -1;
    setState({ route: routeHref, taps: at < 0 ? [] : state.taps.slice(at + 1) });
  }
  useEffect(() => {
    const drop = () => setState((previous) => ({ ...previous, taps: [] }));
    window.addEventListener("popstate", drop);
    return () => window.removeEventListener("popstate", drop);
  }, []);
  const tap = (href: string) =>
    setState((previous) => ({ ...previous, taps: [...previous.taps, href] }));
  return { shownHref: state.taps.at(-1) ?? routeHref, tap };
}

/** Look of one tab of the `TabBar`; use it for a `trailing` button (the "more" sheet trigger). */
export function tabClass(current = false): string {
  return cn(
    "flex h-14 w-full min-w-0 flex-col items-center justify-center gap-0.5 px-1 text-xs leading-tight transition-fast",
    current ? "font-semibold text-accent" : "text-text-muted hover:text-text",
  );
}

export interface TabBarProps {
  /** Accessible name of the navigation landmark. */
  label: string;
  items: readonly NavLinkItem[];
  /** An extra tab after the links (the "more" button, styled with `tabClass`). */
  trailing?: ReactNode;
}

/** The navigation below 900 px: equal tabs fixed to the screen bottom, in thumb reach. */
export function TabBar({ label, items, trailing }: TabBarProps) {
  const { shownHref, tap } = useShownCurrent(items);
  return (
    <nav
      aria-label={label}
      className="fixed inset-x-0 bottom-0 z-40 border-t border-border bg-surface pb-safe md:hidden"
    >
      <ul className="flex">
        {items.map((item) => (
          <li key={item.href} className="min-w-0 flex-1">
            <Link
              href={item.href}
              aria-current={item.href === shownHref ? "page" : undefined}
              className={tabClass(item.href === shownHref)}
              onNavigate={() => tap(item.href)}
            >
              {item.icon ? <Icon icon={item.icon} /> : null}
              <span className="max-w-full truncate">{item.label}</span>
            </Link>
          </li>
        ))}
        {trailing ? <li className="min-w-0 flex-1">{trailing}</li> : null}
      </ul>
    </nav>
  );
}

/** Look of one chip of the `SectionStrip` (current: `aria-current="page"`). */
export const stripChipClass =
  "flex h-control items-center gap-2 rounded-sm border border-border bg-surface px-3 text-sm whitespace-nowrap text-text-muted transition-fast hover:text-text current-page:border-accent current-page:bg-accent current-page:text-accent-contrast";

export interface SectionStripProps {
  /** Accessible name of the navigation landmark. */
  label: string;
  items: readonly NavLinkItem[];
}

/** Room kept between a revealed chip and the edge of the strip (its `px-4`). */
const STRIP_EDGE = 16;

/**
 * Scrolls the strip as little as needed to show the current chip; a chip that is fully visible
 * stays where it is. Only the strip scrolls, never the page.
 */
function revealCurrent(list: HTMLElement, chip: Element, behavior: ScrollBehavior) {
  const view = list.getBoundingClientRect();
  const box = chip.getBoundingClientRect();
  const before = box.left - view.left;
  const after = box.right - view.right;
  if (before >= 0 && after <= 0) return;
  // A chip wider than the strip is aligned at its start.
  const delta =
    before < 0 ? before - STRIP_EDGE : Math.min(after + STRIP_EDGE, before - STRIP_EDGE);
  list.scrollTo?.({ left: list.scrollLeft + delta, behavior });
}

/**
 * The pages of the open area below the top bar on the phone: chips in one row that scrolls
 * sideways; the current chip is filled with the accent and kept in view.
 */
export function SectionStrip({ label, items }: SectionStripProps) {
  const listRef = useRef<HTMLUListElement>(null);
  /** False until the strip on screen has its position: the first one is set without animation. */
  const positioned = useRef(false);
  const { shownHref: currentHref, tap } = useShownCurrent(items);
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) {
      positioned.current = false;
      return;
    }
    const chip = currentHref
      ? Array.from(list.querySelectorAll("a")).find(
          (a) => a.getAttribute("aria-current") === "page",
        )
      : undefined;
    if (!chip) return;
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    revealCurrent(list, chip, positioned.current && !still ? "smooth" : "instant");
    positioned.current = true;
  }, [currentHref]);
  if (items.length === 0) return null;
  return (
    <nav
      aria-label={label}
      data-section-strip
      className="sticky top-14 z-20 border-b border-border bg-bg md:hidden"
    >
      <ul
        ref={listRef}
        className="flex gap-2 overflow-x-auto overscroll-x-contain px-4 py-2 no-scrollbar"
      >
        {items.map((item) => (
          <li key={item.href} className="shrink-0">
            <Link
              href={item.href}
              aria-current={item.href === currentHref ? "page" : undefined}
              className={stripChipClass}
              onNavigate={() => tap(item.href)}
            >
              {item.icon ? <Icon icon={item.icon} small /> : null}
              <span className="whitespace-nowrap">{item.label}</span>
            </Link>
          </li>
        ))}
      </ul>
    </nav>
  );
}
