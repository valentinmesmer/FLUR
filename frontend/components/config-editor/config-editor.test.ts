// SPDX-License-Identifier: MIT
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { getDefaultFormState } from "@rjsf/utils";
import validator from "@rjsf/validator-ajv8";
import { describe, expect, it } from "vitest";
import { ApiError } from "@/lib/api/errors";
import { fieldErrorsOf, toErrorTree } from "./errors";
import { prepareSchema } from "./schema";
import { parseConfigYaml, parseJsonPath, stringifyConfig } from "./yaml";

const MODULES_DIR = join(__dirname, "../../../backend/modules");
const examples = readdirSync(MODULES_DIR)
  .map((type) => ({ type, file: join(MODULES_DIR, type, "examples/config.yaml") }))
  .filter((entry) => existsSync(entry.file));

/** A schema that describes exactly the given value (the example has no server schema offline). */
function inferSchema(value: unknown): Record<string, unknown> {
  if (Array.isArray(value))
    return { type: "array", items: value.length ? inferSchema(value[0]) : {} };
  if (value === null) return { type: "null" };
  if (typeof value === "object") {
    return {
      type: "object",
      properties: Object.fromEntries(
        Object.entries(value as Record<string, unknown>).map(([k, v]) => [k, inferSchema(v)]),
      ),
    };
  }
  return { type: typeof value };
}

describe("Y7: YAML -> object -> form state -> YAML is lossless", () => {
  it("has examples for exactly the shipped modules", () => {
    expect(examples.map((entry) => entry.type).sort()).toEqual([
      "analytics",
      "calendar",
      "chores",
      "expenses",
      "mvg",
      "shopping",
      "transit",
      "weather",
    ]);
  });

  for (const { type, file } of examples) {
    it(`${type}/examples/config.yaml`, () => {
      const parsed = parseConfigYaml(readFileSync(file, "utf8"));
      expect(parsed.ok).toBe(true);
      if (!parsed.ok) return;
      const object = parsed.value;

      // Form state: what the generic form (rjsf) holds for this object.
      const schema = prepareSchema(inferSchema(object), {
        label: () => undefined,
        help: () => undefined,
        option: () => undefined,
      });
      const formState = getDefaultFormState(validator, schema, structuredClone(object));
      expect(formState).toEqual(object);

      const yaml = stringifyConfig(formState as Record<string, unknown>);
      const again = parseConfigYaml(yaml);
      expect(again).toEqual({ ok: true, value: object });
      // Idempotent text: a second round changes nothing.
      expect(stringifyConfig((again as { value: Record<string, unknown> }).value)).toBe(yaml);
    });
  }
});

describe("yaml helpers", () => {
  it("rejects syntax errors, duplicate keys and non-mappings", () => {
    expect(parseConfigYaml("a: [").ok).toBe(false);
    expect(parseConfigYaml("a: 1\na: 2").ok).toBe(false);
    expect(parseConfigYaml("- 1").ok).toBe(false);
    expect(parseConfigYaml("")).toEqual({ ok: true, value: {} });
  });

  it("parses JSON paths", () => {
    expect(parseJsonPath("tasks[3].key")).toEqual(["tasks", 3, "key"]);
    expect(parseJsonPath("")).toEqual([]);
  });
});

describe("server errors", () => {
  const problem = new ApiError({
    status: 422,
    code: "validation_failed",
    detail: null,
    meta: {
      errors: [
        { path: "tasks[3].key", code: "duplicate" },
        { path: "", code: "invalid_json" },
        { nope: 1 },
      ],
    } as unknown as Record<string, never>,
  });

  it("reads meta.errors of validation_failed only", () => {
    expect(fieldErrorsOf(problem)).toEqual([
      { path: "tasks[3].key", code: "duplicate" },
      { path: "", code: "invalid_json" },
    ]);
    expect(
      fieldErrorsOf(
        new ApiError({ status: 500, code: "internal_error", detail: null, meta: null }),
      ),
    ).toEqual([]);
  });

  it("nests errors by path for the form", () => {
    expect(toErrorTree(fieldErrorsOf(problem), (code) => `m:${code}`)).toEqual({
      tasks: { 3: { key: { __errors: ["m:duplicate"] } } },
    });
  });
});

describe("prepareSchema", () => {
  const catalog = {
    label: (path: string) => (path === "mode" ? "Modus" : undefined),
    help: () => undefined,
    option: (path: string, value: string) =>
      path === "mode" && value === "a" ? "Alpha" : undefined,
  };

  it("inlines refs, drops nullability and labels enums", () => {
    const prepared = prepareSchema(
      {
        type: "object",
        definitions: {
          Mode: { type: "string", enum: ["a", "b"] },
          Inner: { type: "object", properties: { n: { type: "integer" } } },
        },
        properties: {
          mode: { allOf: [{ $ref: "#/definitions/Mode" }], description: "English" },
          inner: { anyOf: [{ $ref: "#/definitions/Inner" }, { type: "null" }] },
          text: { type: ["string", "null"] },
        },
      },
      catalog,
    ) as { properties: Record<string, Record<string, unknown>>; definitions?: unknown };
    expect(prepared.definitions).toBeUndefined();
    expect(prepared.properties.mode).toMatchObject({
      title: "Modus",
      description: "English",
      oneOf: [
        { const: "a", title: "Alpha" },
        { const: "b", title: "b" },
      ],
    });
    expect(prepared.properties.inner?.type).toBe("object");
    expect(prepared.properties.text?.type).toBe("string");
  });
});
