// SPDX-License-Identifier: MIT
"use client";

import { ArrowDown, ArrowUp, ChevronLeft, ChevronRight } from "lucide-react";
import { useTranslations } from "next-intl";
import type { ReactNode } from "react";
import { cn } from "./cn";
import { Icon } from "./icon";
import { IconButton } from "./icon-button";
import { useInPanel } from "./panel";
import { Skeleton } from "./skeleton";
import { EmptyState, ErrorState, StaleNotice } from "./states";

export interface DataTableColumn<T> {
  id: string;
  /** Column header text. */
  header: string;
  cell: (row: T) => ReactNode;
  align?: "start" | "end";
  /** The server sorts; clicking calls `onSortChange`. */
  sortable?: boolean;
  /** The row's buttons: on the phone a row of actions at the bottom of the entry, without label. */
  actions?: boolean;
}

export interface DataTableSort {
  columnId: string;
  direction: "asc" | "desc";
}

export interface DataTablePagination {
  /** 1-based. */
  page: number;
  pageSize: number;
  total: number;
  onPageChange: (page: number) => void;
}

export interface DataTableProps<T> {
  /** Accessible name of the table. */
  label: string;
  columns: readonly DataTableColumn<T>[];
  /** Current page of rows, already sorted and paginated by the server. */
  rows: readonly T[] | undefined;
  getRowId: (row: T) => string;
  loading?: boolean;
  /** True when the last request failed. */
  error?: boolean;
  errorMessage: string;
  onRetry?: () => void;
  /** Rows are shown but possibly outdated. */
  stale?: boolean;
  emptyMessage: string;
  emptyAction?: ReactNode;
  pagination?: DataTablePagination;
  sort?: DataTableSort;
  onSortChange?: (sort: DataTableSort) => void;
  className?: string;
}

const SKELETON_ROWS = 5;

/**
 * Admin list with server-side pagination and sorting: the client never sorts or filters rows.
 * Covers the four data states (loading, empty, error, stale).
 */
export function DataTable<T>({
  label,
  columns,
  rows,
  getRowId,
  loading = false,
  error = false,
  errorMessage,
  onRetry,
  stale = false,
  emptyMessage,
  emptyAction,
  pagination,
  sort,
  onSortChange,
  className,
}: DataTableProps<T>) {
  const t = useTranslations("ui.dataTable");
  const inPanel = useInPanel();
  const [primary, ...rest] = columns;
  const meta = rest.filter((column) => !column.actions);
  const actions = rest.filter((column) => column.actions);
  const showLoading = loading && !error && (!rows || rows.length === 0);
  const showError = error;
  const showEmpty = !showLoading && !showError && rows !== undefined && rows.length === 0;
  const pageCount = pagination ? Math.max(1, Math.ceil(pagination.total / pagination.pageSize)) : 1;

  function toggleSort(columnId: string) {
    if (!onSortChange) return;
    const direction = sort?.columnId === columnId && sort.direction === "asc" ? "desc" : "asc";
    onSortChange({ columnId, direction });
  }

  return (
    <div className={cn("flex flex-col gap-2", className)}>
      {stale && !showError ? <StaleNotice /> : null}
      <div
        className={cn("bg-surface", !inPanel && "rounded-md border border-border")}
        aria-busy={loading || undefined}
      >
        {showError ? (
          <div className="px-4">
            <ErrorState message={errorMessage} onRetry={onRetry} />
          </div>
        ) : showEmpty ? (
          <div className="px-4">
            <EmptyState message={emptyMessage} action={emptyAction} />
          </div>
        ) : (
          <>
            <ul
              // biome-ignore lint/a11y/noRedundantRoles: restores list semantics where list-style is removed
              role="list"
              aria-label={label}
              className="flex flex-col divide-y divide-border sm:hidden"
            >
              {showLoading
                ? Array.from({ length: pagination?.pageSize ?? SKELETON_ROWS }, (_, row) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: static placeholder rows
                    <li key={row} className="px-4 py-3">
                      <Skeleton className="h-5 w-full" />
                    </li>
                  ))
                : (rows ?? []).map((row) => (
                    <li key={getRowId(row)} className="flex flex-col gap-3 px-4 py-4">
                      {primary ? (
                        <div className="min-w-0 text-md text-text">{primary.cell(row)}</div>
                      ) : null}
                      {meta.length > 0 ? (
                        <dl className="flex flex-col gap-2">
                          {meta.map((column) => (
                            <div
                              key={column.id}
                              className="flex min-h-6 items-center justify-between gap-4"
                            >
                              <dt className="shrink-0 text-sm text-text-muted">{column.header}</dt>
                              <dd className="flex min-w-0 justify-end text-right text-sm text-text">
                                {column.cell(row)}
                              </dd>
                            </div>
                          ))}
                        </dl>
                      ) : null}
                      {actions.map((column) => (
                        <div
                          key={column.id}
                          className="flex flex-wrap items-center justify-end gap-2 border-t border-border pt-3"
                        >
                          {column.cell(row)}
                        </div>
                      ))}
                    </li>
                  ))}
            </ul>
            {/* biome-ignore lint/a11y/noNoninteractiveTabindex: scrollable region must be keyboard reachable */}
            <section aria-label={label} tabIndex={0} className="hidden overflow-x-auto sm:block">
              <table className="w-full border-collapse text-left text-sm">
                <caption className="sr-only">{label}</caption>
                <thead>
                  <tr>
                    {columns.map((column) => {
                      const active = sort?.columnId === column.id;
                      const ariaSort = active
                        ? sort.direction === "asc"
                          ? "ascending"
                          : "descending"
                        : undefined;
                      return (
                        <th
                          key={column.id}
                          scope="col"
                          aria-sort={column.sortable ? (ariaSort ?? "none") : undefined}
                          className={cn(
                            "px-4 py-3 font-semibold text-text-muted",
                            column.align === "end" && "text-right",
                          )}
                        >
                          {column.sortable && onSortChange ? (
                            <button
                              type="button"
                              onClick={() => toggleSort(column.id)}
                              aria-label={t(
                                active && sort.direction === "asc"
                                  ? "sortDescending"
                                  : "sortAscending",
                                { column: column.header },
                              )}
                              className="inline-flex items-center gap-1 rounded-sm font-semibold text-text-muted hover:text-text"
                            >
                              {column.header}
                              {active ? (
                                <Icon icon={sort.direction === "asc" ? ArrowUp : ArrowDown} small />
                              ) : null}
                            </button>
                          ) : (
                            column.header
                          )}
                        </th>
                      );
                    })}
                  </tr>
                </thead>
                <tbody>
                  {showLoading
                    ? Array.from({ length: pagination?.pageSize ?? SKELETON_ROWS }, (_, row) => (
                        // biome-ignore lint/suspicious/noArrayIndexKey: static placeholder rows
                        <tr key={row} className="border-t border-border">
                          {columns.map((column) => (
                            <td key={column.id} className="px-4 py-3">
                              <Skeleton className="h-5 w-full" />
                            </td>
                          ))}
                        </tr>
                      ))
                    : (rows ?? []).map((row) => (
                        <tr key={getRowId(row)} className="border-t border-border">
                          {columns.map((column) => (
                            <td
                              key={column.id}
                              className={cn(
                                "px-4 py-3 align-middle text-text",
                                column.align === "end" && "text-right tabular-nums",
                              )}
                            >
                              {column.cell(row)}
                            </td>
                          ))}
                        </tr>
                      ))}
                </tbody>
              </table>
            </section>
          </>
        )}
        {pagination && !showError && !showEmpty ? (
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border px-4 py-2 text-sm text-text-muted">
            <span className="tabular-nums">
              {t("range", {
                from: (pagination.page - 1) * pagination.pageSize + 1,
                to: Math.min(pagination.page * pagination.pageSize, pagination.total),
                total: pagination.total,
              })}
            </span>
            <div className="flex items-center gap-2">
              <span className="tabular-nums">
                {t("page", { page: pagination.page, pages: pageCount })}
              </span>
              <IconButton
                label={t("previous")}
                disabled={pagination.page <= 1}
                onClick={() => pagination.onPageChange(pagination.page - 1)}
              >
                <Icon icon={ChevronLeft} />
              </IconButton>
              <IconButton
                label={t("next")}
                disabled={pagination.page >= pageCount}
                onClick={() => pagination.onPageChange(pagination.page + 1)}
              >
                <Icon icon={ChevronRight} />
              </IconButton>
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
