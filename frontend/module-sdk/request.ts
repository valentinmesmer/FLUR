// SPDX-License-Identifier: MIT
import { BFF_PREFIX } from "@/lib/api/client";
import { toApiError } from "@/lib/api/errors";

export type HttpMethod = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

/** `path` is relative to the instance (`/departures?limit=3`), empty or starting with `/`. */
export function assertModulePath(path: string): void {
  if (path !== "" && !path.startsWith("/"))
    throw new Error(`Module path must start with "/": ${path}`);
  const pathname = path.split("?")[0] ?? "";
  if (pathname.split("/").some((segment) => segment === "." || segment === "..")) {
    throw new Error(`Module path must not contain "." or "..": ${path}`);
  }
}

/** Base URL of an instance's module routes below the BFF. */
export function instanceUrl(tenantId: string, instanceId: string, path = ""): string {
  assertModulePath(path);
  return `${BFF_PREFIX}/v1/tenants/${encodeURIComponent(tenantId)}/instances/${encodeURIComponent(instanceId)}${path}`;
}

/** Base URL of a module type's helper endpoints (tenant admins). */
export function helperUrl(tenantId: string, moduleType: string, path = ""): string {
  assertModulePath(path);
  return `${BFF_PREFIX}/v1/tenants/${encodeURIComponent(tenantId)}/module-types/${encodeURIComponent(moduleType)}/helpers${path}`;
}

/** JSON request through the BFF; rejects with `ApiError` (problem JSON) on any non-2xx answer. */
export async function jsonRequest<T>(
  method: HttpMethod,
  url: string,
  body?: unknown,
  signal?: AbortSignal,
): Promise<T> {
  const hasBody = body !== undefined && method !== "GET";
  const response = await fetch(url, {
    method,
    headers: hasBody
      ? { "content-type": "application/json", accept: "application/json" }
      : { accept: "application/json" },
    body: hasBody ? JSON.stringify(body) : undefined,
    signal,
    credentials: "same-origin",
  });
  if (!response.ok) {
    throw toApiError(response.status, await response.json().catch(() => null));
  }
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  return (text === "" ? undefined : JSON.parse(text)) as T;
}
