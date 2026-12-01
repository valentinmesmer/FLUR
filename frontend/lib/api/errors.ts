// SPDX-License-Identifier: MIT
import type { components } from "./schema";

/** RFC 7807 body of every API error (`code` is stable, `detail` is never shown). */
export type Problem = components["schemas"]["Problem"];

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly meta: Problem["meta"];

  constructor(problem: Pick<Problem, "status" | "code" | "detail" | "meta">) {
    super(problem.detail ?? problem.code);
    this.name = "ApiError";
    this.status = problem.status;
    this.code = problem.code;
    this.meta = problem.meta;
  }
}

export function isProblem(value: unknown): value is Problem {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Record<string, unknown>;
  return typeof candidate.code === "string" && typeof candidate.status === "number";
}

/** Builds an `ApiError` from a failed response body; non-problem bodies become `unknown`. */
export function toApiError(status: number, body: unknown): ApiError {
  if (isProblem(body)) return new ApiError(body);
  return new ApiError({ status, code: "unknown", detail: null, meta: null });
}

/** Message key under the `errors` catalog for a code; unknown codes fall back to `unknown`. */
export function errorMessageKey(code: string, known: (key: string) => boolean): string {
  return known(code) ? code : "unknown";
}
