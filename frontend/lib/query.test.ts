// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { ApiError } from "@/lib/api/errors";
import { MAX_RETRIES, makeQueryClient, STALE_TIME, shouldRetry } from "./query";

const problem = (status: number) => new ApiError({ status, code: "x", detail: null, meta: null });

describe("query setup", () => {
  it("uses the stale-time classes of the caching concept", () => {
    expect(STALE_TIME).toEqual({ static: 600_000, config: 60_000, live: 0 });
    expect(makeQueryClient().getDefaultOptions().queries?.staleTime).toBe(STALE_TIME.config);
  });

  it("does not retry client errors but retries server and network errors", () => {
    expect(shouldRetry(0, problem(404))).toBe(false);
    expect(shouldRetry(0, problem(401))).toBe(false);
    expect(shouldRetry(0, problem(502))).toBe(true);
    expect(shouldRetry(0, new TypeError("network"))).toBe(true);
    expect(shouldRetry(MAX_RETRIES, problem(502))).toBe(false);
  });
});
