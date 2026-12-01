// SPDX-License-Identifier: MIT
import { TILE_SIZE_ORDER } from "@/components/ui";
import type { ModuleConfig, ModuleDefinition, RegisteredModule } from "./types";

const SIZES: readonly string[] = TILE_SIZE_ORDER;
const TYPE_PATTERN = /^[a-z][a-z0-9_-]{0,39}$/;

/**
 * Declares a module (`frontend/modules/<type>/index.ts`, default export) and checks the
 * declaration. The registry (`frontend/modules/registry.ts`) is the only list of modules.
 *
 * @example
 * export default defineModule({ type: "clock", icon: Clock, sizes: ["1x1", "2x1"], Tile, Widget, messages: { de: () => import("./messages/de.json") } });
 */
export function defineModule<C extends ModuleConfig = ModuleConfig>(
  definition: ModuleDefinition<C>,
): RegisteredModule {
  if (!TYPE_PATTERN.test(definition.type)) {
    throw new Error(`Invalid module type "${definition.type}"`);
  }
  if (typeof definition.messages?.de !== "function") {
    throw new Error(`Module "${definition.type}" must provide a "de" message catalog`);
  }
  const { sizes } = definition;
  if (
    sizes.length === 0 ||
    new Set(sizes).size !== sizes.length ||
    !sizes.every((size) => SIZES.includes(size))
  ) {
    throw new Error(
      `Module "${definition.type}" must offer distinct sizes, at least one of ${SIZES.join(", ")}`,
    );
  }
  // The registry holds modules of different config types; each module's components only ever
  // receive instances of their own type, so erasing `C` here is sound.
  return Object.freeze(definition) as unknown as RegisteredModule;
}
