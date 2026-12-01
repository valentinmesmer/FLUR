// SPDX-License-Identifier: MIT
import { KioskShell } from "@/components/kiosk/KioskShell";
import { requireKiosk } from "@/lib/kiosk/session";
import { KioskView } from "./view/KioskView";

export const dynamic = "force-dynamic";

/** `/kiosk`: the tenant view, full screen. An unpaired device is sent to `/kiosk/pair` (K4). */
export default async function KioskPage() {
  const kiosk = await requireKiosk();
  return (
    <KioskShell tenantId={kiosk.tenantId} tenantName={kiosk.tenantName}>
      <KioskView tenantId={kiosk.tenantId} />
    </KioskShell>
  );
}
