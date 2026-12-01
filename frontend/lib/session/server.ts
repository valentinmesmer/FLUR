// SPDX-License-Identifier: MIT
import { redirect } from "next/navigation";
import { auth } from "@/lib/auth";
import { signInUrl } from "./redirect";

/** Session without tokens (the browser-safe shape); `null` when signed out or broken. */
export async function getSession() {
  const session = await auth();
  return session && !session.error ? session : null;
}

/** For server components: sends signed-out users to the IdP, back to `callbackUrl`. */
export async function requireSession(callbackUrl: string) {
  const session = await getSession();
  if (!session) redirect(signInUrl(callbackUrl));
  return session;
}
