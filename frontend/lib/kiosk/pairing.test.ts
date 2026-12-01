// SPDX-License-Identifier: MIT
import { describe, expect, it, vi } from "vitest";
import {
  classifyKioskMe,
  clientAddress,
  fetchKioskStatus,
  formatCode,
  isCodeComplete,
  isSecureRequest,
  KIOSK_COOKIE,
  kioskCookieOptions,
  normalizeCode,
} from "./pairing";

const ME = {
  kiosk_id: "k1",
  name: "Flur",
  tenant_id: "t1",
  tenant_slug: "wg-eins",
  tenant_name: "WG Eins",
};

describe("pairing codes", () => {
  it("normalises case, spaces and dashes", () => {
    expect(normalizeCode(" abcd-2345 ")).toBe("ABCD2345");
    expect(formatCode("abcd2345")).toBe("ABCD-2345");
    expect(formatCode("ab")).toBe("AB");
  });

  it("is complete at exactly eight letters or digits", () => {
    expect(isCodeComplete("ABCD-2345")).toBe(true);
    expect(isCodeComplete("ABCD234")).toBe(false);
    expect(isCodeComplete("ABCD23456")).toBe(false);
    expect(isCodeComplete("ABCD234!")).toBe(false);
  });
});

describe("cookie", () => {
  it("is httpOnly, SameSite=Lax and lasts 400 days (K2)", () => {
    expect(KIOSK_COOKIE).toBe("flur_kiosk");
    expect(kioskCookieOptions(true)).toEqual({
      httpOnly: true,
      secure: true,
      sameSite: "lax",
      path: "/",
      maxAge: 34_560_000,
    });
    expect(kioskCookieOptions(false).secure).toBe(false);
  });

  it("is Secure when the browser used HTTPS, behind a proxy too", () => {
    expect(isSecureRequest(new Headers(), "https://flur.test/x")).toBe(true);
    expect(isSecureRequest(new Headers(), "http://localhost:3000/x")).toBe(false);
    expect(
      isSecureRequest(new Headers({ "x-forwarded-proto": "https" }), "http://internal/x"),
    ).toBe(true);
    expect(
      isSecureRequest(new Headers({ "x-forwarded-proto": "http" }), "https://internal/x"),
    ).toBe(false);
  });
});

describe("clientAddress", () => {
  it("is the last forwarded entry, which a client cannot forge", () => {
    expect(clientAddress(new Headers({ "x-forwarded-for": "10.0.0.1, 203.0.113.9" }))).toBe(
      "203.0.113.9",
    );
    expect(clientAddress(new Headers({ "x-forwarded-for": "203.0.113.9" }))).toBe("203.0.113.9");
    expect(clientAddress(new Headers())).toBeNull();
  });
});

describe("kiosk status", () => {
  const json = (status: number, body: unknown) =>
    new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

  it("maps 200 to paired, 401 to unpaired and other failures to unavailable", async () => {
    expect(await classifyKioskMe(json(200, ME))).toEqual({
      kind: "paired",
      identity: {
        kioskId: "k1",
        name: "Flur",
        tenantId: "t1",
        tenantSlug: "wg-eins",
        tenantName: "WG Eins",
      },
    });
    expect(await classifyKioskMe(json(401, { code: "unauthenticated" }))).toEqual({
      kind: "unpaired",
    });
    expect(await classifyKioskMe(json(500, {}))).toEqual({ kind: "unavailable" });
    expect(await classifyKioskMe(json(200, { nope: 1 }))).toEqual({ kind: "unavailable" });
  });

  it("is unpaired without a cookie and asks the backend with the device token otherwise", async () => {
    const fetchImpl = vi.fn(async () => json(200, ME));
    expect(await fetchKioskStatus(undefined, "http://api", fetchImpl as typeof fetch)).toEqual({
      kind: "unpaired",
    });
    expect(fetchImpl).not.toHaveBeenCalled();

    const status = await fetchKioskStatus("tok", "http://api/", fetchImpl as typeof fetch);
    expect(status.kind).toBe("paired");
    const [url, init] = fetchImpl.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("http://api/api/v1/kiosk/me");
    expect((init.headers as Record<string, string>).authorization).toBe("Device tok");
  });

  it("treats a network failure as unavailable, not as unpaired", async () => {
    const down = vi.fn(async () => {
      throw new Error("ECONNREFUSED");
    });
    expect(await fetchKioskStatus("tok", "http://api", down as typeof fetch)).toEqual({
      kind: "unavailable",
    });
  });
});
