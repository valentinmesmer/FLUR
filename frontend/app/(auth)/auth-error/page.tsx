// SPDX-License-Identifier: MIT

import { redirect } from "next/navigation";
import { getTranslations } from "next-intl/server";
import { buttonVariants, ErrorState, PageHeader, Wordmark } from "@/components/ui";
import { getSession } from "@/lib/session/server";

/**
 * Where Auth.js sends a failed sign-in; the only auth page, so a failure cannot loop to the IdP.
 *
 * Sign-up with e-mail verification leaves two tabs that both continue to the callback; the second
 * one fails because the first already used the sign-in state. When a session exists the sign-in
 * did work, so the visitor goes on into the app instead of seeing an error.
 */
export default async function AuthErrorPage({
  searchParams,
}: {
  searchParams: Promise<{ error?: string }>;
}) {
  const { error } = await searchParams;
  if (await getSession()) redirect("/");
  const t = await getTranslations("auth.error");
  return (
    <main className="mx-auto flex min-h-dvh w-full max-w-detail flex-col gap-6 px-4 py-12 md:px-6">
      <Wordmark className="text-lg" />
      <PageHeader title={t("title")} />
      <ErrorState message={t(error === "AccessDenied" ? "accessDenied" : "failed")} />
      <a href="/sign-in" className={buttonVariants({ variant: "primary" })}>
        {t("retry")}
      </a>
    </main>
  );
}
