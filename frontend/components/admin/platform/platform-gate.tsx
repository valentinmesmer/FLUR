// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { EmptyState } from "@/components/ui";
import { useMe } from "@/lib/session/me";

/**
 * Platform pages: content for global admins only (the sections are in the shell navigation). The
 * API enforces the same rule.
 */
export function PlatformGate({ children }: { children: ReactNode }) {
  const t = useTranslations("platform.layout");
  const { data: me } = useMe();
  if (!me) return null;
  if (!me.global_admin) return <EmptyState message={t("forbidden")} />;
  return <div className="min-w-0">{children}</div>;
}
