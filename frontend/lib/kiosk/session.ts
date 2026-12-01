// SPDX-License-Identifier: MIT
/**
 * Server-only: the kiosk's own session. `requireKiosk()` is what kiosk pages call first: an
 * unpaired device (no cookie, revoked, flat archived) is sent to the pairing page (K4).
 */
import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import {
  fetchKioskStatus,
  KIOSK_COOKIE,
  KIOSK_PAIR_PATH,
  type KioskIdentity,
  type KioskStatus,
} from "./pairing";

export function apiBaseUrl(): string {
  return (process.env.API_INTERNAL_URL ?? "http://localhost:8080").replace(/\/$/, "");
}

export async function getKioskStatus(): Promise<KioskStatus> {
  const token = (await cookies()).get(KIOSK_COOKIE)?.value;
  return fetchKioskStatus(token, apiBaseUrl());
}

/** The paired device, or a redirect to the pairing page. A backend outage is an error, not a redirect. */
export async function requireKiosk(): Promise<KioskIdentity> {
  const status = await getKioskStatus();
  if (status.kind === "unpaired") redirect(KIOSK_PAIR_PATH);
  if (status.kind === "unavailable") throw new Error("kiosk: backend unavailable");
  return status.identity;
}
