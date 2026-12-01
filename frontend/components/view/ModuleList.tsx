// SPDX-License-Identifier: MIT
"use client";

import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { useCurrentTenant } from "@/components/shell/tenant-context";
import {
  EmptyState,
  ErrorState,
  NavGroups,
  PageHeader,
  Skeleton,
  SkeletonText,
  StaleNotice,
} from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { useRealtime } from "@/lib/realtime";
import { useInstances } from "./queries";
import { moduleOf } from "./view-model";

/** `/t/[slug]/m`: the enabled module instances of the flat; each row opens the module's page. */
export function ModuleList() {
  const t = useTranslations("views.modules");
  const membership = useCurrentTenant();
  const message = useErrorMessage();
  useRealtime(membership.tenant_id);
  const instances = useInstances(membership.tenant_id);

  let body: ReactNode;
  if (instances.isError && !instances.data) {
    body = <ErrorState message={message(instances.error)} onRetry={() => instances.refetch()} />;
  } else if (!instances.data) {
    body = (
      <div aria-busy="true" className="flex flex-col gap-4">
        <Skeleton className="h-control" />
        <SkeletonText lines={3} />
      </div>
    );
  } else {
    const usable = instances.data.flatMap((instance) => {
      const module = moduleOf(instance);
      return module ? [{ instance, module }] : [];
    });
    body =
      usable.length === 0 ? (
        <EmptyState message={t("empty")} />
      ) : (
        <NavGroups
          sections={[
            {
              items: usable.map(({ instance, module }) => ({
                href: `/t/${membership.slug}/m/${instance.id}`,
                label: instance.name,
                icon: module.icon,
              })),
            },
          ]}
        />
      );
  }

  return (
    <div className="flex flex-col gap-6">
      <PageHeader title={t("title")} />
      {instances.isRefetchError ? <StaleNotice /> : null}
      {body}
    </div>
  );
}
