// SPDX-License-Identifier: MIT
import type { NextConfig } from "next";
import createNextIntlPlugin from "next-intl/plugin";

const withNextIntl = createNextIntlPlugin("./lib/i18n/request.ts");

/**
 * The invitation token is part of the URL: keep it out of referrers, caches and search indexes
 * (rule I9).
 */
export const INVITE_HEADERS = [
  { key: "Referrer-Policy", value: "no-referrer" },
  { key: "Cache-Control", value: "no-store" },
  { key: "X-Robots-Tag", value: "noindex, nofollow" },
];

export async function invitationHeaders() {
  return [{ source: "/invite/:path*", headers: INVITE_HEADERS }];
}

const nextConfig: NextConfig = {
  output: "standalone",
  poweredByHeader: false,
  headers: invitationHeaders,
  // Dev only: lets phones and tablets in the local network load the dev server's scripts.
  allowedDevOrigins: ["192.168.*.*", "10.*.*.*", "172.16.*.*", "*.local"],
};

export default withNextIntl(nextConfig);
