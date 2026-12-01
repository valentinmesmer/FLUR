// SPDX-License-Identifier: MIT
"use client";

import { createContext, useContext } from "react";
import type { Membership } from "@/lib/session/me";

const TenantContext = createContext<Membership | null>(null);

export const TenantProvider = TenantContext.Provider;

/** The flat of the current `/t/[slug]` route (resolved from `/me` memberships). */
export function useCurrentTenant(): Membership {
  const tenant = useContext(TenantContext);
  if (!tenant) throw new Error("useCurrentTenant must be used inside a tenant route");
  return tenant;
}
