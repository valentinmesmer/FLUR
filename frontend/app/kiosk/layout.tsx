// SPDX-License-Identifier: MIT
import type { ReactNode } from "react";
import { KioskQueryProvider } from "@/components/kiosk/query";

/** Kiosk routes (`/kiosk`, `/kiosk/pair`): their own query client, which reacts to 401 with pairing. */
export default function KioskLayout({ children }: { children: ReactNode }) {
  return <KioskQueryProvider>{children}</KioskQueryProvider>;
}
