// SPDX-License-Identifier: MIT
/**
 * Pure helpers of kiosk pairing (concept doc `kiosk`, rules K1, K2): code normalisation, the
 * `flur_kiosk` cookie, and classification of the backend's answers. No IO, no Next.js imports.
 */
import { backendPath } from "@/lib/api/bff";

export const KIOSK_COOKIE = "flur_kiosk";
export const KIOSK_PAIR_PATH = "/kiosk/pair";
export const KIOSK_HOME_PATH = "/kiosk";

/** The cookie lives 400 days (K2), the maximum browsers accept. */
export const KIOSK_COOKIE_MAX_AGE_SECONDS = 400 * 24 * 60 * 60;

/** Length of a pairing code (K1). */
export const CODE_LENGTH = 8;

/** Upper case, without spaces and dashes; what the backend normalises as well. */
export function normalizeCode(input: string): string {
  return input.replace(/[\s-]/g, "").toUpperCase();
}

/** `ABCD2345` -> `ABCD-2345`, for display only. */
export function formatCode(code: string): string {
  const normalized = normalizeCode(code);
  return normalized.length > 4 ? `${normalized.slice(0, 4)}-${normalized.slice(4)}` : normalized;
}

/** `true` when the input can be sent: right length, no characters outside letters and digits. */
export function isCodeComplete(input: string): boolean {
  return /^[A-Z0-9]+$/.test(normalizeCode(input)) && normalizeCode(input).length === CODE_LENGTH;
}

/** Cookie options for the device token: httpOnly, SameSite=Lax, 400 days, Secure on HTTPS. */
export function kioskCookieOptions(secure: boolean) {
  return {
    httpOnly: true,
    secure,
    sameSite: "lax" as const,
    path: "/",
    maxAge: KIOSK_COOKIE_MAX_AGE_SECONDS,
  };
}

/** Whether the browser reached the site over HTTPS (proxy header first, then the URL). */
export function isSecureRequest(headers: Headers, url: string): boolean {
  const forwarded = headers.get("x-forwarded-proto")?.split(",")[0]?.trim();
  if (forwarded) return forwarded === "https";
  return new URL(url).protocol === "https:";
}

/**
 * The value the backend's rate limiter counts: the last `X-Forwarded-For` entry, i.e. what the
 * nearest trusted proxy appended and the client cannot forge. `null` when there is none.
 */
export function clientAddress(headers: Headers): string | null {
  const last = headers.get("x-forwarded-for")?.split(",").at(-1)?.trim();
  return last || null;
}

export type KioskIdentity = {
  kioskId: string;
  name: string;
  tenantId: string;
  tenantSlug: string;
  tenantName: string;
};

export type KioskStatus =
  | { kind: "paired"; identity: KioskIdentity }
  /** No cookie, or the backend rejected the token (revoked device, archived flat). */
  | { kind: "unpaired" }
  /** The backend could not be asked; the device may still be fine. */
  | { kind: "unavailable" };

type KioskMeBody = {
  kiosk_id: string;
  name: string;
  tenant_id: string;
  tenant_slug: string;
  tenant_name: string;
};

function isKioskMe(value: unknown): value is KioskMeBody {
  if (typeof value !== "object" || value === null) return false;
  const body = value as Record<string, unknown>;
  return ["kiosk_id", "name", "tenant_id", "tenant_slug", "tenant_name"].every(
    (key) => typeof body[key] === "string",
  );
}

/** Classifies the answer of `GET /api/v1/kiosk/me` (K4: 401 means "show the pairing page"). */
export async function classifyKioskMe(response: Response): Promise<KioskStatus> {
  if (response.status === 401) return { kind: "unpaired" };
  if (!response.ok) return { kind: "unavailable" };
  const body: unknown = await response.json().catch(() => null);
  if (!isKioskMe(body)) return { kind: "unavailable" };
  return {
    kind: "paired",
    identity: {
      kioskId: body.kiosk_id,
      name: body.name,
      tenantId: body.tenant_id,
      tenantSlug: body.tenant_slug,
      tenantName: body.tenant_name,
    },
  };
}

/**
 * Asks the backend who the device is. `token` is the `flur_kiosk` cookie value; without one the
 * device is unpaired without a request. Network failures are `unavailable`, never `unpaired`.
 */
export async function fetchKioskStatus(
  token: string | undefined,
  apiBase: string,
  fetchImpl: typeof fetch = fetch,
): Promise<KioskStatus> {
  if (!token) return { kind: "unpaired" };
  const path = backendPath(["v1", "kiosk", "me"]);
  if (!path) return { kind: "unavailable" };
  try {
    const response = await fetchImpl(`${apiBase.replace(/\/$/, "")}${path}`, {
      headers: { authorization: `Device ${token}` },
      cache: "no-store",
    });
    return await classifyKioskMe(response);
  } catch {
    return { kind: "unavailable" };
  }
}
