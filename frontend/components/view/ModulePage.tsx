// SPDX-License-Identifier: MIT
"use client";

import Link from "next/link";
import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { useCurrentTenant } from "@/components/shell/tenant-context";
import {
  buttonVariants,
  EmptyState,
  ErrorState,
  PageHeader,
  PanelHostTitle,
  Skeleton,
  SkeletonText,
  StaleNotice,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { useRealtime } from "@/lib/realtime";
import { ModuleHost } from "@/module-sdk";
import { useInstances, useTenantInfo } from "./queries";
import { moduleOf } from "./view-model";
import { WidgetBoundary } from "./WidgetBoundary";

/**
 * `/t/[slug]/m/[instanceId]`: one module's widget as a full page, with a link back to the
 * overview (the nav entry it belongs to). Unknown, disabled and unavailable instances get an explanation instead.
 */
export function ModulePage({ instanceId }: { instanceId: string }) {
  const t = useTranslations("views.module");
  const nav = useTranslations("shell.nav");
  const membership = useCurrentTenant();
  const tenantId = membership.tenant_id;
  const message = useErrorMessage();
  useRealtime(tenantId);
  const instances = useInstances(tenantId);
  const info = useTenantInfo(tenantId);
  const back = { href: `/t/${membership.slug}`, label: nav("overview") };

  const failed = [instances, info].find((query) => query.isError && !query.data);
  const stale = instances.isRefetchError || info.isRefetchError;

  const shell = (title: string, body: ReactNode) => (
    <div className="flex flex-col gap-6">
      <PageHeader title={title} back={back} />
      {stale ? <StaleNotice /> : null}
      {body}
    </div>
  );

  if (failed) {
    return shell(
      t("fallbackTitle"),
      <ErrorState
        message={message(failed.error)}
        onRetry={() => {
          for (const query of [instances, info]) if (query.isError) void query.refetch();
        }}
      />,
    );
  }
  if (!instances.data || !info.data) {
    return shell(
      t("fallbackTitle"),
      <div aria-busy="true" className="flex flex-col gap-4">
        <Skeleton className="h-control" />
        <SkeletonText lines={4} />
      </div>,
    );
  }
  const instance = instances.data.find((entry) => entry.id === instanceId);
  const module = instance ? moduleOf(instance) : undefined;
  if (!instance || !module) {
    return shell(
      t("fallbackTitle"),
      <EmptyState
        message={t("unavailable")}
        action={
          <Link href={back.href} className={buttonVariants({ variant: "secondary" })}>
            {nav("overview")}
          </Link>
        }
      />,
    );
  }
  const { Widget } = module;
  return shell(
    instance.name,
    <WidgetBoundary name={instance.name}>
      <ModuleHost
        tenantId={tenantId}
        actorKind="user"
        timeZone={info.data.timezone}
        moduleType={module.type}
      >
        <PanelHostTitle value={instance.name}>
          <Widget instance={instance} />
        </PanelHostTitle>
      </ModuleHost>
    </WidgetBoundary>,
  );
}
