// SPDX-License-Identifier: MIT
import { NextRequest } from "next/server";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { getSession } = vi.hoisted(() => ({ getSession: vi.fn() }));

vi.mock("@/lib/auth", () => ({
  serverAuth: { handlers: { GET: getSession } },
}));

import { fromKioskPage, resolveCredentials } from "./tokens";

describe("resolveCredentials", () => {
  beforeEach(() => getSession.mockReset());

  it("passes Auth.js a NextRequest with its URL metadata", async () => {
    getSession.mockResolvedValue(Response.json({ accessToken: "access-token" }));

    const request = new NextRequest("https://flur.test/api/backend/v1/me", {
      headers: { cookie: "authjs.session-token=session-token" },
    });

    await expect(resolveCredentials(request)).resolves.toEqual({
      kind: "user",
      authorization: "Bearer access-token",
      setCookies: [],
    });
    expect(getSession).toHaveBeenCalledOnce();
    expect(getSession.mock.calls[0]?.[0]).toBeInstanceOf(NextRequest);
    expect(getSession.mock.calls[0]?.[0]).toHaveProperty(
      "nextUrl.href",
      "https://flur.test/api/auth/session",
    );
  });
});

const BOTH = "authjs.session-token=session-token; flur_kiosk=device-token";

function from(referer: string | null, cookie = BOTH, headers: Record<string, string> = {}) {
  return new NextRequest("https://flur.test/api/backend/v1/kiosk/me", {
    headers: { cookie, ...(referer ? { referer } : {}), ...headers },
  });
}

describe("fromKioskPage", () => {
  it.each([
    ["https://flur.test/kiosk", true],
    ["https://flur.test/kiosk/pair", true],
    ["https://flur.test/kiosk?x=1", true],
    ["https://flur.test/kiosk-old", false],
    ["https://flur.test/t/wg/kiosk", false],
    ["https://flur.test/t/wg", false],
    ["https://evil.test/kiosk", false],
    ["not a url", false],
  ])("%s → %s", (referer, expected) => {
    expect(fromKioskPage(from(referer))).toBe(expected);
  });

  it("compares with the host the browser used behind a proxy", () => {
    const request = new NextRequest("http://internal:3000/api/backend/v1/kiosk/me", {
      headers: { referer: "https://flur.test/kiosk", "x-forwarded-host": "flur.test" },
    });
    expect(fromKioskPage(request)).toBe(true);
  });
});

describe("resolveCredentials with a user session and a paired device in one browser", () => {
  beforeEach(() => {
    getSession.mockReset();
    getSession.mockImplementation(async () => Response.json({ accessToken: "access-token" }));
  });

  it("uses the device for a kiosk page and never reads the session", async () => {
    await expect(resolveCredentials(from("https://flur.test/kiosk"))).resolves.toEqual({
      kind: "kiosk",
      authorization: "Device device-token",
      setCookies: [],
    });
    expect(getSession).not.toHaveBeenCalled();
  });

  it("keeps the user for an app page, without a Referer and for a foreign Referer", async () => {
    for (const referer of ["https://flur.test/t/wg", null, "https://evil.test/kiosk"]) {
      await expect(resolveCredentials(from(referer))).resolves.toMatchObject({ kind: "user" });
    }
  });

  it("runs the kiosk page on the device even when the user session has expired", async () => {
    getSession.mockResolvedValue(Response.json({ error: "RefreshTokenError" }));
    await expect(resolveCredentials(from("https://flur.test/kiosk"))).resolves.toMatchObject({
      kind: "kiosk",
      setCookies: [],
    });
  });

  it("keeps the user session for a kiosk page without a paired device", async () => {
    const request = from("https://flur.test/kiosk", "authjs.session-token=session-token");
    await expect(resolveCredentials(request)).resolves.toMatchObject({ kind: "user" });
  });
});
