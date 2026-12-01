// SPDX-License-Identifier: MIT
"use client";

import { useMemo } from "react";
import { useModuleHost } from "./context";
import { helperUrl, jsonRequest } from "./request";
import type { ConfigHelpers } from "./types";

/** Helper endpoints of the host's module type; tenant admins only (used by custom config forms). */
export function useConfigHelpers(): ConfigHelpers {
  const { tenantId, moduleType } = useModuleHost();
  return useMemo(
    () => ({
      get: (path) => jsonRequest("GET", helperUrl(tenantId, moduleType, path)),
      post: (path, body) => jsonRequest("POST", helperUrl(tenantId, moduleType, path), body ?? {}),
    }),
    [tenantId, moduleType],
  );
}
