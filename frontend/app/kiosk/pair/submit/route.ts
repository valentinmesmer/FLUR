// SPDX-License-Identifier: MIT
import { randomUUID } from "node:crypto";
import { NextResponse } from "next/server";
import { isOriginAllowed, problemResponse, requestHost } from "@/lib/api/bff";
import {
  clientAddress,
  isSecureRequest,
  KIOSK_COOKIE,
  kioskCookieOptions,
  normalizeCode,
} from "@/lib/kiosk/pairing";
import { apiBaseUrl } from "@/lib/kiosk/session";

export const dynamic = "force-dynamic";

/** Longest body accepted; a code has 8 characters. */
const MAX_BODY_CHARS = 256;

/**
 * Pairing: the tablet posts the code here, the backend answers with the device token, and this
 * handler stores it in the httpOnly `flur_kiosk` cookie. The token never reaches client code.
 */
export async function POST(request: Request): Promise<Response> {
  if (!isOriginAllowed("POST", request.headers.get("origin"), requestHost(request.headers))) {
    return problemResponse({
      status: 403,
      title: "Forbidden",
      code: "forbidden",
      detail: "Cross-origin write rejected.",
    });
  }

  let code: string;
  try {
    const text = await request.text();
    const body: unknown = text.length <= MAX_BODY_CHARS ? JSON.parse(text) : null;
    const value = (body as { code?: unknown } | null)?.code;
    if (typeof value !== "string") throw new Error("no code");
    code = normalizeCode(value);
  } catch {
    return problemResponse({
      status: 400,
      title: "Bad Request",
      code: "pairing_code_invalid",
      detail: "Unusable code.",
    });
  }

  const headers = new Headers({
    "content-type": "application/json",
    "x-request-id": request.headers.get("x-request-id") || randomUUID(),
  });
  const address = clientAddress(request.headers);
  if (address) headers.set("x-forwarded-for", address);

  let upstream: Response;
  try {
    upstream = await fetch(`${apiBaseUrl()}/api/v1/kiosk/pair`, {
      method: "POST",
      headers,
      body: JSON.stringify({ code }),
      cache: "no-store",
    });
  } catch {
    return problemResponse({
      status: 502,
      title: "Bad Gateway",
      code: "bad_gateway",
      detail: "Backend unreachable.",
    });
  }

  if (!upstream.ok) {
    const out = new Headers({
      "content-type": "application/problem+json",
      "cache-control": "no-store",
    });
    const retryAfter = upstream.headers.get("retry-after");
    if (retryAfter) out.set("retry-after", retryAfter);
    return new Response(upstream.body, { status: upstream.status, headers: out });
  }

  const paired: unknown = await upstream.json().catch(() => null);
  const { device_token: token, tenant_slug: slug } = (paired ?? {}) as Record<string, unknown>;
  if (typeof token !== "string" || typeof slug !== "string") {
    return problemResponse({
      status: 502,
      title: "Bad Gateway",
      code: "bad_gateway",
      detail: "Unexpected answer.",
    });
  }
  const response = NextResponse.json(
    { tenant_slug: slug },
    { headers: { "cache-control": "no-store" } },
  );
  response.cookies.set(
    KIOSK_COOKIE,
    token,
    kioskCookieOptions(isSecureRequest(request.headers, request.url)),
  );
  return response;
}
