// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { ApiError } from "@/lib/api/errors";
import { fieldErrorCode, fieldErrorsOf, residentPatch } from "./domain";

function validation(errors: unknown): ApiError {
  return new ApiError({
    status: 422,
    code: "validation_failed",
    detail: null,
    meta: { errors } as never,
  });
}

describe("residentPatch", () => {
  it("trims the nickname and clears an empty birthday", () => {
    expect(residentPatch("  Ada ", "")).toEqual({ nickname: "Ada", birth_date: null });
    expect(residentPatch("", "1990-12-10")).toEqual({ nickname: "", birth_date: "1990-12-10" });
  });
});

describe("API field errors", () => {
  it("reads meta.errors of a validation answer", () => {
    const error = validation([{ path: "birth_date", code: "invalid" }]);
    expect(fieldErrorsOf(error)).toEqual([{ path: "birth_date", code: "invalid" }]);
    expect(fieldErrorCode(error, "birth_date")).toBe("invalid");
    expect(fieldErrorCode(error, "nickname")).toBeUndefined();
  });

  it("ignores other errors and malformed entries", () => {
    expect(fieldErrorsOf(new Error("network"))).toEqual([]);
    expect(
      fieldErrorsOf(new ApiError({ status: 409, code: "conflict", detail: null, meta: null })),
    ).toEqual([]);
    expect(
      fieldErrorsOf(validation([{ path: 1 }, null, { path: "nickname", code: "blank" }])),
    ).toEqual([{ path: "nickname", code: "blank" }]);
  });
});
