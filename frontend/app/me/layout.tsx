// SPDX-License-Identifier: MIT
import type { ReactNode } from "react";
import { AppShell } from "@/components/shell/app-shell";
import { QueryProvider } from "@/components/shell/query-provider";
import { requireSession } from "@/lib/session/server";

export default async function MeLayout({ children }: { children: ReactNode }) {
  await requireSession("/me");
  return (
    <QueryProvider>
      <AppShell>{children}</AppShell>
    </QueryProvider>
  );
}
