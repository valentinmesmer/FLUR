// SPDX-License-Identifier: MIT
import type { Metadata, Viewport } from "next";
import { NextIntlClientProvider } from "next-intl";
import { getLocale, getTranslations } from "next-intl/server";
import type { ReactNode } from "react";
import { ThemeProvider, ThemeScript, ToastProvider } from "@/components/ui";
import { BRAND_COLORS } from "@/styles/brand";
import { fontMono, fontSans } from "@/styles/fonts";
import "./globals.css";

/**
 * The system bar (Android, installed app) continues the top bar's surface in light and dark.
 * `maximumScale` and `userScalable: false`: the app does not zoom on focus or pinch on phones, like
 * a native app (design-system.md › Accessibility records the deviation).
 */
export const viewport: Viewport = {
  width: "device-width",
  initialScale: 1,
  maximumScale: 1,
  userScalable: false,
  viewportFit: "cover",
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: BRAND_COLORS.surfaceLight },
    { media: "(prefers-color-scheme: dark)", color: BRAND_COLORS.surfaceDark },
  ],
};

export async function generateMetadata(): Promise<Metadata> {
  const t = await getTranslations("common");
  const name = t("app.name");
  return {
    title: name,
    description: t("app.tagline"),
    applicationName: name,
    // Installed on iPhone and iPad: full screen, the system status bar above the app, own title.
    appleWebApp: { capable: true, title: name, statusBarStyle: "default" },
    formatDetection: { telephone: false },
  };
}

export default async function RootLayout({ children }: { children: ReactNode }) {
  const locale = await getLocale();
  return (
    <html
      lang={locale}
      className={`${fontSans.variable} ${fontMono.variable}`}
      suppressHydrationWarning
    >
      <head>
        <ThemeScript />
      </head>
      <body>
        <NextIntlClientProvider>
          <ThemeProvider>
            <ToastProvider>{children}</ToastProvider>
          </ThemeProvider>
        </NextIntlClientProvider>
      </body>
    </html>
  );
}
