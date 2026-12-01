// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { lintDesignProject, lintDesignSource } from "./lint-design";

const messages = (file: string, source: string) =>
  lintDesignSource(file, source).map((v) => v.message);

describe("arbitrary Tailwind values", () => {
  it("rejects bracket values in class strings", () => {
    expect(messages("components/x.tsx", `const a = <div className="mt-[7px] flex" />;`)).toEqual([
      'arbitrary Tailwind value "mt-[7px]"',
    ]);
    expect(messages("components/x.tsx", `const a = <p className="text-[13px]" />;`)).toHaveLength(
      1,
    );
  });

  it("rejects arbitrary variants and the parenthesis form", () => {
    expect(messages("a.tsx", `const a = "[&>svg]:size-4";`)).toHaveLength(1);
    expect(messages("a.tsx", `const a = "data-[state=open]:flex";`)).toHaveLength(1);
    expect(messages("a.tsx", `const a = "w-(--radix-width)";`)).toHaveLength(1);
  });

  it("looks into template literals", () => {
    expect(messages("a.tsx", "const a = `flex $" + "{x} h-[3px]`;")).toHaveLength(1);
  });

  it("allows tokens, named variants and ordinary brackets", () => {
    expect(
      messages(
        "a.tsx",
        `const a = "p-4 text-md bg-accent state-open:flex md:w-1/2"; const b = list[0]; const c = x["key"];`,
      ),
    ).toEqual([]);
  });

  it("checks @apply in CSS", () => {
    expect(messages("app/x.css", ".a { @apply mt-[7px] flex; }")).toHaveLength(1);
    expect(messages("app/x.css", ".a { @apply mt-4 flex; }")).toEqual([]);
  });
});

describe("colours and shadows", () => {
  it("rejects hex and colour functions outside styles/", () => {
    expect(messages("components/x.tsx", `const c = "#3b82f6";`)).toHaveLength(1);
    expect(messages("components/x.tsx", `const c = "rgb(0 0 0 / 0.5)";`)).toHaveLength(1);
    expect(messages("app/a.css", "a { color: #fff; }")).toHaveLength(1);
    expect(messages("app/a.css", "a { color: oklch(0.5 0.1 120); }")).toHaveLength(1);
  });

  it("allows them in styles/", () => {
    expect(messages("styles/tokens.css", ":root { --c: #3b82f6; --s: 0 1px rgb(0 0 0); }")).toEqual(
      [],
    );
    expect(messages("styles/theme.ts", `export const c = "#3b82f6";`)).toEqual([]);
  });

  it("rejects box-shadow outside styles/", () => {
    expect(messages("a.tsx", `const s = { boxShadow: "none" };`)).toHaveLength(1);
    expect(messages("app/a.css", "a { box-shadow: none; }")).toHaveLength(1);
    expect(messages("styles/base.css", "a { box-shadow: none; }")).toEqual([]);
  });

  it("allows only the overlay shadow utility", () => {
    expect(messages("a.tsx", `const a = "shadow-overlay";`)).toEqual([]);
    expect(messages("a.tsx", `const a = "shadow-lg";`)).toHaveLength(1);
    expect(messages("a.tsx", `const a = "hover:shadow-md";`)).toHaveLength(1);
  });

  it("does not mistake ids or anchors for colours", () => {
    expect(messages("a.tsx", `const a = "/dev/ui#navigation"; const b = "#main-content";`)).toEqual(
      [],
    );
  });
});

describe("anti-slop utilities", () => {
  it("rejects gradients and blur", () => {
    expect(messages("a.tsx", `const a = "bg-gradient-to-r from-accent";`)).not.toEqual([]);
    expect(messages("a.tsx", `const a = "bg-linear-to-b";`)).not.toEqual([]);
    expect(messages("a.tsx", `const a = "backdrop-blur-md";`)).not.toEqual([]);
    expect(messages("app/a.css", "a { background: linear-gradient(red, blue); }")).not.toEqual([]);
  });
});

describe("Radix imports", () => {
  it("rejects Radix outside components/ui", () => {
    expect(messages("app/a.tsx", `import * as D from "@radix-ui/react-dialog";`)).toHaveLength(1);
    expect(messages("modules/x/w.tsx", `import { Slot } from "radix-ui";`)).toHaveLength(1);
    expect(messages("app/a.tsx", `const m = await import("@radix-ui/react-tabs");`)).toHaveLength(
      1,
    );
  });

  it("allows Radix inside components/ui", () => {
    expect(
      messages("components/ui/dialog.tsx", `import * as D from "@radix-ui/react-dialog";`),
    ).toEqual([]);
  });
});

describe("project scan", () => {
  it("passes on the repository", () => {
    expect(lintDesignProject(process.cwd())).toEqual([]);
  });
});
