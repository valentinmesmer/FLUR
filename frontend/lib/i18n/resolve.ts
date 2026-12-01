// SPDX-License-Identifier: MIT

export interface LocaleSources {
  /** `app_user.locale` */
  userLocale?: string | null;
  /** tenant `locale` (kiosk uses only this) */
  tenantLocale?: string | null;
  /** raw `Accept-Language` header */
  acceptLanguage?: string | null;
  /** enabled locales; the first one is the final fallback */
  enabled: readonly string[];
}

/** Matches a candidate (`de`, `de-AT`, `DE_at`) against the enabled locales. */
export function matchLocale(candidate: string, enabled: readonly string[]): string | undefined {
  const normalized = candidate.trim().toLowerCase().replace(/_/g, "-");
  if (!normalized || normalized === "*") return undefined;
  const exact = enabled.find((locale) => locale.toLowerCase() === normalized);
  if (exact) return exact;
  const base = normalized.split("-")[0];
  return enabled.find((locale) => locale.toLowerCase() === base);
}

/** Parses `Accept-Language` into language tags ordered by quality (stable for ties). */
export function parseAcceptLanguage(header: string | null | undefined): string[] {
  if (!header) return [];
  return header
    .split(",")
    .map((part, index) => {
      const [tag = "", ...params] = part.trim().split(";");
      const q = params
        .map((param) => param.trim())
        .find((param) => param.startsWith("q="))
        ?.slice(2);
      const quality = q === undefined ? 1 : Number.parseFloat(q);
      return { tag: tag.trim(), quality: Number.isNaN(quality) ? 0 : quality, index };
    })
    .filter((entry) => entry.tag.length > 0 && entry.quality > 0)
    .sort((a, b) => b.quality - a.quality || a.index - b.index)
    .map((entry) => entry.tag);
}

/**
 * Locale resolution order: user locale -> tenant locale -> Accept-Language -> first enabled.
 * Sources naming a locale that is not enabled are skipped.
 */
export function resolveLocale(sources: LocaleSources): string {
  const { enabled } = sources;
  const fallback = enabled[0] ?? "de";
  for (const candidate of [sources.userLocale, sources.tenantLocale]) {
    if (candidate) {
      const match = matchLocale(candidate, enabled);
      if (match) return match;
    }
  }
  for (const tag of parseAcceptLanguage(sources.acceptLanguage)) {
    const match = matchLocale(tag, enabled);
    if (match) return match;
  }
  return fallback;
}
