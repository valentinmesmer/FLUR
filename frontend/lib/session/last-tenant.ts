// SPDX-License-Identifier: MIT

/** Slug of the flat the user visited last; read by `/` to redirect. Not sensitive, not httpOnly. */
export const LAST_TENANT_COOKIE = "flur_last_tenant";

const SLUG = /^[a-z0-9][a-z0-9-]{0,62}$/;

/** Only well-formed slugs are used for redirects. */
export function parseLastTenant(value: string | undefined | null): string | null {
  return value && SLUG.test(value) ? value : null;
}

const ONE_YEAR_SECONDS = 365 * 24 * 60 * 60;

function writeCookie(value: string): void {
  // biome-ignore lint/suspicious/noDocumentCookie: the Cookie Store API is not available in every supported browser
  document.cookie = value;
}

export function rememberTenant(slug: string): void {
  writeCookie(
    `${LAST_TENANT_COOKIE}=${encodeURIComponent(slug)}; Path=/; Max-Age=${ONE_YEAR_SECONDS}; SameSite=Lax`,
  );
}

export function forgetTenant(): void {
  writeCookie(`${LAST_TENANT_COOKIE}=; Path=/; Max-Age=0; SameSite=Lax`);
}
