// SPDX-License-Identifier: MIT
"use client";

import { createContext, type ReactNode, useContext, useMemo } from "react";

/** Who operates the screen: a signed-in person or a paired wall tablet (concept roles-and-permissions). */
export type ActorKind = "user" | "kiosk";

export interface ModuleHostValue {
  tenantId: string;
  /** Who operates this screen; `useActor` builds on it. */
  actorKind: ActorKind;
  /** IANA zone of the flat; formatting (`useFormat`) uses it instead of the browser zone. */
  timeZone?: string;
  moduleType: string;
}

const ModuleHostContext = createContext<ModuleHostValue | null>(null);

export interface ModuleHostProps extends ModuleHostValue {
  children: ReactNode;
}

/**
 * Tells module code which flat and module type it runs for. Rendered by the host surfaces
 * (dashboard, module page, config editor, kiosk) around every widget, page and config form;
 * module code never renders it. Tests of module components wrap them in it.
 */
export function ModuleHost({
  tenantId,
  actorKind,
  timeZone,
  moduleType,
  children,
}: ModuleHostProps) {
  const value = useMemo(
    () => ({ tenantId, actorKind, timeZone, moduleType }),
    [tenantId, actorKind, timeZone, moduleType],
  );
  return <ModuleHostContext.Provider value={value}>{children}</ModuleHostContext.Provider>;
}

/** The surrounding host; throws outside module code. */
export function useModuleHost(): ModuleHostValue {
  const host = useContext(ModuleHostContext);
  if (!host) throw new Error("Module SDK hooks must run inside <ModuleHost>.");
  return host;
}
