// SPDX-License-Identifier: MIT
"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useTranslations } from "next-intl";
import { type ReactNode, useEffect } from "react";
import {
  buttonVariants,
  EmptyState,
  ErrorState,
  type NavLinkItem,
  type NavSection,
  SectionStrip,
  Sidebar,
  Skeleton,
  SkeletonText,
  StaleNotice,
  TabBar,
  Wordmark,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import type { LegalLinks } from "@/lib/legal";
import { forgetTenant, rememberTenant } from "@/lib/session/last-tenant";
import { canAdminister, type Me, useMe } from "@/lib/session/me";
import { FlatSwitcher } from "./flat-switcher";
import { type NavGroup, type NavLink, navModel } from "./nav-items";
import { TenantProvider } from "./tenant-context";
import { UserMenu } from "./user-menu";
// Registers the browser's install offer as early as the app loads (it is fired only once).
import "@/lib/pwa/install-prompt";

export interface AppShellProps {
  /** Slug of the open flat (`/t/[slug]`); omit on `/me`. */
  tenantSlug?: string;
  /** The operator's imprint and privacy URLs (`legalLinks()`), linked in the account sheet. */
  legal: LegalLinks;
  children: ReactNode;
}

/**
 * The app frame. From 900 px a sidebar (flat switcher, the area's pages, account) and the page at
 * full width; below, a top bar (flat switcher, account), the area's sub-pages as a chip strip, the
 * page, and the areas as a tab bar at the bottom. Reads the caller from `/me` and shows loading,
 * error and "no flat yet" states itself.
 */
export function AppShell({ tenantSlug, legal, children }: AppShellProps) {
  const t = useTranslations("shell");
  const pathname = usePathname();
  const me = useMe();
  const message = useErrorMessage();

  const membership = me.data?.memberships.find((entry) => entry.slug === tenantSlug);
  const unknownTenant = Boolean(tenantSlug && me.data && !membership);

  useEffect(() => {
    if (membership) rememberTenant(membership.slug);
    else if (unknownTenant) forgetTenant();
  }, [membership, unknownTenant]);

  const nav = useShellNav(me.data, membership, pathname, legal);

  return (
    <div className="min-h-dvh bg-bg text-text md:flex">
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:m-2 focus:rounded-sm focus:border focus:border-border-strong focus:bg-surface focus:p-2"
      >
        {t("skipToContent")}
      </a>
      {nav?.sidebar}
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex h-14 items-center justify-between gap-3 border-b border-border bg-surface px-4 md:hidden">
          {membership && me.data ? (
            <FlatSwitcher current={membership} memberships={me.data.memberships} />
          ) : (
            <Link href="/" className="text-lg text-text" aria-label={t("home")}>
              <Wordmark />
            </Link>
          )}
          {me.data ? (
            <UserMenu user={me.data.user} globalAdmin={me.data.global_admin} legal={legal} />
          ) : null}
        </header>
        {nav?.strip}
        <main id="main" className="w-full min-w-0 flex-1 px-4 pt-6 pb-28 md:px-8 md:pt-8 md:pb-12">
          {me.isPending ? (
            <div aria-busy="true" className="flex flex-col gap-4">
              <Skeleton className="h-8 w-1/3" />
              <SkeletonText lines={4} />
            </div>
          ) : me.isError && !me.data ? (
            <ErrorState message={message(me.error)} onRetry={() => me.refetch()} />
          ) : me.data ? (
            <div className="flex flex-col gap-4">
              {me.isRefetchError ? <StaleNotice /> : null}
              {unknownTenant ? (
                <EmptyState
                  message={t("unknownTenant")}
                  action={
                    <Link href="/me" className={buttonVariants({ variant: "secondary" })}>
                      {t("toAccount")}
                    </Link>
                  }
                />
              ) : (
                <TenantProvider value={membership ?? null}>{children}</TenantProvider>
              )}
            </div>
          ) : null}
        </main>
      </div>
      {nav?.tabs}
    </div>
  );
}

/** Sidebar, chip strip and tab bar, all from the navigation model of the open area. */
function useShellNav(
  me: Me | undefined,
  membership: Me["memberships"][number] | undefined,
  pathname: string,
  legal: LegalLinks,
) {
  const t = useTranslations();
  const tShell = useTranslations("shell");
  if (!me) return null;
  const model = navModel({
    pathname,
    slug: membership?.slug,
    tenantAdmin: canAdminister(me, membership),
    globalAdmin: me.global_admin,
  });
  const item = (link: NavLink): NavLinkItem => ({
    href: link.href,
    label: t(link.labelKey),
    icon: link.icon,
    current: link.current,
  });
  const sections: NavSection[] = model.sections.map((group: NavGroup) => ({
    title: group.titleKey ? t(group.titleKey) : undefined,
    items: group.links.map(item),
  }));
  return {
    sidebar: (
      <Sidebar
        label={tShell("nav.label")}
        header={
          model.header === "flat" && membership ? (
            <FlatSwitcher current={membership} memberships={me.memberships} />
          ) : (
            <Link
              href="/"
              className="flex h-control items-center text-lg text-text"
              aria-label={tShell("home")}
            >
              <Wordmark />
            </Link>
          )
        }
        sections={sections}
        footer={
          <UserMenu user={me.user} globalAdmin={me.global_admin} legal={legal} variant="row" />
        }
      />
    ),
    strip: <SectionStrip label={tShell("nav.sections")} items={model.strip.map(item)} />,
    tabs:
      model.tabs.length > 1 ? (
        <TabBar label={tShell("nav.label")} items={model.tabs.map(item)} />
      ) : null,
  };
}
