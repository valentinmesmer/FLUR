// SPDX-License-Identifier: MIT
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  backendPath,
  forwardRequestHeaders,
  forwardResponseHeaders,
  isOriginAllowed,
  problemResponse,
  requestHost,
  UPSTREAM_TIMEOUT_MS,
  upstreamDeadline,
} from "./bff";

describe("backendPath", () => {
  it("maps /v1 paths to the backend API prefix", () => {
    expect(backendPath(["v1", "me"])).toBe("/api/v1/me");
    expect(backendPath(["v1", "tenants", "a b", "events"])).toBe("/api/v1/tenants/a%20b/events");
  });

  it.each([
    [["me"]],
    [["v2", "me"]],
    [["v1"]],
    [["v1", "..", "health"]],
    [["v1", "."]],
    [["v1", "a/b"]],
    [["v1", "a\\b"]],
    [["v1", ""]],
    [[]],
  ])("rejects %j", (segments) => {
    expect(backendPath(segments)).toBeNull();
  });
});

describe("isOriginAllowed", () => {
  it("allows safe methods without an origin", () => {
    expect(isOriginAllowed("GET", null, "flur.test")).toBe(true);
    expect(isOriginAllowed("HEAD", "https://evil.test", "flur.test")).toBe(true);
  });

  it("allows writes from the same host only", () => {
    expect(isOriginAllowed("POST", "https://flur.test", "flur.test")).toBe(true);
    expect(isOriginAllowed("PATCH", "http://localhost:3000", "localhost:3000")).toBe(true);
    expect(isOriginAllowed("POST", "https://evil.test", "flur.test")).toBe(false);
    expect(isOriginAllowed("DELETE", "https://flur.test.evil.test", "flur.test")).toBe(false);
  });

  it("rejects writes without or with a malformed origin", () => {
    expect(isOriginAllowed("PUT", null, "flur.test")).toBe(false);
    expect(isOriginAllowed("POST", "null", "flur.test")).toBe(false);
    expect(isOriginAllowed("POST", "https://flur.test", null)).toBe(false);
  });
});

describe("requestHost", () => {
  it("prefers the forwarded host", () => {
    expect(
      requestHost(new Headers({ host: "internal:3000", "x-forwarded-host": "flur.test" })),
    ).toBe("flur.test");
    expect(requestHost(new Headers({ host: "localhost:3000" }))).toBe("localhost:3000");
  });
});

describe("header forwarding", () => {
  it("forwards only allowed request headers and sets authorization and request id", () => {
    const out = forwardRequestHeaders(
      new Headers({
        cookie: "secret=1",
        "content-type": "application/json",
        authorization: "evil",
      }),
      "Bearer t",
      "rid",
    );
    expect(out.get("cookie")).toBeNull();
    expect(out.get("content-type")).toBe("application/json");
    expect(out.get("authorization")).toBe("Bearer t");
    expect(out.get("x-request-id")).toBe("rid");
  });

  it("keeps an incoming request id and never forwards a client authorization", () => {
    const out = forwardRequestHeaders(
      new Headers({ "x-request-id": "mine", authorization: "evil" }),
      null,
      "rid",
    );
    expect(out.get("x-request-id")).toBe("mine");
    expect(out.get("authorization")).toBeNull();
  });

  it("drops response cookies and adds a request id", () => {
    const out = forwardResponseHeaders(
      new Headers({ "set-cookie": "a=b", "content-type": "text/event-stream" }),
      "rid",
    );
    expect(out.get("set-cookie")).toBeNull();
    expect(out.get("content-type")).toBe("text/event-stream");
    expect(out.get("x-request-id")).toBe("rid");
  });
});

describe("problemResponse", () => {
  it("renders RFC 7807 problem JSON", async () => {
    const response = problemResponse({
      status: 403,
      title: "Forbidden",
      code: "forbidden",
      detail: "x",
    });
    expect(response.status).toBe(403);
    expect(response.headers.get("content-type")).toBe("application/problem+json");
    expect(await response.json()).toEqual({
      type: "about:blank",
      status: 403,
      title: "Forbidden",
      code: "forbidden",
      detail: "x",
    });
  });
});

describe("upstreamDeadline", () => {
  afterEach(() => vi.useRealTimers());

  it("aborts after the deadline and says so", () => {
    vi.useFakeTimers();
    const deadline = upstreamDeadline(new AbortController().signal);
    vi.advanceTimersByTime(UPSTREAM_TIMEOUT_MS - 1);
    expect(deadline.signal.aborted).toBe(false);
    vi.advanceTimersByTime(1);
    expect(deadline.signal.aborted).toBe(true);
    expect(deadline.expired()).toBe(true);
  });

  it("does not cut a response once the headers arrived", () => {
    vi.useFakeTimers();
    const deadline = upstreamDeadline(new AbortController().signal);
    deadline.cancel();
    vi.advanceTimersByTime(UPSTREAM_TIMEOUT_MS * 2);
    expect(deadline.signal.aborted).toBe(false);
    expect(deadline.expired()).toBe(false);
  });

  it("follows the client without counting as expired", () => {
    vi.useFakeTimers();
    const client = new AbortController();
    const deadline = upstreamDeadline(client.signal);
    client.abort();
    expect(deadline.signal.aborted).toBe(true);
    expect(deadline.expired()).toBe(false);
    vi.advanceTimersByTime(UPSTREAM_TIMEOUT_MS * 2);
    expect(deadline.expired()).toBe(false);
  });
});
