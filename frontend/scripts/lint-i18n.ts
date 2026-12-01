// SPDX-License-Identifier: MIT
/**
 * i18n lint. Fails on
 *  - JSX text literals,
 *  - string literals in `aria-label`, `title`, `placeholder` JSX attributes,
 * and on message keys present in the reference locale (`de`) but missing in another
 * enabled locale (core catalogs and module catalogs).
 */
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import ts from "typescript";
import { parseEnabledLocales } from "../lib/i18n/config";

export const REFERENCE_LOCALE = "de";
const CHECKED_ATTRIBUTES = new Set(["aria-label", "title", "placeholder"]);
const SKIPPED_DIRS = new Set(["node_modules", ".next", "out", "scripts", "test-results"]);
const TEST_FILE = /\.(test|spec)\.tsx?$/;

export interface Violation {
  file: string;
  line: number;
  message: string;
}

/** Text without any letter or digit (punctuation, symbols, whitespace) needs no translation. */
function needsTranslation(text: string): boolean {
  return /[\p{L}\p{N}]/u.test(text);
}

function literalText(node: ts.Expression | undefined): string | undefined {
  if (!node) return undefined;
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (ts.isTemplateExpression(node))
    return node.head.text + node.templateSpans.map((s) => s.literal.text).join("");
  return undefined;
}

export function lintSource(fileName: string, source: string): Violation[] {
  const sourceFile = ts.createSourceFile(
    fileName,
    source,
    ts.ScriptTarget.Latest,
    true,
    fileName.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
  );
  const violations: Violation[] = [];
  const report = (node: ts.Node, message: string) => {
    const { line } = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile));
    violations.push({ file: fileName, line: line + 1, message });
  };

  const visit = (node: ts.Node) => {
    if (ts.isJsxText(node) && needsTranslation(node.text)) {
      report(node, `hard-coded JSX text "${node.text.trim()}"`);
    } else if (ts.isJsxExpression(node) && ts.isJsxElement(node.parent)) {
      const text = literalText(node.expression);
      if (text !== undefined && needsTranslation(text)) {
        report(node, `hard-coded JSX string "${text}"`);
      }
    } else if (ts.isJsxAttribute(node)) {
      const name = node.name.getText(sourceFile);
      if (CHECKED_ATTRIBUTES.has(name) && node.initializer) {
        const init = node.initializer;
        const text = ts.isStringLiteral(init)
          ? init.text
          : ts.isJsxExpression(init)
            ? literalText(init.expression)
            : undefined;
        if (text !== undefined && needsTranslation(text)) {
          report(node, `hard-coded ${name} "${text}"`);
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sourceFile);
  return violations;
}

export function flattenKeys(value: unknown, prefix = ""): string[] {
  if (value === null || typeof value !== "object") return [prefix];
  return Object.entries(value as Record<string, unknown>).flatMap(([key, child]) =>
    flattenKeys(child, prefix ? `${prefix}.${key}` : key),
  );
}

/** Keys of `reference` that are absent in `other`. */
export function missingKeys(reference: unknown, other: unknown): string[] {
  const present = new Set(flattenKeys(other));
  return flattenKeys(reference).filter((key) => !present.has(key));
}

function walk(dir: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(dir)) {
    if (SKIPPED_DIRS.has(entry) || entry.startsWith(".")) continue;
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) files.push(...walk(path));
    else if (/\.tsx$/.test(entry) && !TEST_FILE.test(entry)) files.push(path);
  }
  return files;
}

function readJson(path: string): unknown {
  return JSON.parse(readFileSync(path, "utf8"));
}

/** Compares every catalog of the reference locale with the other enabled locales. */
export function checkCatalogs(root: string, locales: readonly string[]): string[] {
  const problems: string[] = [];
  const others = locales.filter((locale) => locale !== REFERENCE_LOCALE);

  const compare = (referencePath: string, otherPath: (locale: string) => string) => {
    for (const locale of others) {
      const path = otherPath(locale);
      const label = relative(root, path);
      if (!existsSync(path)) {
        problems.push(`${label}: catalog missing for locale "${locale}"`);
        continue;
      }
      for (const key of missingKeys(readJson(referencePath), readJson(path))) {
        problems.push(`${label}: missing key "${key}"`);
      }
    }
  };

  const coreDir = join(root, "messages", REFERENCE_LOCALE);
  if (existsSync(coreDir)) {
    for (const file of readdirSync(coreDir).filter((f) => f.endsWith(".json"))) {
      compare(join(coreDir, file), (locale) => join(root, "messages", locale, file));
    }
  }
  const modulesDir = join(root, "modules");
  if (existsSync(modulesDir)) {
    for (const type of readdirSync(modulesDir)) {
      const reference = join(modulesDir, type, "messages", `${REFERENCE_LOCALE}.json`);
      if (existsSync(reference)) {
        compare(reference, (locale) => join(modulesDir, type, "messages", `${locale}.json`));
      }
    }
  }
  return problems;
}

export function lintProject(root: string, locales: readonly string[]): string[] {
  const problems: string[] = [];
  for (const file of walk(root)) {
    const name = relative(root, file);
    for (const v of lintSource(name, readFileSync(file, "utf8"))) {
      problems.push(`${v.file}:${v.line}: ${v.message}`);
    }
  }
  problems.push(...checkCatalogs(root, locales));
  return problems;
}

if (import.meta.main) {
  const root = process.cwd();
  const problems = lintProject(root, parseEnabledLocales(process.env.FLUR_LOCALES));
  if (problems.length > 0) {
    console.error(`lint:i18n found ${problems.length} problem(s):`);
    for (const problem of problems) console.error(`  ${problem}`);
    process.exit(1);
  }
  console.log("lint:i18n ok");
}
