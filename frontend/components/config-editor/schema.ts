// SPDX-License-Identifier: MIT

type Json = Record<string, unknown>;

/** Texts of a module catalog by schema path (`tasks.items.name`; array items are `items`). */
export interface SchemaCatalog {
  label(path: string): string | undefined;
  help(path: string): string | undefined;
  option(path: string, value: string): string | undefined;
}

const MAX_DEPTH = 12;

function isObject(value: unknown): value is Json {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isNull(schema: unknown): boolean {
  return isObject(schema) && schema.type === "null";
}

function mergeSchemas(base: Json, extra: Json): Json {
  const merged: Json = { ...base, ...extra };
  if (isObject(base.properties) || isObject(extra.properties)) {
    merged.properties = {
      ...(isObject(base.properties) ? base.properties : {}),
      ...(isObject(extra.properties) ? extra.properties : {}),
    };
  }
  return merged;
}

/**
 * Normalises a draft-07 schema as `schemars` writes it, so the generic form can render it:
 * `$ref`s are inlined (so every field has one catalog path), `allOf` wrappers and nullable
 * `anyOf`/type arrays collapse to the plain type, enums become `oneOf` consts with labels, and
 * titles and descriptions come from the module catalog (falling back to the schema's own).
 */
export function prepareSchema(schema: Json, catalog: SchemaCatalog): Json {
  const definitions: Json = {
    ...(isObject(schema.definitions) ? schema.definitions : {}),
    ...(isObject(schema.$defs) ? schema.$defs : {}),
  };

  const resolve = (node: Json, depth: number): Json => {
    if (depth > MAX_DEPTH) return {};
    let current: Json = { ...node };

    const ref = current.$ref;
    if (typeof ref === "string") {
      const target = definitions[ref.split("/").pop() ?? ""];
      delete current.$ref;
      current = mergeSchemas(isObject(target) ? resolve(target, depth + 1) : {}, current);
    }
    if (Array.isArray(current.allOf)) {
      const parts = current.allOf;
      delete current.allOf;
      for (const part of parts) {
        if (isObject(part)) current = mergeSchemas(resolve(part, depth + 1), current);
      }
    }
    for (const key of ["anyOf", "oneOf"] as const) {
      const options = current[key];
      if (!Array.isArray(options)) continue;
      const rest = options.filter((option) => !isNull(option));
      if (rest.length === 1 && isObject(rest[0])) {
        delete current[key];
        current = mergeSchemas(resolve(rest[0], depth + 1), current);
      } else if (rest.length !== options.length) {
        current[key] = rest;
      }
    }
    if (Array.isArray(current.type)) {
      const types = current.type.filter((type) => type !== "null");
      current.type = types.length === 1 ? types[0] : types;
    }

    if (isObject(current.properties)) {
      current.properties = Object.fromEntries(
        Object.entries(current.properties).map(([name, child]) => [
          name,
          isObject(child) ? resolve(child, depth + 1) : child,
        ]),
      );
    }
    if (isObject(current.items)) current.items = resolve(current.items, depth + 1);
    return current;
  };

  const decorate = (node: Json, path: string[], name: string | undefined): Json => {
    const key = path.join(".");
    const out: Json = { ...node };
    if (name !== undefined) {
      out.title = catalog.label(key) ?? (typeof node.title === "string" ? node.title : name);
      const help =
        catalog.help(key) ?? (typeof node.description === "string" ? node.description : undefined);
      if (help !== undefined) out.description = help;
    }
    if (isObject(out.properties)) {
      out.properties = Object.fromEntries(
        Object.entries(out.properties).map(([child, value]) => [
          child,
          isObject(value) ? decorate(value, [...path, child], child) : value,
        ]),
      );
    }
    if (isObject(out.items)) out.items = decorate(out.items, [...path, "items"], undefined);
    if (Array.isArray(out.enum)) {
      out.oneOf = out.enum.map((value) => ({
        const: value,
        title: catalog.option(key, String(value)) ?? String(value),
      }));
      delete out.enum;
    } else if (Array.isArray(out.oneOf) && out.oneOf.every(isConstOption)) {
      out.oneOf = out.oneOf.map((option) => {
        const value = constOf(option);
        return {
          const: value,
          title: catalog.option(key, String(value)) ?? option.title ?? String(value),
        };
      });
    }
    return out;
  };

  const resolved = resolve(schema, 0);
  delete resolved.definitions;
  delete resolved.$defs;
  delete resolved.$schema;
  return decorate(resolved, [], undefined);
}

function isConstOption(option: unknown): option is Json {
  return (
    isObject(option) &&
    ("const" in option || (Array.isArray(option.enum) && option.enum.length === 1))
  );
}

function constOf(option: Json): unknown {
  return "const" in option ? option.const : (option.enum as unknown[])[0];
}
