// SPDX-License-Identifier: MIT

/** Only same-site paths are valid redirect targets after login. */
export function safeCallbackUrl(value: string | string[] | undefined | null): string {
  const candidate = Array.isArray(value) ? value[0] : value;
  if (candidate?.startsWith("/") && !candidate.startsWith("//") && !candidate.includes("\\")) {
    return candidate;
  }
  return "/";
}

export function signInUrl(callbackUrl?: string): string {
  return callbackUrl ? `/sign-in?callbackUrl=${encodeURIComponent(callbackUrl)}` : "/sign-in";
}

/**
 * The IdP's end-session endpoint (RP-initiated logout). Clearing only FLUR's own cookie is not a
 * sign-out: the IdP session would sign the visitor in again at once.
 */
export function endSessionUrl(issuer: string, clientId: string, returnTo: string): string {
  const url = new URL("end-session/", issuer.endsWith("/") ? issuer : `${issuer}/`);
  url.searchParams.set("client_id", clientId);
  url.searchParams.set("post_logout_redirect_uri", returnTo);
  return url.toString();
}
