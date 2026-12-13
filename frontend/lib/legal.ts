// SPDX-License-Identifier: MIT

/** The operator's legal pages. Each link is shown only when its URL is configured. */
export interface LegalLinks {
  imprint?: string;
  privacy?: string;
}

/** An absolute `http(s)` URL, trimmed; anything else (unset, empty, relative, other scheme) is no link. */
export function parseLegalUrl(value: string | undefined): string | undefined {
  const trimmed = value?.trim();
  if (!trimmed) return undefined;
  try {
    const url = new URL(trimmed);
    return url.protocol === "https:" || url.protocol === "http:" ? trimmed : undefined;
  } catch {
    return undefined;
  }
}

/** Server-only: reads `FLUR_IMPRINT_URL` and `FLUR_PRIVACY_URL` at request time. */
export function legalLinks(): LegalLinks {
  return {
    imprint: parseLegalUrl(process.env.FLUR_IMPRINT_URL),
    privacy: parseLegalUrl(process.env.FLUR_PRIVACY_URL),
  };
}
