#!/usr/bin/env bun
// SPDX-License-Identifier: MIT
/**
 * Check the Markdown of the repository for broken repo paths and broken links.
 *
 * Usage:
 *   bun support/scripts/check-doc-paths.ts [--external] [--root DIR]
 *
 * Scope: every Markdown file that git tracks or that is not ignored (fallback: walk the tree,
 * skipping node_modules, target, .next, .git, graphify-out). Fenced code blocks are skipped.
 *
 * Repo paths (inline code spans):
 * - Only code spans without whitespace whose first segment is a top-level entry of the repo
 *   (e.g. `backend/...`, `support/...`, `README.md`) are checked. Other code is ignored.
 * - `{a,b}` is brace-expanded: `x/{a,b}.rs` checks `x/a.rs` and `x/b.rs`.
 * - `(x)` means an optional `x`: `x.ts(x)` passes if `x.ts` or `x.tsx` exists.
 * - `[slug]`-style segments match any single path segment; `*` must match at least one path.
 * - Spans containing `…`, `...` or `<…>` are placeholders and skipped. A trailing `:line` or `#anchor` is stripped.
 * - A missing path fails unless it is git-ignored (generated locally, e.g. env files) or its line is marked
 *   *planned* (case-insensitive "planned").
 *
 * Links `[text](target)`:
 * - Relative targets (and `/`-rooted repo targets) must exist as file or directory.
 * - `#anchor` (same file or `file.md#anchor`) must match a heading slug of the target Markdown file
 *   (GitHub rules, duplicates get `-1`, `-2`, ...).
 * - http(s) links are only checked with `--external` (GET, 10 s timeout, status >= 400 fails).
 *
 * Exit code 0 when clean, 1 when problems were found, 2 on usage errors.
 */
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { Glob } from "bun";

const SKIP_DIRS = new Set(["node_modules", "target", ".next", ".git", "graphify-out"]);
const DEFAULT_ROOT = resolve(import.meta.dir, "../..");

export interface Problem {
  file: string;
  line: number;
  message: string;
}

/** Expand one level of nested-free `{a,b}` alternatives, repeatedly. */
export function expandBraces(pattern: string): string[] {
  const m = /\{([^{}]*)\}/.exec(pattern);
  if (!m || m.index === undefined) return [pattern];
  const before = pattern.slice(0, m.index);
  const after = pattern.slice(m.index + m[0].length);
  return m[1].split(",").flatMap((alt) => expandBraces(before + alt + after));
}

/** GitHub-style heading slug (without duplicate handling). */
export function slugify(heading: string): string {
  return heading
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[`*]/g, "")
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .replace(/\s/g, "-");
}

interface Line {
  no: number;
  text: string;
}

/** Lines outside fenced code blocks. */
export function proseLines(content: string): Line[] {
  const out: Line[] = [];
  let fence: string | null = null;
  content.split("\n").forEach((text, i) => {
    const f = /^\s*(```|~~~)/.exec(text);
    if (f) {
      if (fence === null) fence = f[1];
      else if (f[1] === fence) fence = null;
      return;
    }
    if (fence === null) out.push({ no: i + 1, text });
  });
  return out;
}

/** Heading slugs of a Markdown file, with GitHub's duplicate suffixes. */
export function headingSlugs(content: string): Set<string> {
  const seen = new Map<string, number>();
  const slugs = new Set<string>();
  for (const { text } of proseLines(content)) {
    const h = /^#{1,6}\s+(.*?)\s*#*\s*$/.exec(text);
    if (!h) continue;
    const base = slugify(h[1]);
    const n = seen.get(base) ?? 0;
    seen.set(base, n + 1);
    slugs.add(n === 0 ? base : `${base}-${n}`);
  }
  return slugs;
}

function listMarkdown(root: string): string[] {
  const git = spawnSync("git", ["-C", root, "ls-files", "-co", "--exclude-standard", "--", "*.md"], {
    encoding: "utf8",
  });
  if (git.status === 0 && git.stdout.trim() !== "") {
    return git.stdout
      .split("\n")
      .filter((f) => f.endsWith(".md"))
      .map((f) => join(root, f))
      .filter((f) => existsSync(f));
  }
  const out: string[] = [];
  const walk = (dir: string) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      if (e.isDirectory()) {
        if (!SKIP_DIRS.has(e.name)) walk(join(dir, e.name));
      } else if (e.name.endsWith(".md")) {
        out.push(join(dir, e.name));
      }
    }
  };
  walk(root);
  return out.sort();
}

/** `x.ts(x)` means `x.ts` or `x.tsx`: one of the alternatives must exist. */
/** Git-ignored paths are generated locally (e.g. `setup.sh` env files) and need not exist. */
function isIgnored(root: string, rel: string): boolean {
  const r = spawnSync("git", ["-C", root, "check-ignore", "-q", "--", rel], { encoding: "utf8" });
  return r.status === 0;
}

function pathProblem(root: string, rel: string): string | null {
  if (rel.includes("(x)")) {
    const ok = [rel.replace("(x)", ""), rel.replace("(x)", "x")].some((a) => pathProblem(root, a) === null);
    return ok ? null : `repo path not found: ${rel}`;
  }
  const clean = rel.replace(/\/+$/, "");
  if (!/[*?]|\[[^\]]+\]/.test(clean)) {
    if (existsSync(join(root, clean)) || isIgnored(root, clean)) return null;
    return `repo path not found: ${rel}`;
  }
  const pattern = clean.replace(/\[[^\]]+\]/g, "*");
  for (const _ of new Glob(pattern).scanSync({ cwd: root, onlyFiles: false })) return null;
  return `no repo path matches: ${rel}`;
}

function isPlaceholder(tok: string): boolean {
  return /…|\.\.\.|<[^>]*>|\s/.test(tok) || tok.includes("://");
}

function codeSpanPaths(text: string, roots: Set<string>): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/`([^`\n]+)`/g)) {
    const tok = m[1];
    if (isPlaceholder(tok)) continue;
    const clean = tok.replace(/:\d+(-\d+)?$/, "").replace(/#.*$/, "");
    const first = clean.split("/")[0];
    if (!roots.has(first)) continue;
    if (!clean.includes("/") && clean !== first) continue;
    out.push(...expandBraces(clean));
  }
  return out;
}

async function checkExternal(url: string): Promise<string | null> {
  try {
    const res = await fetch(url, { method: "GET", redirect: "follow", signal: AbortSignal.timeout(10_000) });
    return res.status >= 400 ? `external link returned ${res.status}: ${url}` : null;
  } catch (err) {
    return `external link unreachable: ${url} (${(err as Error).message})`;
  }
}

const slugCache = new Map<string, Set<string>>();
function slugsOf(file: string): Set<string> {
  let s = slugCache.get(file);
  if (!s) {
    s = headingSlugs(readFileSync(file, "utf8"));
    slugCache.set(file, s);
  }
  return s;
}

export async function checkRepo(root: string, opts: { external?: boolean } = {}): Promise<Problem[]> {
  const problems: Problem[] = [];
  slugCache.clear();
  const roots = new Set(readdirSync(root).filter((n) => n !== ".git" && !SKIP_DIRS.has(n)));
  const externals: Array<{ file: string; line: number; url: string }> = [];

  for (const file of listMarkdown(root)) {
    const rel = file.slice(root.length + 1);
    const content = readFileSync(file, "utf8");
    for (const { no, text } of proseLines(content)) {
      const planned = /planned/i.test(text);
      for (const p of codeSpanPaths(text, roots)) {
        const problem = pathProblem(root, p);
        if (problem && !planned) problems.push({ file: rel, line: no, message: problem });
      }
      for (const m of text.matchAll(/\[[^\]]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g)) {
        let target = m[1].replace(/^<|>$/g, "");
        if (/^(mailto|tel):/.test(target)) continue;
        if (/^https?:\/\//.test(target)) {
          externals.push({ file: rel, line: no, url: target });
          continue;
        }
        const hash = target.indexOf("#");
        const anchor = hash >= 0 ? decodeURIComponent(target.slice(hash + 1)) : "";
        let pathPart = decodeURIComponent(hash >= 0 ? target.slice(0, hash) : target);
        const targetFile = pathPart === "" ? file : pathPart.startsWith("/") ? join(root, pathPart) : resolve(dirname(file), pathPart);
        if (!existsSync(targetFile)) {
          problems.push({ file: rel, line: no, message: `broken link: ${m[1]}` });
          continue;
        }
        if (anchor && targetFile.endsWith(".md") && statSync(targetFile).isFile()) {
          if (!slugsOf(targetFile).has(anchor)) {
            problems.push({ file: rel, line: no, message: `missing anchor #${anchor} in ${targetFile.slice(root.length + 1)}` });
          }
        }
      }
    }
  }

  if (opts.external) {
    const seen = new Map<string, Promise<string | null>>();
    for (const e of externals) {
      if (!seen.has(e.url)) seen.set(e.url, checkExternal(e.url));
      const message = await seen.get(e.url);
      if (message) problems.push({ file: e.file, line: e.line, message });
    }
  }
  return problems.sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line);
}

export async function main(argv: string[]): Promise<number> {
  let root = DEFAULT_ROOT;
  let external = false;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--external") external = true;
    else if (argv[i] === "--root" && argv[i + 1]) root = resolve(argv[++i]);
    else {
      console.error(`usage: bun support/scripts/check-doc-paths.ts [--external] [--root DIR]`);
      return 2;
    }
  }
  const problems = await checkRepo(root, { external });
  for (const p of problems) console.error(`${p.file}:${p.line}: ${p.message}`);
  const count = listMarkdown(root).length;
  if (problems.length > 0) {
    console.error(`check-doc-paths: ${problems.length} problem(s) in ${count} Markdown file(s)`);
    return 1;
  }
  console.log(`check-doc-paths: ${count} Markdown file(s) OK${external ? " (external links checked)" : ""}`);
  return 0;
}

if (import.meta.main) process.exit(await main(process.argv.slice(2)));
