// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import { useCurrentTenant } from "@/components/shell/tenant-context";
import { canAdminister, useMe } from "@/lib/session/me";

/** Display name of a module type from its catalog (`meta.name`), else the type itself. */
export function useTypeMeta() {
  const t = useTranslations();
  return (type: string) => {
    const name = `modules.${type}.meta.name`;
    const description = `modules.${type}.meta.description`;
    return {
      name: t.has(name) ? t(name) : type,
      description: t.has(description) ? t(description) : undefined,
    };
  };
}

/** The flat and whether the caller may administer it (`undefined` while `/me` loads). */
export function useAdminTenant() {
  const membership = useCurrentTenant();
  const me = useMe();
  return {
    membership,
    tenantId: membership.tenant_id,
    isAdmin: me.data ? canAdminister(me.data, membership) : undefined,
  };
}

/** The way back from a page below "Module einrichten", named like the nav entry it returns to. */
export function useModulesBack(): { href: string; label: string } {
  const t = useTranslations("admin.layout");
  const { membership } = useAdminTenant();
  return { href: `/t/${membership.slug}/admin/modules`, label: t("modules") };
}

/** Text for a stable error `code` from the core `errors` catalog (unknown codes: generic text). */
export function useCodeMessage(): (code: string) => string {
  const t = useTranslations("errors");
  return (code) => (t.has(code) ? t(code) : t("unknown"));
}
