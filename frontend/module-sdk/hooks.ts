// SPDX-License-Identifier: MIT
"use client";

import {
  type QueryKey,
  type UseMutationOptions,
  type UseQueryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { useLocale, useTimeZone, useTranslations } from "next-intl";
import { useEffect, useMemo, useState } from "react";
import type { ApiError } from "@/lib/api/errors";
import { useErrorMessage } from "@/lib/api/use-error-message";
import { createFormatter, type Formatter } from "@/lib/format";
import { STALE_TIME } from "@/lib/query";
import { queryKeys } from "@/lib/realtime/keys";
import { useModuleHost } from "./context";
import { type HttpMethod, instanceUrl, jsonRequest } from "./request";
import type { ModuleInstance } from "./types";

/** Interval of the fallback poll while the realtime stream is unavailable (RT4). */
export const FALLBACK_POLL_MS = 60_000;

export interface InstanceQueryOptions<TData, TSelected = TData>
  extends Pick<
    UseQueryOptions<TData, ApiError, TSelected>,
    "enabled" | "select" | "placeholderData" | "retry"
  > {
  /** Defaults to 0: live data is always stale, realtime events keep it fresh. */
  staleTime?: number;
  /** Fallback poll; defaults to 60 s while the page is visible. `false` disables it. */
  refetchInterval?: number | false;
}

/**
 * `GET /tenants/{t}/instances/{id}{path}` as a TanStack query with key
 * `[tenantId, "instance", instanceId, path]`. Realtime events (`instance.data_changed`) and
 * mutations of the same instance invalidate it. `path` includes the query string
 * (`/departures?limit=3`). Fails with `ApiError`.
 *
 * @example
 * const departures = useInstanceQuery<Departure[]>(instance, "/departures");
 */
export function useInstanceQuery<TData, TSelected = TData>(
  instance: Pick<ModuleInstance, "id">,
  path: string,
  options: InstanceQueryOptions<TData, TSelected> = {},
) {
  const { tenantId } = useModuleHost();
  const { staleTime = STALE_TIME.live, refetchInterval = FALLBACK_POLL_MS, ...rest } = options;
  return useQuery<TData, ApiError, TSelected>({
    queryKey: queryKeys.instance(tenantId, instance.id, path),
    queryFn: ({ signal }) =>
      jsonRequest<TData>("GET", instanceUrl(tenantId, instance.id, path), undefined, signal),
    staleTime,
    refetchInterval,
    refetchIntervalInBackground: false,
    ...rest,
  });
}

export interface OptimisticUpdate<TData, TVariables> {
  /** Path of the query to update (as passed to `useInstanceQuery`). */
  path: string;
  /** New cached value; the previous one is restored when the request fails. */
  update: (current: TData | undefined, variables: TVariables) => TData | undefined;
}

export interface InstanceMutationOptions<TData, TVariables, TCached = unknown>
  extends Pick<UseMutationOptions<TData, ApiError, TVariables>, "onSuccess" | "onError" | "retry"> {
  /** HTTP method; defaults to `POST`. */
  method?: Exclude<HttpMethod, "GET">;
  /** Applies the change to the cache before the answer arrives; rolls back on error. */
  optimistic?: OptimisticUpdate<TCached, TVariables>;
}

/**
 * Write request to `/tenants/{t}/instances/{id}{path}`. The variables are sent as the JSON body;
 * `path` may depend on them (`(v) => \`/assignments/${v.id}/complete\``). Afterwards all queries of
 * the instance are invalidated. Errors are `ApiError`: translate with `useErrorMessage`.
 *
 * @example
 * const complete = useInstanceMutation<void, { id: string }>(instance, (v) => `/assignments/${v.id}/complete`);
 */
export function useInstanceMutation<TData = unknown, TVariables = void, TCached = unknown>(
  instance: Pick<ModuleInstance, "id">,
  path: string | ((variables: TVariables) => string),
  options: InstanceMutationOptions<TData, TVariables, TCached> = {},
) {
  const { tenantId } = useModuleHost();
  const queryClient = useQueryClient();
  const { method = "POST", optimistic, ...rest } = options;
  const instanceKey = queryKeys.instance(tenantId, instance.id);
  return useMutation<TData, ApiError, TVariables, { key: QueryKey; previous: unknown } | undefined>(
    {
      mutationFn: (variables) =>
        jsonRequest<TData>(
          method,
          instanceUrl(tenantId, instance.id, typeof path === "function" ? path(variables) : path),
          variables === undefined ? undefined : variables,
        ),
      onMutate: async (variables) => {
        if (!optimistic) return undefined;
        const key = queryKeys.instance(tenantId, instance.id, optimistic.path);
        await queryClient.cancelQueries({ queryKey: key });
        const previous = queryClient.getQueryData(key);
        queryClient.setQueryData(key, (current: TCached | undefined) =>
          optimistic.update(current, variables),
        );
        return { key, previous };
      },
      onError: (error, variables, onMutateResult, context) => {
        if (onMutateResult) queryClient.setQueryData(onMutateResult.key, onMutateResult.previous);
        rest.onError?.(error, variables, undefined, context);
      },
      onSuccess: rest.onSuccess,
      retry: rest.retry,
      onSettled: () => queryClient.invalidateQueries({ queryKey: instanceKey }),
    },
  );
}

/**
 * Translations of the module's own catalog (`modules/<type>/messages/<locale>.json`), scoped to
 * the module type of the surrounding host.
 */
export function useModuleTranslations() {
  const { moduleType } = useModuleHost();
  return useTranslations(`modules.${moduleType}`);
}

/**
 * Translates an `ApiError` code: the module catalog first (`modules.<type>.errors.<code>` for the
 * module's own `<type>_*` codes), then the core `errors` catalog, then "unknown".
 */
export function useModuleErrorMessage(): (error: unknown) => string {
  const { moduleType } = useModuleHost();
  const own = useTranslations(`modules.${moduleType}.errors`);
  const core = useErrorMessage();
  return (error) => {
    const code = (error as { code?: unknown } | null)?.code;
    return typeof code === "string" && own.has(code) ? own(code) : core(error);
  };
}

/** Date, time and number formatting in the active locale and the tenant's time zone. */
export function useFormat(): Formatter {
  const host = useModuleHost();
  const locale = useLocale();
  const fallbackZone = useTimeZone();
  const timeZone = host.timeZone ?? fallbackZone;
  return useMemo(() => createFormatter({ locale, timeZone }), [locale, timeZone]);
}

/**
 * The current instant, re-rendered at every full second or minute (aligned to the tick, so a
 * clock never shows a stale second). `Date.now()` based, so tests control it with fake timers.
 */
export function useNow(precision: "second" | "minute" = "second"): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const period = precision === "second" ? 1000 : 60_000;
    let timer: ReturnType<typeof setTimeout>;
    const schedule = () => {
      const current = Date.now();
      timer = setTimeout(
        () => {
          setNow(new Date());
          schedule();
        },
        period - (current % period),
      );
    };
    setNow(new Date());
    schedule();
    return () => clearTimeout(timer);
  }, [precision]);
  return now;
}
