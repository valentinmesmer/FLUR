// SPDX-License-Identifier: MIT
/**
 * Design lint (design-system.md, DS1). Fails on
 *  - arbitrary Tailwind values or variants (`p-[7px]`, `[&>svg]:size-4`, `w-(--x)`),
 *  - hex / rgb / hsl / oklch / ... colours and `box-shadow` outside `styles/`,
 *  - gradients, backdrop blur and Tailwind shadow utilities other than `shadow-overlay`,
 *  - imports of Radix outside `components/ui/`.
 * Strings are checked through the TypeScript AST, CSS files by pattern. Test files,
 * `scripts/` and `styles/` (for the colour and shadow rules) are exempt.
 */
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, sep } from "node:path";
import ts from "typescript";

export interface Violation {
  file: string;
  line: number;
  message: string;
}

const SKIPPED_DIRS = new Set(["node_modules", ".next", "out", "scripts", "test-results"]);
const TEST_FILE = /\.(test|spec)\.tsx?$/;

const ARBITRARY = /(^|[:!-])\[[^\]\s]+\]|-\(--[\w-]+\)/;
const HEX = /#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})(?![0-9a-z_-])/i;
const COLOR_FN = /\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/i;
const BOX_SHADOW = /box-shadow|boxShadow/;
const GRADIENT = /(?:^|[\s:])(?:bg-(?:gradient|linear|radial|conic)-|from-|via-)|gradient\(/;
const BACKDROP = /(?:^|[\s:])(?:backdrop-blur|blur)(?:-|\s|$)/;
const SHADOW_UTILITY = /(?:^|[\s:])shadow-(?!overlay\b|none\b)[\w/-]+/;

function inside(file: string, dir: string): boolean {
  const normalized = file.split(sep).join("/");
  return normalized === dir || normalized.startsWith(`${dir}/`) || normalized.includes(`/${dir}/`);
}

/** Strings and templates of a TS/TSX source (JSX attribute text included). */
function stringsOf(sourceFile: ts.SourceFile): Array<{ text: string; line: number }> {
  const found: Array<{ text: string; line: number }> = [];
  const add = (node: ts.Node, text: string) => {
    const { line } = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile));
    found.push({ text, line: line + 1 });
  };
  const visit = (node: ts.Node) => {
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      // Skip import/export specifiers: module paths are not class names.
      const parent = node.parent;
      if (!(ts.isImportDeclaration(parent) || ts.isExportDeclaration(parent))) add(node, node.text);
    } else if (ts.isTemplateExpression(node)) {
      add(node, node.head.text + node.templateSpans.map((s) => ` ${s.literal.text}`).join(""));
    }
    ts.forEachChild(node, visit);
  };
  visit(sourceFile);
  return found;
}

function importSpecifiers(sourceFile: ts.SourceFile): Array<{ spec: string; line: number }> {
  const found: Array<{ spec: string; line: number }> = [];
  const visit = (node: ts.Node) => {
    let spec: string | undefined;
    if (ts.isImportDeclaration(node) && ts.isStringLiteral(node.moduleSpecifier)) {
      spec = node.moduleSpecifier.text;
    } else if (ts.isExportDeclaration(node) && node.moduleSpecifier) {
      spec = (node.moduleSpecifier as ts.StringLiteral).text;
    } else if (
      ts.isCallExpression(node) &&
      (node.expression.kind === ts.SyntaxKind.ImportKeyword ||
        (ts.isIdentifier(node.expression) && node.expression.text === "require")) &&
      node.arguments[0] &&
      ts.isStringLiteral(node.arguments[0])
    ) {
      spec = node.arguments[0].text;
    }
    if (spec !== undefined) {
      const { line } = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile));
      found.push({ spec, line: line + 1 });
    }
    ts.forEachChild(node, visit);
  };
  visit(sourceFile);
  return found;
}

function checkText(text: string, line: number, file: string, allowColors: boolean): Violation[] {
  const violations: Violation[] = [];
  const report = (message: string) => violations.push({ file, line, message });
  for (const token of text.split(/\s+/)) {
    if (token && ARBITRARY.test(token)) report(`arbitrary Tailwind value "${token}"`);
  }
  if (GRADIENT.test(text)) report("gradients are not allowed");
  if (BACKDROP.test(text)) report("blur is not allowed");
  if (!allowColors) {
    if (HEX.test(text)) report(`hex colour in "${text.trim().slice(0, 40)}"`);
    if (COLOR_FN.test(text)) report(`colour function in "${text.trim().slice(0, 40)}"`);
    if (BOX_SHADOW.test(text)) report("box-shadow outside styles/");
    if (SHADOW_UTILITY.test(text)) report("only shadow-overlay is allowed");
  }
  return violations;
}

/** Lints one file. `fileName` is relative to the frontend root. */
export function lintDesignSource(fileName: string, source: string): Violation[] {
  const inStyles = inside(fileName, "styles");
  const inUi = inside(fileName, "components/ui");
  const violations: Violation[] = [];

  if (fileName.endsWith(".css")) {
    source.split("\n").forEach((content, index) => {
      const line = index + 1;
      if (/@apply\b/.test(content)) {
        for (const token of content.replace(/.*@apply/, "").split(/[\s;]+/)) {
          if (token && ARBITRARY.test(token))
            violations.push({
              file: fileName,
              line,
              message: `arbitrary Tailwind value "${token}"`,
            });
        }
      }
      if (inStyles) return;
      if (HEX.test(content))
        violations.push({ file: fileName, line, message: "hex colour outside styles/" });
      if (COLOR_FN.test(content))
        violations.push({ file: fileName, line, message: "colour function outside styles/" });
      if (BOX_SHADOW.test(content))
        violations.push({ file: fileName, line, message: "box-shadow outside styles/" });
      if (/gradient\(/.test(content))
        violations.push({ file: fileName, line, message: "gradients are not allowed" });
    });
    return violations;
  }

  const sourceFile = ts.createSourceFile(
    fileName,
    source,
    ts.ScriptTarget.Latest,
    true,
    fileName.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
  );
  for (const { text, line } of stringsOf(sourceFile)) {
    violations.push(...checkText(text, line, fileName, inStyles));
  }
  if (!inUi) {
    for (const { spec, line } of importSpecifiers(sourceFile)) {
      if (spec === "radix-ui" || spec.startsWith("@radix-ui/")) {
        violations.push({
          file: fileName,
          line,
          message: `Radix import "${spec}" outside components/ui`,
        });
      }
    }
  }
  // Object keys like `boxShadow:` are identifiers, not strings.
  if (!inStyles) {
    const visit = (node: ts.Node) => {
      if (
        ts.isPropertyAssignment(node) &&
        ts.isIdentifier(node.name) &&
        node.name.text === "boxShadow"
      ) {
        const { line } = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile));
        violations.push({ file: fileName, line: line + 1, message: "box-shadow outside styles/" });
      }
      ts.forEachChild(node, visit);
    };
    visit(sourceFile);
  }
  return violations;
}

function walk(dir: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(dir)) {
    if (SKIPPED_DIRS.has(entry) || entry.startsWith(".")) continue;
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) files.push(...walk(path));
    else if (/\.(tsx?|css)$/.test(entry) && !TEST_FILE.test(entry) && !entry.endsWith(".d.ts"))
      files.push(path);
  }
  return files;
}

export function lintDesignProject(root: string): string[] {
  const problems: string[] = [];
  for (const file of walk(root)) {
    const name = relative(root, file);
    for (const v of lintDesignSource(name, readFileSync(file, "utf8"))) {
      problems.push(`${v.file}:${v.line}: ${v.message}`);
    }
  }
  return problems;
}

if (import.meta.main) {
  const problems = lintDesignProject(process.cwd());
  if (problems.length > 0) {
    console.error(`lint:design found ${problems.length} problem(s):`);
    for (const problem of problems) console.error(`  ${problem}`);
    process.exit(1);
  }
  console.log("lint:design ok");
}
