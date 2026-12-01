// SPDX-License-Identifier: MIT
import { afterEach, describe, expect, it, vi } from "vitest";
import de from "@/messages/de/errors.json";
import { bffFetch, createApiClient, toBffUrl, unwrap } from "./client";
import { ApiError, errorMessageKey, toApiError } from "./errors";

afterEach(() => vi.unstubAllGlobals());

describe("toBffUrl", () => {
  it("maps the generated /api/v1 paths onto the BFF prefix", () => {
    expect(toBffUrl("http://flur.test/api/backend/api/v1/me?x=1")).toBe(
      "http://flur.test/api/backend/v1/me?x=1",
    );
  });
});

describe("typed client", () => {
  it("calls the BFF with the same-origin session and returns data", async () => {
    const fetchMock = vi.fn(async () =>
      Response.json({ user: { id: "u" }, global_admin: false, memberships: [] }),
    );
    vi.stubGlobal("fetch", fetchMock);
    const client = createApiClient("http://flur.test/api/backend");
    const result = await client.GET("/api/v1/me");
    expect(unwrap(result).memberships).toEqual([]);
    const calls = fetchMock.mock.calls as unknown as Array<[string, RequestInit]>;
    const [url, init] = calls[0] ?? ["", {}];
    expect(url).toBe("http://flur.test/api/backend/v1/me");
    expect(init.credentials).toBe("same-origin");
  });

  it("turns problem JSON into an ApiError with a stable code", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () =>
        Response.json(
          { type: "about:blank", title: "Forbidden", status: 403, code: "forbidden", detail: "no" },
          { status: 403, headers: { "content-type": "application/problem+json" } },
        ),
      ),
    );
    const result = await createApiClient("http://flur.test/api/backend").GET("/api/v1/me");
    expect(() => unwrap(result)).toThrow(ApiError);
    try {
      unwrap(result);
    } catch (error) {
      expect((error as ApiError).code).toBe("forbidden");
      expect((error as ApiError).status).toBe(403);
    }
  });

  it("bffFetch does not send a body with GET", async () => {
    const fetchMock = vi.fn(async () => new Response("{}"));
    vi.stubGlobal("fetch", fetchMock);
    await bffFetch(new Request("http://flur.test/api/backend/api/v1/me"));
    const calls = fetchMock.mock.calls as unknown as Array<[string, RequestInit]>;
    expect(calls[0]?.[1].body).toBeUndefined();
  });
});

describe("errors", () => {
  it("falls back to unknown for non-problem bodies", () => {
    expect(toApiError(500, "<html>").code).toBe("unknown");
  });

  it("translates known codes and falls back for unknown ones", () => {
    const known = (key: string) => key in de;
    expect(errorMessageKey("forbidden", known)).toBe("forbidden");
    expect(errorMessageKey("some_future_module_code", known)).toBe("unknown");
  });

  it("has a message for every core API code", () => {
    for (const code of [
      "unauthenticated",
      "forbidden",
      "not_found",
      "validation_failed",
      "conflict",
      "rate_limited",
      "integration_unavailable",
      "instance_disabled",
      "module_type_disabled",
      "method_not_allowed",
      "internal_error",
      "invalid_json",
      "invalid_query",
    ]) {
      expect(de, code).toHaveProperty(code);
    }
  });
});
