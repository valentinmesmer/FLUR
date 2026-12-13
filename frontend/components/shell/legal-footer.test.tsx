// SPDX-License-Identifier: MIT
import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import common from "@/messages/de/common.json";

vi.mock("next-intl/server", () => ({
  getTranslations: async () => (key: keyof typeof common.legal) => common.legal[key],
}));

import { LegalFooter } from "./legal-footer";

afterEach(cleanup);

describe("LegalFooter", () => {
  it("renders nothing when neither URL is configured", async () => {
    expect(await LegalFooter({ links: {} })).toBeNull();
  });

  it("links each configured page in a new tab", async () => {
    render(
      await LegalFooter({
        links: {
          imprint: "https://example.org/impressum",
          privacy: "https://example.org/datenschutz",
        },
      }),
    );
    const nav = screen.getByRole("navigation", { name: common.legal.label });
    const imprint = within(nav).getByRole("link", { name: common.legal.imprint });
    expect(imprint.getAttribute("href")).toBe("https://example.org/impressum");
    expect(imprint.getAttribute("rel")).toBe("noopener noreferrer");
    const privacy = within(nav).getByRole("link", { name: common.legal.privacy });
    expect(privacy.getAttribute("href")).toBe("https://example.org/datenschutz");
  });

  it("shows only the configured link", async () => {
    render(await LegalFooter({ links: { privacy: "https://example.org/datenschutz" } }));
    expect(screen.getByRole("link", { name: common.legal.privacy })).toBeTruthy();
    expect(screen.queryByRole("link", { name: common.legal.imprint })).toBeNull();
  });
});
