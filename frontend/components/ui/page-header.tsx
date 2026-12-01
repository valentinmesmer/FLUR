// SPDX-License-Identifier: MIT
import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { buttonVariants } from "./button";
import { cn } from "./cn";
import { Icon } from "./icon";

export interface PageHeaderProps {
  /** Page title, rendered as the page's `h1`. */
  title: string;
  description?: string;
  /** Up to two buttons; one primary at most. */
  actions?: ReactNode;
  /** Link to the parent screen, shown above the title (sub-pages: module, admin section). */
  back?: { href: string; label: string };
  className?: string;
}

/** Ghost link with an arrow to the parent screen; `PageHeader` renders it for `back`. */
export function BackLink({ href, label }: { href: string; label: string }) {
  return (
    <Link href={href} className={cn(buttonVariants({ variant: "ghost" }), "-ml-4 self-start")}>
      <Icon icon={ArrowLeft} />
      {label}
    </Link>
  );
}

export function PageHeader({ title, description, actions, back, className }: PageHeaderProps) {
  return (
    <header className={cn("flex flex-col gap-2", className)}>
      {back ? <BackLink href={back.href} label={back.label} /> : null}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex min-w-0 flex-col gap-1">
          <h1 className="text-xl font-semibold text-text">{title}</h1>
          {description ? <p className="text-md text-text-muted">{description}</p> : null}
        </div>
        {actions ? <div className="flex flex-wrap items-center gap-2">{actions}</div> : null}
      </div>
    </header>
  );
}
