// SPDX-License-Identifier: MIT
import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import { INVITE_COOKIE, isInviteToken } from "@/lib/session/invite";
import { LAST_TENANT_COOKIE, parseLastTenant } from "@/lib/session/last-tenant";
import { signInUrl } from "@/lib/session/redirect";
import { getSession } from "@/lib/session/server";

/** Pending invitation first; signed out -> IdP; last flat -> `/t/[slug]`; otherwise `/me`. */
export default async function HomePage() {
  const jar = await cookies();
  const invite = jar.get(INVITE_COOKIE)?.value;
  const invitePath = isInviteToken(invite) ? `/invite/${invite}` : undefined;
  if (!(await getSession())) redirect(signInUrl(invitePath));
  if (invitePath) redirect(invitePath);
  const lastTenant = parseLastTenant(jar.get(LAST_TENANT_COOKIE)?.value);
  redirect(lastTenant ? `/t/${lastTenant}` : "/me");
}
