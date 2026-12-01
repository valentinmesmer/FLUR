// SPDX-License-Identifier: MIT
/**
 * Refresh-token rotation for the OIDC session. Pure apart from `fetch`, so it is unit-tested
 * with a fake IdP. Used by the Auth.js `jwt` callback of the server-side auth instance.
 */

/** Refresh this many seconds before the access token expires. */
export const REFRESH_SKEW_SECONDS = 60;

export interface TokenSet {
  accessToken?: string;
  refreshToken?: string;
  /** Unix seconds. */
  expiresAt?: number;
  /** Set when refreshing failed; the session is then treated as signed out. */
  error?: "RefreshTokenError";
}

export interface IdpConfig {
  issuer: string;
  clientId: string;
  clientSecret: string;
}

export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

const tokenEndpoints = new Map<string, string>();
const inFlight = new Map<string, Promise<TokenSet>>();

async function tokenEndpoint(idp: IdpConfig, fetchImpl: FetchLike): Promise<string> {
  const cached = tokenEndpoints.get(idp.issuer);
  if (cached) return cached;
  const response = await fetchImpl(
    `${idp.issuer.replace(/\/$/, "")}/.well-known/openid-configuration`,
  );
  if (!response.ok) throw new Error(`discovery failed: ${response.status}`);
  const document = (await response.json()) as { token_endpoint?: string };
  if (!document.token_endpoint) throw new Error("discovery has no token_endpoint");
  tokenEndpoints.set(idp.issuer, document.token_endpoint);
  return document.token_endpoint;
}

async function requestTokens(
  token: TokenSet,
  idp: IdpConfig,
  fetchImpl: FetchLike,
  now: number,
): Promise<TokenSet> {
  try {
    const endpoint = await tokenEndpoint(idp, fetchImpl);
    const basic = btoa(
      `${encodeURIComponent(idp.clientId)}:${encodeURIComponent(idp.clientSecret)}`,
    );
    const response = await fetchImpl(endpoint, {
      method: "POST",
      headers: {
        authorization: `Basic ${basic}`,
        "content-type": "application/x-www-form-urlencoded",
      },
      body: new URLSearchParams({
        grant_type: "refresh_token",
        refresh_token: token.refreshToken ?? "",
      }),
    });
    if (!response.ok) throw new Error(`refresh failed: ${response.status}`);
    const body = (await response.json()) as {
      access_token?: string;
      refresh_token?: string;
      expires_in?: number;
    };
    if (!body.access_token) throw new Error("refresh response has no access_token");
    return {
      accessToken: body.access_token,
      refreshToken: body.refresh_token ?? token.refreshToken,
      expiresAt: now + (body.expires_in ?? 300),
    };
  } catch {
    return { ...token, error: "RefreshTokenError" };
  }
}

/**
 * Returns the token set unchanged while the access token is valid, otherwise a rotated one.
 * Concurrent calls with the same refresh token share one IdP request (rotating IdPs invalidate
 * the old refresh token on first use).
 */
export async function rotateIfExpired(
  token: TokenSet,
  idp: IdpConfig,
  options: { fetchImpl?: FetchLike; now?: number } = {},
): Promise<TokenSet> {
  const fetchImpl = options.fetchImpl ?? ((input, init) => fetch(input, init));
  const now = options.now ?? Math.floor(Date.now() / 1000);
  if (token.error) return token;
  if (token.accessToken && token.expiresAt && token.expiresAt - REFRESH_SKEW_SECONDS > now) {
    return token;
  }
  if (!token.refreshToken) return { ...token, error: "RefreshTokenError" };

  const key = token.refreshToken;
  const running = inFlight.get(key);
  if (running) return running;
  const promise = requestTokens(token, idp, fetchImpl, now).finally(() => {
    // Keep the result briefly so requests that read the old cookie a moment later share it.
    setTimeout(() => inFlight.delete(key), 10_000).unref?.();
  });
  inFlight.set(key, promise);
  return promise;
}

/** Test helper. */
export function resetRefreshState(): void {
  tokenEndpoints.clear();
  inFlight.clear();
}
