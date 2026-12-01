// SPDX-License-Identifier: MIT
import { ModulePage } from "@/components/view/ModulePage";

export default async function ModuleInstancePage({
  params,
}: {
  params: Promise<{ instanceId: string }>;
}) {
  const { instanceId } = await params;
  return <ModulePage instanceId={instanceId} />;
}
