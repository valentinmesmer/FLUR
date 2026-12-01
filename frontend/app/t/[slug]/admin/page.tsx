// SPDX-License-Identifier: MIT
import { redirect } from "next/navigation";

export default async function TenantAdminIndex({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  redirect(`/t/${slug}/admin/general`);
}
