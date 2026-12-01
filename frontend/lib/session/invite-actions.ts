// SPDX-License-Identifier: MIT
"use server";

import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import { apiBaseUrl } from "@/lib/kiosk/session";
import { INVITE_COOKIE, INVITE_COOKIE_SECONDS, isInviteToken } from "./invite";

/** Sends the invited person to the IdP's registration link and remembers the invitation. */
export async function registerAction(formData: FormData): Promise<void> {
  const token = formData.get("token")?.toString();
  if (!isInviteToken(token)) redirect("/");
  const response = await fetch(`${apiBaseUrl()}/api/v1/invitations/${token}/registration`, {
    method: "POST",
    cache: "no-store",
  }).catch(() => null);
  const body: unknown = await response?.json().catch(() => null);
  const { url, code } = (body ?? {}) as { url?: string; code?: string };
  if (!response?.ok || !url) {
    redirect(`/invite/${token}?error=${encodeURIComponent(code ?? "bad_gateway")}`);
  }
  (await cookies()).set(INVITE_COOKIE, token, {
    httpOnly: true,
    sameSite: "lax",
    secure: process.env.PUBLIC_URL?.startsWith("https://") ?? false,
    path: "/",
    maxAge: INVITE_COOKIE_SECONDS,
  });
  redirect(url);
}

/** Forgets the invitation once it is dealt with. */
export async function forgetInvitationAction(): Promise<void> {
  (await cookies()).delete(INVITE_COOKIE);
}
