// SPDX-License-Identifier: MIT
"use server";

import { headers } from "next/headers";
import { redirect } from "next/navigation";
import { idpConfig, signIn, signOut } from "@/lib/auth";
import { endSessionUrl, safeCallbackUrl } from "./redirect";

export async function signInAction(formData: FormData): Promise<void> {
  await signIn("oidc", { redirectTo: safeCallbackUrl(formData.get("callbackUrl")?.toString()) });
}

/** Ends FLUR's session and the IdP's, then returns to the app (which leads to the IdP login). */
export async function signOutAction(): Promise<void> {
  await signOut({ redirect: false });
  const requestHeaders = await headers();
  const host = requestHeaders.get("x-forwarded-host") ?? requestHeaders.get("host");
  const protocol = requestHeaders.get("x-forwarded-proto") ?? "http";
  const { issuer, clientId } = idpConfig();
  redirect(endSessionUrl(issuer, clientId, `${protocol}://${host}/`));
}
