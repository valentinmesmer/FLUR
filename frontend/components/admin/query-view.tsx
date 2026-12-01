// SPDX-License-Identifier: MIT
"use client";

import type { UseQueryResult } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { ErrorState, SkeletonText, StaleNotice } from "@/components/ui";
import { useErrorMessage } from "@/lib/api/use-error-message";

/**
 * Loading, error and stale states of one query. Loading shows a layout-matching skeleton (delayed
 * by the Skeleton itself), an error without data shows what happened with a retry, and data that
 * could not be refreshed stays visible with a stale notice.
 */
export function QueryView<T>({
  query,
  children,
}: {
  query: UseQueryResult<T, unknown>;
  children: (data: T) => ReactNode;
}) {
  const message = useErrorMessage();
  if (query.data === undefined) {
    if (query.isError) {
      return <ErrorState message={message(query.error)} onRetry={() => void query.refetch()} />;
    }
    return <SkeletonText lines={4} />;
  }
  return (
    <div className="flex flex-col gap-4">
      {query.isError ? <StaleNotice /> : null}
      {children(query.data)}
    </div>
  );
}

/**
 * Props that feed a `DataTable` from one query: loading, error without data, and stale data with
 * a failed refresh. `pick` selects the rows (the items of a page, or the array itself).
 */
export function tableState<T, R>(
  query: UseQueryResult<T, unknown>,
  pick: (data: T) => R[],
  message: (error: unknown) => string,
) {
  const rows = query.data === undefined ? undefined : pick(query.data);
  return {
    rows,
    loading: query.isPending,
    error: query.isError && query.data === undefined,
    errorMessage: query.isError ? message(query.error) : "",
    stale: query.isError && query.data !== undefined,
    onRetry: () => void query.refetch(),
  };
}
