// SPDX-License-Identifier: MIT
import { ChevronRight } from "lucide-react";
import Link from "next/link";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";
import { Icon } from "./icon";

/** Plain list of rows; rows are separated by 1 px borders. */
export function List({ className, ...props }: ComponentProps<"ul">) {
  return (
    // biome-ignore lint/a11y/noRedundantRoles: restores list semantics where list-style is removed
    <ul role="list" className={cn("flex flex-col divide-y divide-border", className)} {...props} />
  );
}

export interface ListRowProps {
  /** Checkbox, avatar or icon. */
  leading?: ReactNode;
  /** Primary text. */
  children: ReactNode;
  /** Second line of muted text. */
  secondary?: ReactNode;
  /** Time, count or badge. */
  trailing?: ReactNode;
  /**
   * Highlights the row as "yours" or selected: soft accent background plus a thick left edge, so
   * the state does not rely on colour alone.
   */
  selected?: boolean;
  /** Makes the whole row a button. Do not put other interactive elements in an interactive row. */
  onSelect?: () => void;
  /** Makes the whole row a link with a trailing chevron. Wins over `onSelect`. */
  href?: string;
  className?: string;
}

export function ListRow({
  leading,
  children,
  secondary,
  trailing,
  selected = false,
  onSelect,
  href,
  className,
}: ListRowProps) {
  const content = (
    <>
      {leading ? <span className="flex shrink-0 items-center">{leading}</span> : null}
      <span className="flex min-w-0 flex-1 flex-col text-left">
        <span className="text-md text-text">{children}</span>
        {secondary ? <span className="text-sm text-text-muted">{secondary}</span> : null}
      </span>
      {trailing ? (
        <span className="flex shrink-0 items-center gap-2 text-sm tabular-nums text-text-muted">
          {trailing}
        </span>
      ) : null}
      {href ? <Icon icon={ChevronRight} className="text-text-muted" /> : null}
    </>
  );
  const rowClass = cn(
    "flex min-h-control w-full items-center gap-3 border-l-4 px-4 py-2",
    selected ? "border-l-accent bg-accent-soft" : "border-l-transparent",
    className,
  );
  return (
    <li data-selected={selected || undefined} className="list-none">
      {href ? (
        <Link
          href={href}
          aria-current={selected || undefined}
          className={cn(rowClass, "transition-fast hover:bg-surface-sunken")}
        >
          {content}
        </Link>
      ) : onSelect ? (
        <button
          type="button"
          onClick={onSelect}
          aria-current={selected || undefined}
          className={cn(rowClass, "transition-fast hover:bg-surface-sunken")}
        >
          {content}
        </button>
      ) : (
        <div className={rowClass}>{content}</div>
      )}
    </li>
  );
}
