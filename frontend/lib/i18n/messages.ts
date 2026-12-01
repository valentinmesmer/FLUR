// SPDX-License-Identifier: MIT
import { findModule } from "@/modules/registry";
import { MESSAGE_AREAS } from "./config";

export type Messages = { [key: string]: string | Messages };

/** Loads one catalog; `a`/`b` are (locale, area) for core and (type, locale) for modules. */
type Importer = (a: string, b: string) => Promise<{ default: Messages }>;

const coreImporter: Importer = (locale, area) => import(`../../messages/${locale}/${area}.json`);
/**
 * Module catalogs come from the module registry: each module declares static loaders
 * (`defineModule({ messages })`), so the bundler sees every catalog path.
 */
const moduleImporter: Importer = (type, locale) => {
  const loader = findModule(type)?.messages[locale];
  return loader ? loader() : Promise.reject(new Error(`no catalog ${locale} for module ${type}`));
};

async function tryImport(importer: Importer, a: string, b: string): Promise<Messages | undefined> {
  try {
    return (await importer(a, b)).default;
  } catch {
    return undefined;
  }
}

/** Loads `messages/<locale>/<area>.json` for every area that exists, keyed by area. */
export async function loadCoreMessages(
  locale: string,
  importer: Importer = coreImporter,
): Promise<Messages> {
  const entries = await Promise.all(
    MESSAGE_AREAS.map(async (area) => [area, await tryImport(importer, locale, area)] as const),
  );
  const messages: Messages = {};
  for (const [area, catalog] of entries) {
    if (catalog) messages[area] = catalog;
  }
  return messages;
}

/**
 * Loads `modules/<type>/messages/<locale>.json` for each module type, namespaced under
 * `modules.<type>`. The module registry supplies the module types.
 */
export async function loadModuleMessages(
  locale: string,
  moduleTypes: readonly string[],
  importer: Importer = moduleImporter,
): Promise<Messages> {
  const entries = await Promise.all(
    moduleTypes.map(async (type) => [type, await tryImport(importer, type, locale)] as const),
  );
  const modules: Messages = {};
  for (const [type, catalog] of entries) {
    if (catalog) modules[type] = catalog;
  }
  return Object.keys(modules).length > 0 ? { modules } : {};
}

export async function loadMessages(
  locale: string,
  moduleTypes: readonly string[] = [],
): Promise<Messages> {
  const [core, modules] = await Promise.all([
    loadCoreMessages(locale),
    loadModuleMessages(locale, moduleTypes),
  ]);
  // The core area `modules` (admin texts) and the module catalogs share the `modules` namespace.
  const coreModules = typeof core.modules === "object" ? core.modules : {};
  const moduleCatalogs = typeof modules.modules === "object" ? modules.modules : {};
  return { ...core, ...modules, modules: { ...coreModules, ...moduleCatalogs } };
}
