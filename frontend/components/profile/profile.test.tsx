// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { navModel } from "@/components/shell/nav-items";

describe("navigation", () => {
  it("points the profile entry at the flat's profile page", () => {
    const { tabs } = navModel({ pathname: "/t/a", slug: "a", tenantAdmin: false });
    expect(tabs.find((link) => link.labelKey === "shell.nav.profile")?.href).toBe("/t/a/profile");
  });
});
