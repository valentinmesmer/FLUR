// SPDX-License-Identifier: MIT
import { redirect } from "next/navigation";
import { getTranslations } from "next-intl/server";
import { LegalFooter } from "@/components/shell/legal-footer";
import { PageHeader, Wordmark } from "@/components/ui";
import { KIOSK_HOME_PATH } from "@/lib/kiosk/pairing";
import { getKioskStatus } from "@/lib/kiosk/session";
import { legalLinks } from "@/lib/legal";
import { PairForm } from "./pair-form";

export const dynamic = "force-dynamic";

export default async function KioskPairPage() {
  // A tablet that is still paired has nothing to do here; a revoked or unknown one stays.
  if ((await getKioskStatus()).kind === "paired") redirect(KIOSK_HOME_PATH);
  const t = await getTranslations("kiosk.pair");

  return (
    <main className="mx-auto flex min-h-dvh w-full max-w-detail flex-col gap-8 px-4 py-6 md:justify-center md:px-6">
      <Wordmark className="text-lg" />
      <div className="flex flex-col gap-2">
        <PageHeader title={t("title")} description={t("description")} />
      </div>
      <PairForm />
      <p className="text-sm text-text-muted">{t("after")}</p>
      <LegalFooter links={legalLinks()} />
    </main>
  );
}
