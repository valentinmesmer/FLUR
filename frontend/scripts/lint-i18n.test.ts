// SPDX-License-Identifier: MIT
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { checkCatalogs, lintProject, lintSource, missingKeys } from "./lint-i18n";

const lint = (source: string) => lintSource("x.tsx", source);

describe("lintSource", () => {
  it("fails on a JSX text literal", () => {
    expect(lint("export const A = () => <p>Hallo Welt</p>;")).toHaveLength(1);
  });

  it("fails on string literals in aria-label, title and placeholder", () => {
    const source = `export const A = () => (
      <div title="Titel"><input aria-label="Suche" placeholder={"Name"} /></div>
    );`;
    expect(lint(source).map((v) => v.message)).toEqual([
      expect.stringContaining("title"),
      expect.stringContaining("aria-label"),
      expect.stringContaining("placeholder"),
    ]);
  });

  it("fails on a string literal expression child", () => {
    expect(lint(`export const A = () => <p>{"Hallo"}</p>;`)).toHaveLength(1);
  });

  it("accepts message calls and non-translatable text", () => {
    const source = `export const A = () => (
      <div title={t("a.title")} aria-label={t("a.label")}>
        <p>{t("a.text")}</p>
        <span>—</span>
        <span>{count} / {total}</span>
      </div>
    );`;
    expect(lint(source)).toEqual([]);
  });

  it("reports the line number", () => {
    const [violation] = lint("const a = 1;\nexport const A = () => <p>Text</p>;");
    expect(violation?.line).toBe(2);
  });
});

describe("missingKeys", () => {
  it("reports nested keys absent in the other catalog", () => {
    expect(missingKeys({ a: { b: "x", c: "y" }, d: "z" }, { a: { b: "x" } })).toEqual(["a.c", "d"]);
  });
});

describe("project lint", () => {
  const dirs: string[] = [];
  const makeRoot = () => {
    const root = mkdtempSync(join(tmpdir(), "lint-i18n-"));
    dirs.push(root);
    mkdirSync(join(root, "messages", "de"), { recursive: true });
    writeFileSync(join(root, "messages", "de", "common.json"), '{"a":"A","b":"B"}');
    return root;
  };
  afterEach(() => {
    for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true });
  });

  it("fails on a deliberately hard-coded string in a source file", () => {
    const root = makeRoot();
    mkdirSync(join(root, "app"));
    writeFileSync(join(root, "app", "page.tsx"), "export default () => <h1>Hardcoded</h1>;");
    expect(lintProject(root, ["de"])).toEqual([expect.stringContaining("app/page.tsx:1")]);
  });

  it("passes for a clean project", () => {
    expect(lintProject(makeRoot(), ["de"])).toEqual([]);
  });

  it("reports keys missing in another enabled locale", () => {
    const root = makeRoot();
    mkdirSync(join(root, "messages", "en"));
    writeFileSync(join(root, "messages", "en", "common.json"), '{"a":"A"}');
    expect(checkCatalogs(root, ["de", "en"])).toEqual([expect.stringContaining('missing key "b"')]);
  });

  it("reports a missing catalog file and module catalogs", () => {
    const root = makeRoot();
    mkdirSync(join(root, "messages", "en"));
    mkdirSync(join(root, "modules", "clock", "messages"), { recursive: true });
    writeFileSync(join(root, "modules", "clock", "messages", "de.json"), '{"x":"X"}');
    const problems = checkCatalogs(root, ["de", "en"]);
    expect(problems).toHaveLength(2);
    expect(problems[0]).toContain("catalog missing");
    expect(problems[1]).toContain("modules/clock/messages/en.json");
  });
});
