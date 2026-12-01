// SPDX-License-Identifier: MIT
import { headers } from "next/headers";
import { getRequestConfig } from "next-intl/server";
import { modules } from "@/modules/registry";
import { enabledLocales } from "./config";
import { loadMessages } from "./messages";
import { resolveLocale } from "./resolve";

/**
 * Request-scoped i18n config (no locale in the URL). User and tenant locale sources
 * join once auth and tenant context exist (T13+); until then Accept-Language decides.
 */
export default getRequestConfig(async () => {
  const requestHeaders = await headers();
  const locale = resolveLocale({
    acceptLanguage: requestHeaders.get("accept-language"),
    enabled: enabledLocales(),
  });
  return {
    locale,
    messages: await loadMessages(
      locale,
      modules.map((module) => module.type),
    ),
  };
});
