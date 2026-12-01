// SPDX-License-Identifier: MIT
import { signIn } from "@/lib/auth";
import { safeCallbackUrl } from "@/lib/session/redirect";

export const dynamic = "force-dynamic";

/** Entry to the IdP: no page of its own, the browser is sent straight to the OIDC authorize URL. */
export async function GET(request: Request): Promise<never> {
  const callbackUrl = new URL(request.url).searchParams.get("callbackUrl");
  return signIn("oidc", { redirectTo: safeCallbackUrl(callbackUrl) });
}
