// SPDX-License-Identifier: MIT
import { getTranslations } from "next-intl/server";
import { buttonVariants } from "@/components/ui";
import type { LegalLinks } from "@/lib/legal";

/**
 * Imprint and privacy links for pages outside the app shell (kiosk pairing, invitation). Renders
 * nothing when the operator configured neither URL. Inside the shell the account sheet links them.
 */
export async function LegalFooter({ links }: { links: LegalLinks }) {
  const entries = [
    { key: "imprint", href: links.imprint },
    { key: "privacy", href: links.privacy },
  ] as const;
  const shown = entries.filter((entry) => entry.href);
  if (shown.length === 0) return null;
  const t = await getTranslations("common.legal");
  return (
    <nav aria-label={t("label")} className="flex flex-wrap gap-2">
      {shown.map((entry) => (
        <a
          key={entry.key}
          href={entry.href}
          target="_blank"
          rel="noopener noreferrer"
          className={buttonVariants({ variant: "ghost" })}
        >
          {t(entry.key)}
        </a>
      ))}
    </nav>
  );
}
