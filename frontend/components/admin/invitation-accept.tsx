// SPDX-License-Identifier: MIT
"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useTranslations } from "next-intl";
import { Button, ErrorState, PageHeader, SkeletonText } from "@/components/ui";
import { api, unwrap } from "@/lib/api/client";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { signOutAction } from "@/lib/session/actions";
import { forgetInvitationAction } from "@/lib/session/invite-actions";
import { ME_QUERY_KEY } from "@/lib/session/me";

/** The code of an invitation that belongs to another address. */
const MISMATCH = "invitation_email_mismatch";
/** The code of an account whose address the IdP reports as unverified. */
const UNVERIFIED = "invitation_email_unverified";
/** Errors that signing out and in again can fix, so the invitation is kept. */
const RETRY_AFTER_SIGN_IN = new Set([MISMATCH, UNVERIFIED]);

const errorCode = (error: unknown) => (error as { code?: string }).code ?? "";

/**
 * Asks the signed-in person to confirm, accepts the invitation and opens the flat. Nobody joins a
 * flat just by opening a link.
 */
export function InvitationAccept({ token }: { token: string }) {
  const t = useTranslations("invite");
  const message = useErrorMessage();
  const router = useRouter();
  const queryClient = useQueryClient();

  const accept = useMutation({
    mutationFn: async () =>
      unwrap(await api.POST("/api/v1/invitations/{token}/accept", { params: { path: { token } } })),
    onSuccess: async (result) => {
      await forgetInvitationAction();
      await queryClient.invalidateQueries({ queryKey: ME_QUERY_KEY });
      router.replace(`/t/${result.slug}`);
    },
    onError: async (error) => {
      // Kept for a wrong account: after signing out, the right one continues here.
      if (!RETRY_AFTER_SIGN_IN.has(errorCode(error))) await forgetInvitationAction();
    },
  });

  if (accept.isIdle) {
    return (
      <div className="flex flex-col gap-4">
        <PageHeader title={t("title")} description={t("confirm")} />
        <Button variant="primary" className="w-full md:w-auto" onClick={() => accept.mutate()}>
          {t("accept")}
        </Button>
      </div>
    );
  }

  if (!accept.isError) {
    return (
      <div className="flex flex-col gap-4" aria-busy="true">
        <PageHeader title={t("title")} description={t("accepting")} />
        <SkeletonText lines={2} />
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={t("title")} />
      <ErrorState message={message(accept.error)} onRetry={() => accept.mutate()} />
      {RETRY_AFTER_SIGN_IN.has(errorCode(accept.error)) ? (
        <form action={signOutAction} className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          <Button type="submit" variant="secondary">
            {t("signOut")}
          </Button>
        </form>
      ) : null}
    </div>
  );
}
