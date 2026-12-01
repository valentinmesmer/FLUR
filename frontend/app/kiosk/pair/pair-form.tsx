// SPDX-License-Identifier: MIT
"use client";

import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";
import { type FormEvent, useState } from "react";
import { Button, ErrorState, FormField } from "@/components/ui";
import { toApiError } from "@/lib/api/errors";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { isCodeComplete, KIOSK_HOME_PATH, normalizeCode } from "@/lib/kiosk/pairing";
import { CodeBoxes } from "./code-boxes";

/** Posts the code to the pairing route handler, which sets the `flur_kiosk` cookie. */
export function PairForm() {
  const t = useTranslations("kiosk.pair");
  const errorMessage = useErrorMessage();
  const router = useRouter();
  const [code, setCode] = useState("");
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (busy || !isCodeComplete(code)) return;
    setBusy(true);
    setError(null);
    try {
      const response = await fetch("/kiosk/pair/submit", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ code: normalizeCode(code) }),
        credentials: "same-origin",
      });
      if (!response.ok) {
        throw toApiError(response.status, await response.json().catch(() => null));
      }
      router.replace(KIOSK_HOME_PATH);
    } catch (caught) {
      setError(caught);
      setBusy(false);
    }
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-6" noValidate>
      <FormField label={t("codeLabel")} help={t("codeHelp")} layout="group">
        <CodeBoxes value={code} onChange={setCode} />
      </FormField>
      {error ? <ErrorState message={errorMessage(error)} /> : null}
      <Button
        type="submit"
        variant="primary"
        size="lg"
        className="w-full"
        disabled={busy || !isCodeComplete(code)}
      >
        {t("submit")}
      </Button>
    </form>
  );
}
