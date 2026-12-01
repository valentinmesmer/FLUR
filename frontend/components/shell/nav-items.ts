// SPDX-License-Identifier: MIT
import {
  Activity,
  Blocks,
  Building,
  Building2,
  House,
  LayoutDashboard,
  LayoutGrid,
  type LucideIcon,
  ScrollText,
  Settings,
  ShieldCheck,
  TabletSmartphone,
  UserCog,
  UserRound,
  Users,
  UsersRound,
} from "lucide-react";

/** One navigation link; `labelKey` is a full message path (e.g. `shell.nav.today`). */
export interface NavLink {
  href: string;
  labelKey: string;
  icon: LucideIcon;
  current: boolean;
}

/** A titled group of links; `titleKey` is a full message path. */
export interface NavGroup {
  titleKey?: string;
  links: NavLink[];
}

/**
 * The navigation of one area (a flat, the platform, the flat list). The sidebar shows `sections`;
 * the phone shows the areas as `tabs` at the bottom and the pages of the open area as `strip`
 * below the top bar (empty when the area has no sub-pages).
 */
export interface NavModel {
  /** The top of the sidebar: the flat switcher inside a flat, the wordmark elsewhere. */
  header: "flat" | "wordmark";
  sections: NavGroup[];
  tabs: NavLink[];
  strip: NavLink[];
}

export interface NavContext {
  pathname: string;
  /** Slug of the open flat; undefined outside `/t/[slug]`. */
  slug?: string;
  /** May administer the open flat. */
  tenantAdmin: boolean;
  /** Platform admin. */
  globalAdmin?: boolean;
}

function isUnder(pathname: string, href: string): boolean {
  return pathname === href || pathname.startsWith(`${href}/`);
}

export function isUnderPath(pathname: string, href: string): boolean {
  return isUnder(pathname, href);
}

/** Sections of the flat administration: URL segment under `/t/[slug]/admin`, `admin.layout` key, icon. */
export const TENANT_ADMIN_SECTIONS = [
  { path: "general", key: "general", icon: Settings },
  { path: "members", key: "members", icon: UserCog },
  { path: "residents", key: "residents", icon: Users },
  { path: "kiosks", key: "kiosks", icon: TabletSmartphone },
  { path: "modules", key: "modules", icon: Blocks },
  { path: "view", key: "view", icon: LayoutDashboard },
  { path: "audit", key: "audit", icon: ScrollText },
] as const;

/** Sections of the platform administration: URL segment under `/admin`, `platform.layout` key, icon. */
export const PLATFORM_SECTIONS = [
  { path: "tenants", key: "tenants", icon: Building },
  { path: "users", key: "users", icon: UsersRound },
  { path: "module-types", key: "modules", icon: Blocks },
  { path: "audit", key: "audit", icon: ScrollText },
  { path: "system", key: "system", icon: Activity },
] as const;

function sectionLinks(
  base: string,
  namespace: string,
  list: readonly { path: string; key: string; icon: LucideIcon }[],
  pathname: string,
): NavLink[] {
  return list.map(({ path, key, icon }) => ({
    href: `${base}/${path}`,
    labelKey: `${namespace}.${key}`,
    icon,
    current: isUnder(pathname, `${base}/${path}`),
  }));
}

/**
 * The navigation of the area the user is in (design-system.md › Navigation). Every area lists only
 * its own pages; other areas are one link each.
 */
export function navModel({
  pathname,
  slug,
  tenantAdmin,
  globalAdmin = false,
}: NavContext): NavModel {
  const flats: NavLink = {
    href: "/me",
    labelKey: "shell.nav.flats",
    icon: Building2,
    current: pathname === "/me",
  };
  const platform: NavLink = {
    href: "/admin/tenants",
    labelKey: "shell.nav.platform",
    icon: ShieldCheck,
    current: isUnder(pathname, "/admin"),
  };

  if (slug) {
    const base = `/t/${slug}`;
    const inAdmin = isUnder(pathname, `${base}/admin`);
    const flat: NavLink[] = [
      { href: base, labelKey: "shell.nav.today", icon: House, current: pathname === base },
      {
        href: `${base}/m`,
        labelKey: "shell.nav.modules",
        icon: LayoutGrid,
        current: isUnder(pathname, `${base}/m`),
      },
      {
        href: `${base}/profile`,
        labelKey: "shell.nav.profile",
        icon: UserRound,
        current: isUnder(pathname, `${base}/profile`),
      },
    ];
    const adminLinks = tenantAdmin
      ? sectionLinks(`${base}/admin`, "admin.layout", TENANT_ADMIN_SECTIONS, pathname)
      : [];
    const adminTab: NavLink = {
      href: `${base}/admin/general`,
      labelKey: "shell.nav.admin",
      icon: Settings,
      current: inAdmin,
    };
    const elsewhere = globalAdmin ? [platform] : [];
    return {
      header: "flat",
      sections: [
        { titleKey: "shell.nav.flat", links: flat },
        { titleKey: "admin.layout.label", links: adminLinks },
        { links: elsewhere },
      ],
      tabs: [...flat, ...(tenantAdmin ? [adminTab] : [])],
      strip: inAdmin ? adminLinks : [],
    };
  }

  if (globalAdmin && isUnder(pathname, "/admin")) {
    const sections = sectionLinks("/admin", "platform.layout", PLATFORM_SECTIONS, pathname);
    return {
      header: "wordmark",
      sections: [{ titleKey: "platform.layout.label", links: sections }, { links: [flats] }],
      tabs: [flats, platform],
      strip: sections,
    };
  }

  const links = globalAdmin ? [flats, platform] : [flats];
  return { header: "wordmark", sections: [{ links }], tabs: links, strip: [] };
}
