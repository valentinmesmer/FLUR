// SPDX-License-Identifier: MIT
/**
 * Module SDK: the only FLUR code (besides `@/components/ui`) a module under `frontend/modules/`
 * may import. Frozen contract after T19; additive changes only (ADR-021: `useResidents`; the actor principle replaced `useCurrentResident` and `useIsTenantAdmin` by `useActor`).
 */

export { ApiError } from "@/lib/api/errors";
export { useErrorMessage } from "@/lib/api/use-error-message";
export { type ActorKind, ModuleHost, type ModuleHostProps } from "./context";
export { defineModule } from "./define";
export { useConfigHelpers } from "./helpers";
export {
  FALLBACK_POLL_MS,
  type InstanceMutationOptions,
  type InstanceQueryOptions,
  type OptimisticUpdate,
  useFormat,
  useInstanceMutation,
  useInstanceQuery,
  useModuleErrorMessage,
  useModuleTranslations,
  useNow,
} from "./hooks";
export { type Actor, type ResidentOption, useActor, useResidents } from "./tenant";
export type {
  ApiSchemas,
  ConfigFieldError,
  ConfigFormProps,
  ConfigHelpers,
  ConfigSchema,
  MessagesLoader,
  ModuleConfig,
  ModuleDefinition,
  ModuleInstance,
  ModuleMessages,
  RegisteredModule,
  TileProps,
  TileSize,
  WidgetProps,
} from "./types";
