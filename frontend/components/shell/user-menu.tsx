// SPDX-License-Identifier: MIT
"use client";

import { Building2, Code, FileText, Scale, ShieldCheck } from "lucide-react";
import { useTranslations } from "next-intl";
import { useState } from "react";
import { Button, cn, Initials, NavGroups, Sheet } from "@/components/ui";
import type { LegalLinks } from "@/lib/legal";
import { SOURCE_CODE_URL } from "@/lib/project";
import { signOutAction } from "@/lib/session/actions";
import type { Me } from "@/lib/session/me";

/**
 * The account sheet: who is signed in, the flat list, the source code, the operator's imprint and
 * privacy notice (when configured) and sign out. `compact` is the initials in the phone top bar,
 * `row` the account row at the bottom of the sidebar.
 */
export function UserMenu({
  user,
  globalAdmin = false,
  legal,
  variant = "compact",
}: {
  user: Me["user"];
  /** Platform admin: the sheet also links the platform. */
  globalAdmin?: boolean;
  /** The operator's legal pages; each is listed only when configured. */
  legal: LegalLinks;
  variant?: "compact" | "row";
}) {
  const t = useTranslations("shell.userMenu");
  const tLegal = useTranslations("common.legal");
  const [open, setOpen] = useState(false);
  const name = user.display_name ?? user.email ?? t("anonymous");
  const row = variant === "row";
  return (
    <Sheet
      open={open}
      onOpenChange={setOpen}
      title={t("title")}
      trigger={
        <button
          type="button"
          aria-label={t("open", { name })}
          className={cn(
            "flex min-w-0 items-center gap-3 rounded-sm transition-fast hover:bg-surface",
            row ? "h-control w-full px-3 text-left" : "size-control justify-center",
          )}
        >
          <Initials name={name} size="sm" decorative />
          {row ? <span className="min-w-0 flex-1 truncate text-md text-text">{name}</span> : null}
        </button>
      }
      footer={
        <form action={signOutAction} className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          <Button type="submit" variant="secondary">
            {t("signOut")}
          </Button>
        </form>
      }
    >
      <div className="flex flex-col gap-6">
        <div className="flex items-center gap-3">
          <Initials name={name} decorative />
          <div className="min-w-0">
            <p className="truncate text-md font-semibold text-text">{name}</p>
            {user.email && user.email !== name ? (
              <p className="truncate text-sm text-text-muted">{user.email}</p>
            ) : null}
          </div>
        </div>
        <NavGroups
          onNavigate={() => setOpen(false)}
          sections={[
            {
              items: [
                { href: "/me", label: t("account"), icon: Building2 },
                ...(globalAdmin
                  ? [{ href: "/admin/tenants", label: t("platform"), icon: ShieldCheck }]
                  : []),
                { href: SOURCE_CODE_URL, label: t("sourceCode"), icon: Code, external: true },
                ...(legal.imprint
                  ? [{ href: legal.imprint, label: tLegal("imprint"), icon: Scale, external: true }]
                  : []),
                ...(legal.privacy
                  ? [
                      {
                        href: legal.privacy,
                        label: tLegal("privacy"),
                        icon: FileText,
                        external: true,
                      },
                    ]
                  : []),
              ],
            },
          ]}
        />
      </div>
    </Sheet>
  );
}
