// SPDX-License-Identifier: MIT
"use client";

import { CloudOff } from "lucide-react";
import { useFormatter, useNow, useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { cn, Icon } from "@/components/ui";
import { dateLine } from "@/components/view/date-line";
import { useTenantInfo } from "@/components/view/queries";
import { useRealtime } from "@/lib/realtime";
import { sendToPairing } from "./query";
import { useConnection } from "./use-connection";
import { useDailyReload } from "./use-daily-reload";
import { useWakeLock } from "./use-wake-lock";

export interface KioskShellProps {
  tenantId: string;
  tenantName: string;
  children: ReactNode;
  className?: string;
}

/**
 * The kiosk frame (K6, design system "Kiosk"): full screen in the normal type scale, only the widgets
 * under one small line with weekday, date and time (no navigation, no wordmark, no flat name; the flat
 * name labels the page for screen readers), a connection notice only while offline, wake lock, the daily reload and the event stream. A revoked
 * device goes to the pairing page.
 */
export function KioskShell({ tenantId, tenantName, children, className }: KioskShellProps) {
  const t = useTranslations("kiosk.shell");
  const info = useTenantInfo(tenantId);
  const format = useFormatter();
  const now = useNow({ updateInterval: 1000 });
  const timeZone = info.data?.timezone;
  const stream = useRealtime(tenantId, { onSessionRevoked: sendToPairing });
  const connection = useConnection(stream);

  useWakeLock();
  useDailyReload(info.data?.timezone);

  return (
    <div
      data-connection={connection}
      className={cn("flex min-h-screen flex-col gap-6 bg-bg p-6 text-text", className)}
    >
      <header className="flex items-center justify-between gap-4 text-md">
        <p className="font-semibold text-lg text-text">{dateLine(format, now, timeZone)}</p>
        <p role="status" className="flex items-center gap-2 text-warning empty:hidden">
          {connection === "offline" ? (
            <>
              <Icon icon={CloudOff} />
              <span>{t("offline")}</span>
            </>
          ) : null}
        </p>
      </header>
      <main
        aria-label={tenantName}
        className="mx-auto flex w-full min-w-0 max-w-content flex-1 flex-col"
      >
        {children}
      </main>
    </div>
  );
}
