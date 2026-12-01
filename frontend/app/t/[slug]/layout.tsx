// SPDX-License-Identifier: MIT
import type { ReactNode } from "react";
import { AppShell } from "@/components/shell/app-shell";
import { QueryProvider } from "@/components/shell/query-provider";
import { requireSession } from "@/lib/session/server";

export default async function TenantLayout({
  children,
  params,
}: {
  children: ReactNode;
  params: Promise<{ slug: string }>;
}) {
  const { slug } = await params;
  await requireSession(`/t/${slug}`);
  return (
    <QueryProvider>
      <AppShell tenantSlug={slug}>{children}</AppShell>
    </QueryProvider>
  );
}
