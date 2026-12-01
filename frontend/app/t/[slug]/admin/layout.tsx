// SPDX-License-Identifier: MIT
import type { ReactNode } from "react";
import { TenantAdminLayout } from "@/components/admin/tenant-admin-layout";

export default async function TenantAdminRootLayout({
  children,
  params,
}: {
  children: ReactNode;
  params: Promise<{ slug: string }>;
}) {
  const { slug } = await params;
  return <TenantAdminLayout slug={slug}>{children}</TenantAdminLayout>;
}
