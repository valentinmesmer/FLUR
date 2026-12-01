// SPDX-License-Identifier: MIT

import { ApiError } from "@/lib/api/errors";
import type { ConfigFieldError } from "@/module-sdk";
import { type PathSegment, parseJsonPath } from "./yaml";

/** `meta.errors` of a `422 validation_failed` answer (api-conventions); other errors give `[]`. */
export function fieldErrorsOf(error: unknown): ConfigFieldError[] {
  if (!(error instanceof ApiError) || error.code !== "validation_failed") return [];
  const list = (error.meta as { errors?: unknown } | null | undefined)?.errors;
  if (!Array.isArray(list)) return [];
  return list.flatMap((entry) => {
    const { path, code } = (entry ?? {}) as { path?: unknown; code?: unknown };
    return typeof path === "string" && typeof code === "string" ? [{ path, code }] : [];
  });
}

/** Errors of exactly this path (`""` = the root). */
export function errorsAt(errors: readonly ConfigFieldError[], path: string): ConfigFieldError[] {
  return errors.filter((error) => error.path === path);
}

/** JSON path of a list of segments (inverse of `parseJsonPath`). */
export function formatJsonPath(segments: readonly PathSegment[]): string {
  return segments.reduce<string>(
    (path, segment) =>
      typeof segment === "number" ? `${path}[${segment}]` : path ? `${path}.${segment}` : segment,
    "",
  );
}

/** The `ErrorSchema` shape of `@rjsf/utils`: errors nested by path, messages in `__errors`. */
export interface ErrorTree {
  __errors?: string[];
  [key: string]: ErrorTree | string[] | undefined;
}

/** Errors by path -> nested tree (`tasks[3].key` -> `tasks.3.key.__errors`), root errors excluded. */
export function toErrorTree(
  errors: readonly ConfigFieldError[],
  message: (code: string) => string,
): ErrorTree {
  const root: ErrorTree = {};
  for (const { path, code } of errors) {
    const segments = parseJsonPath(path);
    if (segments.length === 0) continue;
    let node = root;
    for (const segment of segments) {
      const key = String(segment);
      const next = (node[key] as ErrorTree | undefined) ?? {};
      node[key] = next;
      node = next;
    }
    node.__errors = [...(node.__errors ?? []), message(code)];
  }
  return root;
}
