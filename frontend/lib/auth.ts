// SPDX-License-Identifier: MIT
/**
 * Auth.js v5 with a generic OIDC provider (ADR-011). Two instances share one config:
 *  - `handlers`/`auth`/`signIn`/`signOut` are the public ones: the session they expose contains
 *    no tokens (the `/api/auth/session` endpoint is reachable from client code).
 *  - `serverAuth` is used only by the BFF (`lib/session/tokens.ts`): it rotates the refresh token
 *    in the `jwt` callback and hands the access token to server code.
 * Both read the same encrypted, httpOnly session cookie.
 */
import NextAuth, { type Account, type NextAuthConfig } from "next-auth";
import type { JWT } from "next-auth/jwt";
import { type IdpConfig, rotateIfExpired, type TokenSet } from "@/lib/session/refresh";

declare module "next-auth/jwt" {
  interface JWT extends TokenSet {
    rotated?: boolean;
  }
}

declare module "next-auth" {
  interface Session {
    error?: "RefreshTokenError";
  }
}

/** Session lifetime; equals the refresh-token lifetime of the reference IdP. */
const SESSION_MAX_AGE_SECONDS = 30 * 24 * 60 * 60;

export function idpConfig(): IdpConfig {
  return {
    issuer: process.env.OIDC_ISSUER ?? "",
    clientId: process.env.OIDC_CLIENT_ID ?? "",
    clientSecret: process.env.OIDC_CLIENT_SECRET ?? "",
  };
}

function baseConfig(): NextAuthConfig {
  const idp = idpConfig();
  return {
    trustHost: true,
    session: { strategy: "jwt", maxAge: SESSION_MAX_AGE_SECONDS },
    pages: { signIn: "/sign-in", error: "/auth-error" },
    providers: [
      {
        id: "oidc",
        name: "OIDC",
        type: "oidc",
        issuer: idp.issuer,
        clientId: idp.clientId,
        clientSecret: idp.clientSecret,
        authorization: { params: { scope: "openid email profile offline_access" } },
        checks: ["pkce", "state"],
      },
    ],
  };
}

/** Stores the tokens of a fresh sign-in in the (encrypted) session cookie. */
function storeTokens(token: JWT, account: Account | null | undefined): JWT {
  if (!account) return token;
  return {
    ...token,
    picture: undefined,
    accessToken: account.access_token,
    refreshToken: account.refresh_token,
    expiresAt: account.expires_at,
    error: undefined,
  };
}

function publicConfig(): NextAuthConfig {
  const base = baseConfig();
  return {
    ...base,
    callbacks: {
      jwt: ({ token, account }) => storeTokens(token, account),
      session: ({ session, token }) => ({
        user: { ...session.user, name: token.name, email: token.email },
        expires: session.expires,
        ...(token.error ? { error: token.error } : {}),
      }),
    },
  };
}

/** Session as seen by the BFF. Never returned to the browser. */
export interface ServerSession {
  accessToken?: string;
  error?: "RefreshTokenError";
  rotated?: boolean;
}

function serverConfig(): NextAuthConfig {
  const base = baseConfig();
  return {
    ...base,
    callbacks: {
      async jwt({ token, account }) {
        const stored = storeTokens(token, account);
        const rotated = await rotateIfExpired(stored, idpConfig());
        const changed = rotated.accessToken !== stored.accessToken || rotated.error !== undefined;
        return { ...stored, ...rotated, rotated: changed };
      },
      session: ({ session, token }) =>
        ({
          ...session,
          accessToken: token.accessToken,
          error: token.error,
          rotated: token.rotated,
        }) as typeof session & ServerSession,
    },
  };
}

// Auth.js accepts a lazy config; env vars are read per request, not at import (build time).
export const { handlers, auth, signIn, signOut } = NextAuth(() => publicConfig());
export const serverAuth = NextAuth(() => serverConfig());
