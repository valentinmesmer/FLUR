// SPDX-License-Identifier: MIT
/**
 * Pure rules of the profile page: the request body for the resident's nickname and birthday, and
 * the reading of API field errors. The server stays the authority (E10, field rules); these only
 * shape what the UI offers.
 */

import { ApiError } from "@/lib/api/errors";
import type { ResidentPatch } from "./queries";

/** Nickname (empty clears it) and birthday (empty clears it). */
export function residentPatch(nickname: string, birthDate: string): ResidentPatch {
  return { nickname: nickname.trim(), birth_date: birthDate || null };
}

/** `meta.errors` of a `422 validation_failed` answer, as `{path, code}` pairs. */
export function fieldErrorsOf(error: unknown): { path: string; code: string }[] {
  if (!(error instanceof ApiError) || error.code !== "validation_failed") return [];
  const list = (error.meta as { errors?: unknown } | null | undefined)?.errors;
  if (!Array.isArray(list)) return [];
  return list.flatMap((entry) => {
    const { path, code } = (entry ?? {}) as { path?: unknown; code?: unknown };
    return typeof path === "string" && typeof code === "string" ? [{ path, code }] : [];
  });
}

/** The code the API reported for one field, if any. */
export function fieldErrorCode(error: unknown, path: string): string | undefined {
  return fieldErrorsOf(error).find((entry) => entry.path === path)?.code;
}
