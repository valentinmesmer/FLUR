// SPDX-License-Identifier: MIT
import type { ReactNode } from "react";
import { AppShell } from "@/components/shell/app-shell";
import { QueryProvider } from "@/components/shell/query-provider";
import { legalLinks } from "@/lib/legal";
import { requireSession } from "@/lib/session/server";

export default async function MeLayout({ children }: { children: ReactNode }) {
  await requireSession("/me");
  return (
    <QueryProvider>
      <AppShell legal={legalLinks()}>{children}</AppShell>
    </QueryProvider>
  );
}
