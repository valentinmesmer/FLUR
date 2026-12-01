#!/usr/bin/env bun
// SPDX-License-Identifier: MIT
/**
 * Check or add the SPDX license header in source files.
 *
 * Usage:
 *   bun support/scripts/spdx.ts --check [PATH ...]   exit 1 if a file lacks the header (default)
 *   bun support/scripts/spdx.ts --fix   [PATH ...]   add the header where it is missing
 *   --root DIR                                       repository root (default: git toplevel / cwd)
 *
 * Without PATH arguments all git-tracked and untracked (not ignored) files are scanned.
 * Handled: *.rs *.ts *.tsx *.css *.sql *.sh. Generated and vendored files are skipped.
 */
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { extname, join, relative, resolve } from "node:path";

export const MARKER = "SPDX-License-Identifier: MIT";
const TAG = "SPDX-License-Identifier:";
const HEAD_LINES = 5; // the header must appear within the first lines (after a shebang)

const COMMENT: Record<string, (m: string) => string> = {
  ".rs": (m) => `// ${m}\n`,
  ".ts": (m) => `// ${m}\n`,
  ".tsx": (m) => `// ${m}\n`,
  ".css": (m) => `/* ${m} */\n`,
  ".sql": (m) => `-- ${m}\n`,
  ".sh": (m) => `# ${m}\n`,
};

const EXCLUDED_PARTS = new Set(["node_modules", "target", ".next", "out", "coverage"]);
const EXCLUDED_FILES = new Set(["frontend/lib/api/schema.d.ts", "frontend/next-env.d.ts"]);
const EXCLUDED_PREFIXES = ["support/scripts/tests/fixtures/"];
// Merged migrations are immutable (sqlx checksums the whole file); they predate ADR-013's switch to MIT.
const IMMUTABLE_MIGRATIONS = new Set([
  "backend/migrations/20261113100000_init.sql",
  "backend/modules/calendar/migrations/20261121100000_init.sql",
  "backend/modules/chores/migrations/20261120100000_init.sql",
  "backend/modules/chores/migrations/20261201100000_rounds.sql",
  "backend/modules/expenses/migrations/20261122100000_init.sql",
]);

export function isExcluded(rel: string): boolean {
  if (EXCLUDED_FILES.has(rel) || IMMUTABLE_MIGRATIONS.has(rel)) return true;
  if (EXCLUDED_PREFIXES.some((p) => rel.startsWith(p))) return true;
  return rel.split("/").slice(0, -1).some((part) => EXCLUDED_PARTS.has(part));
}

export function hasHeader(text: string): boolean {
  // Exact match: the identifier after the tag must be the project licence, nothing more.
  return text
    .split("\n")
    .slice(0, HEAD_LINES)
    .some((line) => {
      const at = line.indexOf(TAG);
      return at >= 0 && line.slice(at).replace(/\s*\*\/\s*$/, "").trimEnd() === MARKER;
    });
}

export function addHeader(ext: string, text: string): string {
  const line = COMMENT[ext](MARKER);
  if (text.startsWith("#!")) {
    const nl = text.indexOf("\n");
    return `${text.slice(0, nl)}\n${line}${text.slice(nl + 1)}`;
  }
  return line + text;
}

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = join(dir, e.name);
    return e.isDirectory() ? walk(p) : [p];
  });
}

function gitFiles(root: string): string[] {
  const r = spawnSync("git", ["ls-files", "--cached", "--others", "--exclude-standard", "-z"], { cwd: root });
  if (r.status !== 0) throw new Error("git ls-files failed");
  return r.stdout.toString().split("\0").filter(Boolean).map((f) => resolve(root, f));
}

export function collect(root: string, paths: string[]): string[] {
  const candidates = paths.length
    ? paths.flatMap((p) => (statSync(p).isDirectory() ? walk(resolve(p)) : [resolve(p)]))
    : gitFiles(root);
  return candidates.filter((c) => {
    if (!(extname(c) in COMMENT) || !existsSync(c) || !statSync(c).isFile()) return false;
    const rel = relative(root, c).split("\\").join("/");
    return !isExcluded(rel);
  });
}

export function main(argv: string[]): number {
  let fix = false;
  let root: string | undefined;
  const paths: string[] = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--fix") fix = true;
    else if (a === "--check") fix = false;
    else if (a === "--root") root = resolve(argv[++i]);
    else if (a.startsWith("--")) {
      console.error(`unknown option ${a}`);
      return 2;
    } else paths.push(a);
  }
  if (!root) {
    const r = spawnSync("git", ["rev-parse", "--show-toplevel"]);
    root = r.status === 0 ? r.stdout.toString().trim() : process.cwd();
  }

  const missing = collect(root, paths).filter((p) => !hasHeader(readFileSync(p, "utf8")));
  if (fix) {
    for (const p of missing) {
      writeFileSync(p, addHeader(extname(p), readFileSync(p, "utf8")));
      console.log(`fixed: ${p}`);
    }
    return 0;
  }
  for (const p of missing) console.error(`missing SPDX header: ${relative(root, p)}`);
  if (missing.length) {
    console.error(`${missing.length} file(s) without '${MARKER}'. Run: bun support/scripts/spdx.ts --fix`);
    return 1;
  }
  return 0;
}

if (import.meta.main) process.exit(main(process.argv.slice(2)));
