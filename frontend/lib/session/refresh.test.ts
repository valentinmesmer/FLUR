// SPDX-License-Identifier: MIT
import { beforeEach, describe, expect, it, vi } from "vitest";
import { type FetchLike, type IdpConfig, resetRefreshState, rotateIfExpired } from "./refresh";

const idp: IdpConfig = { issuer: "http://idp.test/realm", clientId: "flur", clientSecret: "s3" };
const NOW = 1_000_000;

function fakeIdp(tokenResponse: () => Response): { fetchImpl: FetchLike; calls: string[] } {
  const calls: string[] = [];
  const fetchImpl: FetchLike = async (input, init) => {
    calls.push(`${init?.method ?? "GET"} ${input}`);
    if (input.endsWith("/.well-known/openid-configuration")) {
      return Response.json({ token_endpoint: "http://idp.test/token" });
    }
    return tokenResponse();
  };
  return { fetchImpl, calls };
}

beforeEach(resetRefreshState);

describe("rotateIfExpired", () => {
  it("keeps a valid token without contacting the IdP", async () => {
    const fetchImpl = vi.fn();
    const token = { accessToken: "a", refreshToken: "r", expiresAt: NOW + 600 };
    expect(await rotateIfExpired(token, idp, { fetchImpl, now: NOW })).toBe(token);
    expect(fetchImpl).not.toHaveBeenCalled();
  });

  it("refreshes shortly before expiry and stores the rotated refresh token", async () => {
    const { fetchImpl, calls } = fakeIdp(() =>
      Response.json({ access_token: "a2", refresh_token: "r2", expires_in: 300 }),
    );
    const result = await rotateIfExpired(
      { accessToken: "a", refreshToken: "r", expiresAt: NOW + 30 },
      idp,
      { fetchImpl, now: NOW },
    );
    expect(result).toEqual({ accessToken: "a2", refreshToken: "r2", expiresAt: NOW + 300 });
    expect(calls).toEqual([
      "GET http://idp.test/realm/.well-known/openid-configuration",
      "POST http://idp.test/token",
    ]);
  });

  it("keeps the old refresh token when the IdP does not rotate", async () => {
    const { fetchImpl } = fakeIdp(() => Response.json({ access_token: "a2", expires_in: 60 }));
    const result = await rotateIfExpired({ refreshToken: "r", expiresAt: NOW - 1 }, idp, {
      fetchImpl,
      now: NOW,
    });
    expect(result.refreshToken).toBe("r");
  });

  it("marks the session as failed when the IdP rejects the refresh token", async () => {
    const { fetchImpl } = fakeIdp(() => new Response("{}", { status: 400 }));
    const result = await rotateIfExpired({ refreshToken: "bad", expiresAt: NOW - 1 }, idp, {
      fetchImpl,
      now: NOW,
    });
    expect(result.error).toBe("RefreshTokenError");
  });

  it("marks the session as failed without a refresh token", async () => {
    const result = await rotateIfExpired({ accessToken: "a", expiresAt: NOW - 1 }, idp, {
      fetchImpl: vi.fn(),
      now: NOW,
    });
    expect(result.error).toBe("RefreshTokenError");
  });

  it("shares one IdP request between concurrent refreshes of the same token", async () => {
    const { fetchImpl, calls } = fakeIdp(() =>
      Response.json({ access_token: "a2", refresh_token: "r2", expires_in: 300 }),
    );
    const token = { refreshToken: "r", expiresAt: NOW - 1 };
    const [a, b] = await Promise.all([
      rotateIfExpired(token, idp, { fetchImpl, now: NOW }),
      rotateIfExpired(token, idp, { fetchImpl, now: NOW }),
    ]);
    expect(a).toEqual(b);
    expect(calls.filter((call) => call.startsWith("POST"))).toHaveLength(1);
  });
});
