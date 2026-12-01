// SPDX-License-Identifier: MIT
// Tests for spdx.ts and check-commit-msg.ts. Run: bun test support/scripts/tests
import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkMessage } from "../check-commit-msg";
import { main as spdxMain } from "../spdx";

const FIXTURES = join(import.meta.dir, "fixtures");

function runSpdx(...argv: string[]): { code: number; err: string } {
  const errs: string[] = [];
  const origErr = console.error;
  const origLog = console.log;
  console.error = (...a: unknown[]) => void errs.push(a.join(" "));
  console.log = () => {};
  try {
    return { code: spdxMain(argv), err: errs.join("\n") };
  } finally {
    console.error = origErr;
    console.log = origLog;
  }
}

describe("spdx", () => {
  let tmp: string;
  let root: string;
  const f = (name: string) => join(root, name);
  beforeEach(() => {
    tmp = mkdtempSync(join(tmpdir(), "spdx-"));
    root = join(tmp, "repo");
    cpSync(FIXTURES, root, { recursive: true });
  });
  afterEach(() => rmSync(tmp, { recursive: true, force: true }));

  test("check flags exactly the files without header", () => {
    const { code, err } = runSpdx("--check", "--root", root, root);
    expect(code).toBe(1);
    for (const n of ["missing.rs", "missing.sh", "missing.css", "missing.sql", "missing.ts", "missing.tsx"]) {
      expect(err).toContain(`header: ${n}`);
    }
    for (const n of ["ok.rs", "ok.sh", "ok.css", "ok.sql", "ignored.md"]) {
      expect(err).not.toContain(`header: ${n}`);
    }
  });

  test("check passes on files with header", () => {
    expect(runSpdx("--check", "--root", root, f("ok.rs"), f("ok.sh")).code).toBe(0);
  });

  test("fix adds comment style per language and check then passes", () => {
    expect(runSpdx("--fix", "--root", root, root).code).toBe(0);
    expect(runSpdx("--check", "--root", root, root).code).toBe(0);
    expect(readFileSync(f("missing.rs"), "utf8")).toStartWith("// SPDX-License-Identifier: MIT\n");
    expect(readFileSync(f("missing.css"), "utf8")).toStartWith("/* SPDX-License-Identifier: MIT */\n");
    expect(readFileSync(f("missing.sql"), "utf8")).toStartWith("-- SPDX-License-Identifier: MIT\n");
  });

  test("fix keeps the shebang first", () => {
    runSpdx("--fix", "--root", root, f("missing.sh"));
    expect(readFileSync(f("missing.sh"), "utf8").split("\n").slice(0, 3)).toEqual([
      "#!/usr/bin/env bash",
      "# SPDX-License-Identifier: MIT",
      "echo missing",
    ]);
  });

  test("fix is idempotent", () => {
    runSpdx("--fix", "--root", root, root);
    const before = readFileSync(f("missing.rs"), "utf8");
    runSpdx("--fix", "--root", root, root);
    expect(readFileSync(f("missing.rs"), "utf8")).toBe(before);
  });

  test("a wrong or extended license id is not accepted", () => {
    writeFileSync(f("wrong.rs"), "// SPDX-License-Identifier: Apache-2.0\nfn main() {}\n");
    writeFileSync(f("dual.rs"), "// SPDX-License-Identifier: MIT OR Apache-2.0\nfn main() {}\n");
    const { code, err } = runSpdx("--check", "--root", root, f("wrong.rs"), f("dual.rs"));
    expect(code).toBe(1);
    expect(err).toContain("wrong.rs");
    expect(err).toContain("dual.rs");
  });

  test("generated and vendored paths are excluded", () => {
    const rels = ["node_modules/x/a.ts", "target/debug/a.rs", "frontend/lib/api/schema.d.ts", "frontend/.next/a.ts"];
    for (const r of rels) {
      mkdirSync(join(f(r), ".."), { recursive: true });
      writeFileSync(f(r), "export {};\n");
    }
    const { code, err } = runSpdx("--check", "--root", root, ...rels.map(f));
    expect(code).toBe(0);
    expect(err).toBe("");
  });

  test("the repository itself is clean", () => {
    const { code, err } = runSpdx("--check");
    expect(err).toBe("");
    expect(code).toBe(0);
  });
});

const SIGN = "\n\nSigned-off-by: Test User <test@example.com>\n";

describe("commit message check", () => {
  test.each([
    "feat: add shopping list sync",
    "fix(core): handle empty tenant",
    "feat(api)!: drop v0",
    "chore(deps): bump serde",
    "docs: update arc42 07",
    "ci: add release workflow",
  ])("valid subject: %s", (s) => expect(checkMessage(s + SIGN)).toEqual([]));

  test.each(["Add stuff", "feature: add x", "feat:missing space", "feat: ", "Feat: capital type", "fix(): empty scope"])(
    "invalid subject: %s",
    (s) => expect(checkMessage(s + SIGN).length).toBeGreaterThan(0),
  );

  test("sign-off is required", () => {
    expect(checkMessage("feat: add x").length).toBeGreaterThan(0);
    expect(checkMessage("feat: add x\n\nSigned-off-by: nobody").length).toBeGreaterThan(0);
  });

  test("body needs a blank second line", () => {
    expect(checkMessage(`feat: add x\nbody directly below${SIGN}`).length).toBeGreaterThan(0);
    expect(checkMessage(`feat: add x\n\nbody explains why.${SIGN}`)).toEqual([]);
  });

  test("trailers after the sign-off are fine", () => {
    expect(checkMessage("feat: add x\n\nbody\n\nSigned-off-by: A B <a@b.de>\nCo-Authored-By: C <c@d.de>\n")).toEqual([]);
  });

  test("git generated messages are allowed", () => {
    expect(checkMessage("Merge branch 'task/T03' into development")).toEqual([]);
    expect(checkMessage('Revert "feat: add x"\n\nThis reverts commit abc.')).toEqual([]);
  });

  test("comment lines are ignored", () => {
    expect(checkMessage(`feat: add x\n# Please enter the commit message${SIGN}`)).toEqual([]);
  });

  test("overlong subject", () => {
    expect(checkMessage(`feat: ${"x".repeat(100)}${SIGN}`).length).toBeGreaterThan(0);
  });
});
