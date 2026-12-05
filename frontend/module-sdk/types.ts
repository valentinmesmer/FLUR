// SPDX-License-Identifier: MIT
import type { LucideIcon } from "lucide-react";
import type { ComponentType } from "react";
import type { components } from "@/lib/api/schema";

/** A module configuration: a JSON object (the same object the YAML tab edits). */
export type ModuleConfig = Record<string, unknown>;

/** Nested message catalog of a module (`modules/<type>/messages/<locale>.json`). */
export type ModuleMessages = { [key: string]: string | ModuleMessages };

/** JSON Schema (draft-07) of a module configuration, as served by `GET /module-types`. */
export type ConfigSchema = Record<string, unknown>;

/**
 * A module instance as the API presents it (`GET /tenants/{t}/instances`). `config` is always
 * migrated to the module's current `config_version`.
 */
export interface ModuleInstance<C extends ModuleConfig = ModuleConfig>
  extends Omit<components["schemas"]["InstanceDto"], "config"> {
  config: C;
}

/**
 * Size of a widget on the home screen, `<width>x<height>` in grid cells (`1x1` to `4x2`, see `TILE_SIZES`
 * in `components/ui/tile-sizes.ts`). The size picks the layout and with it the detail (concept: tiles.md).
 */
export type TileSize = components["schemas"]["Size"];

/** Props of the detail view: the module opened in full, after a tap on a widget. */
export interface WidgetProps<C extends ModuleConfig = ModuleConfig> {
  instance: ModuleInstance<C>;
}

/**
 * Props of the home-screen tile. One component serves every size: it returns the UI kit's `Tile`
 * with its content and never reads the size (rule TL1, concept: tiles.md).
 */
export interface TileProps<C extends ModuleConfig = ModuleConfig> {
  instance: ModuleInstance<C>;
}

/** One validation problem of a save or dry run, path relative to the config root (`tasks[3].key`). */
export interface ConfigFieldError {
  path: string;
  /** Stable code (`duplicate`, `unknown_field`, `required`, ... or a module code). */
  code: string;
}

/**
 * Calls to the module's helper endpoints (`/tenants/{t}/module-types/{type}/helpers/...`, tenant
 * admins only), e.g. a station search in the config form. Rejects with `ApiError`.
 */
export interface ConfigHelpers {
  get<T>(path: string): Promise<T>;
  post<T>(path: string, body?: unknown): Promise<T>;
}

/** Props of a module's custom config form. It edits the same object as the YAML tab. */
export interface ConfigFormProps<C extends ModuleConfig = ModuleConfig> {
  /** The instance being configured; it exists (with its secrets) before it is configured. */
  instanceId: string;
  value: C;
  /** Replace the whole configuration (never mutate `value`). */
  onChange: (next: C) => void;
  schema: ConfigSchema;
  /** Server problems of the last save or check; show them next to the fields they name. */
  errors: readonly ConfigFieldError[];
  helpers: ConfigHelpers;
  disabled?: boolean;
}

/** Loads one message catalog; the bundler needs a static path, e.g. `() => import("./messages/de.json")`. */
export type MessagesLoader = () => Promise<{ default: ModuleMessages }>;

/** Declaration of a module on the frontend (`defineModule`). */
export interface ModuleDefinition<C extends ModuleConfig = ModuleConfig> {
  /** Module type; equals the backend `Module::TYPE` (`mvg`). Lower case letters, digits, `-`, `_`. */
  type: string;
  /** Icon of the module (a `lucide-react` icon), shown in pickers and lists. */
  icon: LucideIcon;
  /** The sizes the tile is offered in, at least one (rule TL10); the view editor offers exactly these. */
  sizes: readonly TileSize[];
  /** The home-screen tile: a tap opens the `Widget`; its only controls are `TileToggle`s (TL17). */
  Tile: ComponentType<TileProps<C>>;
  /** The detail view: what a tap on any size opens. */
  Widget: ComponentType<WidgetProps<C>>;
  /** Optional form for the config editor; without it a form is generated from the JSON Schema. */
  ConfigForm?: ComponentType<ConfigFormProps<C>>;
  /** One loader per locale; `de` is required (reference locale). */
  messages: { de: MessagesLoader } & Partial<Record<string, MessagesLoader>>;
}

/** A module as stored in the registry (config type erased). */
export type RegisteredModule = ModuleDefinition<ModuleConfig>;

/**
 * Request/response schemas from the generated backend OpenAPI types (including module routes).
 * Modules type `useInstanceQuery<ApiSchemas["<Schema>"]>(…)` with these instead of
 * importing `@/lib/api/schema` directly (modules may import only the SDK and `components/ui`).
 */
export type ApiSchemas = components["schemas"];
