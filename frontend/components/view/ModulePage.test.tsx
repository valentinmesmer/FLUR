// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TenantProvider } from "@/components/shell/tenant-context";
import { makeQueryClient } from "@/lib/query";
import errors from "@/messages/de/errors.json";
import shell from "@/messages/de/shell.json";
import ui from "@/messages/de/ui.json";
import views from "@/messages/de/views.json";
import { ModulePage } from "./ModulePage";

vi.mock("@/lib/realtime", () => ({ useRealtime: () => undefined }));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const membership = {
  tenant_id: "t1",
  slug: "flat",
  name: "WG",
  role: "member" as const,
  resident_id: null,
};

describe("ModulePage", () => {
  it("links back to the overview, the nav entry it belongs to", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string) =>
        Response.json(url.endsWith("/t1") ? { timezone: "Europe/Berlin" } : []),
      ),
    );
    render(
      <NextIntlClientProvider locale="de" messages={{ errors, shell, ui, views }}>
        <QueryClientProvider client={makeQueryClient()}>
          <TenantProvider value={membership}>
            <ModulePage instanceId="gone" />
          </TenantProvider>
        </QueryClientProvider>
      </NextIntlClientProvider>,
    );
    expect(await screen.findByText(views.module.unavailable)).toBeTruthy();
    for (const link of screen.getAllByRole("link", { name: shell.nav.overview })) {
      expect(link.getAttribute("href")).toBe("/t/flat");
    }
  });
});
