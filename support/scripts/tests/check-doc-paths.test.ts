// SPDX-License-Identifier: MIT
// Tests for check-doc-paths.ts. Run: bun test support/scripts/tests
import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkRepo, expandBraces, headingSlugs, proseLines, slugify } from "../check-doc-paths";

let root: string;

function write(rel: string, content: string) {
  const file = join(root, rel);
  mkdirSync(join(file, ".."), { recursive: true });
  writeFileSync(file, content);
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "check-doc-paths-"));
});

afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

describe("helpers", () => {
  test("brace expansion", () => {
    expect(expandBraces("a/{x,y}.rs")).toEqual(["a/x.rs", "a/y.rs"]);
    expect(expandBraces("plain/path.md")).toEqual(["plain/path.md"]);
  });

  test("GitHub-style heading slugs", () => {
    expect(slugify("ADR-020 — Parallel implementation via task packages")).toBe(
      "adr-020--parallel-implementation-via-task-packages",
    );
    expect(slugify("[Link](x.md) and `code`")).toBe("link-and-code");
  });

  test("duplicate headings get numbered slugs", () => {
    expect([...headingSlugs("# Same\n\n## Same\n")].sort()).toEqual(["same", "same-1"]);
  });

  test("fenced code blocks are skipped", () => {
    const lines = proseLines("a\n```\nb\n```\nc").map((l) => l.text);
    expect(lines).toEqual(["a", "c"]);
  });
});

describe("checkRepo", () => {
  test("reports broken paths and links; accepts placeholders, optional extensions, planned lines and anchors", async () => {
    write("backend/src/lib.rs", "");
    write("frontend/app/t/[slug]/page.tsx", "");
    write("frontend/lib/format.tsx", "");
    write("docs/target.md", "# Target section\n");
    write(
      "docs/index.md",
      [
        "# Index", // 1
        "", // 2
        "Good: `backend/src/lib.rs` and `frontend/app/t/[slug]/page.tsx` and `frontend/lib/format.ts(x)`.", // 3
        "Brace: `backend/src/{lib,missing}.rs`.", // 4
        "Bad path: `backend/src/gone.rs`.", // 5
        "Planned: `backend/src/future.rs` (*planned*).", // 6
        "Placeholder: `frontend/app/…/page.tsx` and `/api/v1/route`.", // 7
        "Line ref: `backend/src/lib.rs:12`.", // 8
        "", // 9
        "```", // 10
        "`backend/src/inside-fence.rs`", // 11
        "```", // 12
        "", // 13
        "[ok](target.md#target-section) [same](#index) [external](https://example.invalid/x)", // 14
        "[bad file](nope.md) [bad anchor](target.md#missing)", // 15
      ].join("\n"),
    );

    const problems = await checkRepo(root);
    expect(problems.map((p) => [p.file, p.line, p.message])).toEqual([
      ["docs/index.md", 4, "repo path not found: backend/src/missing.rs"],
      ["docs/index.md", 5, "repo path not found: backend/src/gone.rs"],
      ["docs/index.md", 15, "broken link: nope.md"],
      ["docs/index.md", 15, "missing anchor #missing in docs/target.md"],
    ]);
  });

  test("ignores tokens outside the repo entries; external links are not fetched by default", async () => {
    write("docs/keep.md", "");
    write("README.md", "[web](https://example.invalid/down)\n`ftp/unknown.txt` `docs/none.md`\n");
    const problems = await checkRepo(root);
    expect(problems.map((p) => p.message)).toEqual(["repo path not found: docs/none.md"]);
  });
});
