// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { ApiError, errorMessageKey } from "./errors";

/** Translates an error (API `code` -> `errors.<code>`) into display text. */
export function useErrorMessage(): (error: unknown) => string {
  const t = useTranslations("errors");
  return (error) => {
    const code = error instanceof ApiError ? error.code : "unknown";
    return t(errorMessageKey(code, (key) => t.has(key)));
  };
}
