// SPDX-License-Identifier: MIT
import type { ReactNode } from "react";
import { PlatformGate } from "@/components/admin/platform/platform-gate";
import { AppShell } from "@/components/shell/app-shell";
import { QueryProvider } from "@/components/shell/query-provider";
import { legalLinks } from "@/lib/legal";
import { requireSession } from "@/lib/session/server";

/** Platform administration (`/admin/*`): global admins only. */
export default async function PlatformLayout({ children }: { children: ReactNode }) {
  await requireSession("/admin/module-types");
  return (
    <QueryProvider>
      <AppShell legal={legalLinks()}>
        <PlatformGate>{children}</PlatformGate>
      </AppShell>
    </QueryProvider>
  );
}
