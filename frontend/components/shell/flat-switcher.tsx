// SPDX-License-Identifier: MIT
"use client";

import { Building2, ChevronsUpDown } from "lucide-react";
import { useTranslations } from "next-intl";
import { useState } from "react";
import { cn, Icon, NavGroups, Sheet } from "@/components/ui";
import type { Me } from "@/lib/session/me";

/**
 * The open flat's name: at the top of the sidebar and in the phone top bar. With several flats it
 * opens a sheet to switch (the current one carries a check); with one it is plain text.
 */
export function FlatSwitcher({
  current,
  memberships,
  className,
}: {
  current: Me["memberships"][number];
  memberships: Me["memberships"];
  className?: string;
}) {
  const t = useTranslations("shell.flatSwitcher");
  const [open, setOpen] = useState(false);
  const name = <span className="min-w-0 flex-1 truncate text-left">{current.name}</span>;
  const look = cn("flex min-w-0 items-center gap-2 text-md font-semibold text-text", className);
  if (memberships.length < 2) {
    return <p className={look}>{name}</p>;
  }
  return (
    <Sheet
      open={open}
      onOpenChange={setOpen}
      title={t("title")}
      trigger={
        <button
          type="button"
          aria-label={t("open", { name: current.name })}
          className={cn(look, "h-control rounded-sm px-2 -mx-2 transition-fast hover:bg-surface")}
        >
          {name}
          <Icon icon={ChevronsUpDown} className="shrink-0 text-text-muted" />
        </button>
      }
    >
      <NavGroups
        onNavigate={() => setOpen(false)}
        sections={[
          {
            items: memberships.map((membership) => ({
              href: `/t/${membership.slug}`,
              label: membership.name,
              icon: Building2,
              current: membership.slug === current.slug,
            })),
          },
        ]}
      />
    </Sheet>
  );
}
