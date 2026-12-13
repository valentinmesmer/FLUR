// SPDX-License-Identifier: MIT
import { getTranslations } from "next-intl/server";
import { InvitationAccept } from "@/components/admin/invitation-accept";
import { LegalFooter } from "@/components/shell/legal-footer";
import { QueryProvider } from "@/components/shell/query-provider";
import { Button, PageHeader, Wordmark } from "@/components/ui";
import { legalLinks } from "@/lib/legal";
import { signInAction } from "@/lib/session/actions";
import { registerAction } from "@/lib/session/invite-actions";
import { getSession } from "@/lib/session/server";

/** Signed out: create an account or sign in. Signed in: confirm to accept the invitation. */
export default async function InvitePage({
  params,
  searchParams,
}: {
  params: Promise<{ token: string }>;
  searchParams: Promise<{ error?: string }>;
}) {
  const { token } = await params;
  const signedIn = Boolean(await getSession());
  if (!signedIn) {
    const t = await getTranslations("invite");
    const errors = await getTranslations("errors");
    const { error } = await searchParams;
    return (
      <main className="mx-auto flex min-h-dvh w-full max-w-detail flex-col gap-6 px-4 py-12 md:px-6">
        <Wordmark className="text-lg" />
        <PageHeader title={t("title")} description={t("signedOut.description")} />
        {error ? (
          <p role="alert" className="text-sm font-semibold text-danger">
            {errors(errors.has(error) ? error : "unknown")}
          </p>
        ) : null}
        <form action={registerAction} className="flex flex-col">
          <input type="hidden" name="token" value={token} />
          <Button type="submit" variant="primary" className="w-full md:w-auto">
            {t("signedOut.register")}
          </Button>
        </form>
        <form action={signInAction} className="flex flex-col">
          <input type="hidden" name="callbackUrl" value={`/invite/${token}`} />
          <Button type="submit" variant="secondary" className="w-full md:w-auto">
            {t("signedOut.signIn")}
          </Button>
        </form>
        <LegalFooter links={legalLinks()} />
      </main>
    );
  }
  return (
    <QueryProvider>
      <main className="mx-auto flex w-full max-w-detail flex-col gap-6 px-4 py-6 md:px-6">
        <InvitationAccept token={token} />
        <LegalFooter links={legalLinks()} />
      </main>
    </QueryProvider>
  );
}
