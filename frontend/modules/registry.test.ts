// SPDX-License-Identifier: MIT
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { findModule, modules } from "./registry";

const BACKEND = join(__dirname, "../../backend");
const backendTypes = readdirSync(join(BACKEND, "modules")).filter((type) =>
  existsSync(join(BACKEND, "modules", type, "Cargo.toml")),
);

/**
 * Offline stand-in for comparing with `GET /module-types`: the backend registry lists its types
 * in `server/src/modules.rs`.
 */
describe("module registry", () => {
  const registered = readFileSync(join(BACKEND, "crates/server/src/modules.rs"), "utf8");

  it("only knows types the backend registers", () => {
    for (const module of modules) {
      expect(backendTypes, module.type).toContain(module.type);
      expect(registered, module.type).toContain(`flur_module_${module.type}::`);
    }
  });

  it("has an entry for every module directory in frontend/modules", () => {
    const dirs = readdirSync(__dirname, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name);
    expect(modules.map((module) => module.type).sort()).toEqual(dirs.sort());
  });

  it("has unique types, a German catalog and finds modules by type", async () => {
    const types = modules.map((module) => module.type);
    expect(new Set(types).size).toBe(types.length);
    for (const module of modules) {
      expect((await module.messages.de()).default).toBeTruthy();
      expect(findModule(module.type)).toBe(module);
    }
    expect(findModule("nope")).toBeUndefined();
  });
});
