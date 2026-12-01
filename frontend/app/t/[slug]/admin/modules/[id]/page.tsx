// SPDX-License-Identifier: MIT
import { InstanceEditor } from "@/components/config-editor/InstanceEditor";

export default async function ModuleInstancePage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <InstanceEditor instanceId={id} />;
}
