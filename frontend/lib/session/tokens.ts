// SPDX-License-Identifier: MIT
/**
 * Server-only: resolves the credentials the BFF forwards to the backend. The access token is read
 * from the encrypted session cookie through the server-side Auth.js instance, which rotates the
 * refresh token when needed; the browser never sees it.
 *
 * Which credential: a request from a kiosk page of this origin uses the device (K6), so a browser
 * that is also signed in as a user still runs the kiosk as the kiosk; every other request uses the
 * user session first, then the device.
 */
import { NextRequest } from "next/server";
import { requestHost } from "@/lib/api/bff";
import { type ServerSession, serverAuth } from "@/lib/auth";

export const KIOSK_COOKIE = "flur_kiosk";

export type Credentials =
  | { kind: "user" | "kiosk"; authorization: string; setCookies: string[] }
  /** A session existed but can no longer be refreshed: `setCookies` clears it. */
  | { kind: "expired"; setCookies: string[] }
  | { kind: "none"; setCookies: string[] };

const FORWARDED_HEADERS = ["cookie", "host", "x-forwarded-host", "x-forwarded-proto"];
const SESSION_COOKIE = /^(__Secure-)?authjs\.session-token(\.\d+)?$/;

function sessionRequest(request: NextRequest): NextRequest {
  const headers = new Headers();
  for (const name of FORWARDED_HEADERS) {
    const value = request.headers.get(name);
    if (value) headers.set(name, value);
  }
  const url = new URL("/api/auth/session", request.url);
  return new NextRequest(url, { headers });
}

/** `Set-Cookie` lines that delete every Auth.js session cookie present on the request. */
export function clearSessionCookies(request: NextRequest): string[] {
  return request.cookies
    .getAll()
    .map((cookie) => cookie.name)
    .filter((name) => SESSION_COOKIE.test(name))
    .map((name) => {
      const secure = name.startsWith("__Secure-") ? "; Secure" : "";
      return `${name}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax${secure}`;
    });
}

/**
 * Whether the request was made by a kiosk page (`/kiosk` or below) of this origin, judged by the
 * `Referer` the browser sends on same-origin `fetch` and `EventSource` requests. A missing,
 * foreign or unreadable `Referer` is not a kiosk page, so the request keeps the usual order.
 */
export function fromKioskPage(request: NextRequest): boolean {
  const referer = request.headers.get("referer");
  if (!referer) return false;
  let page: URL;
  try {
    page = new URL(referer);
  } catch {
    return false;
  }
  if (page.host !== (requestHost(request.headers) ?? request.nextUrl.host)) return false;
  return page.pathname === "/kiosk" || page.pathname.startsWith("/kiosk/");
}

export async function resolveCredentials(request: NextRequest): Promise<Credentials> {
  const kiosk = request.cookies.get(KIOSK_COOKIE)?.value;
  // Before the session is read: a kiosk page never refreshes or clears the user's session.
  if (kiosk && fromKioskPage(request)) {
    return { kind: "kiosk", authorization: `Device ${kiosk}`, setCookies: [] };
  }

  const hasSessionCookie = request.cookies
    .getAll()
    .some((cookie) => SESSION_COOKIE.test(cookie.name));

  if (hasSessionCookie) {
    const response = await serverAuth.handlers.GET(sessionRequest(request));
    const session = (await response.json().catch(() => null)) as ServerSession | null;
    if (session?.accessToken && !session.error) {
      return {
        kind: "user",
        authorization: `Bearer ${session.accessToken}`,
        setCookies: session.rotated ? response.headers.getSetCookie() : [],
      };
    }
    return { kind: "expired", setCookies: clearSessionCookies(request) };
  }

  if (kiosk) return { kind: "kiosk", authorization: `Device ${kiosk}`, setCookies: [] };
  return { kind: "none", setCookies: [] };
}
