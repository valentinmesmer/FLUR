// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TenantProvider } from "@/components/shell/tenant-context";
import { ToastProvider } from "@/components/ui";
import { makeQueryClient } from "@/lib/query";
import admin from "@/messages/de/admin.json";
import errors from "@/messages/de/errors.json";
import modules from "@/messages/de/modules.json";
import ui from "@/messages/de/ui.json";
import { InstanceEditor } from "./InstanceEditor";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn() }) }));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const membership = {
  tenant_id: "t1",
  slug: "flat",
  name: "WG",
  role: "tenant_admin" as const,
  resident_id: null,
};

/** The API answers: `/me` as flat admin, no instances, no module types. */
function stub() {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      if (url.endsWith("/me")) {
        return Response.json({ user: { id: "u" }, global_admin: false, memberships: [membership] });
      }
      if (url.endsWith("/t1")) return Response.json({ timezone: "Europe/Berlin" });
      return Response.json([]);
    }),
  );
}

function show(instanceId: string) {
  return render(
    <NextIntlClientProvider locale="de" messages={{ admin, errors, modules, ui }}>
      <QueryClientProvider client={makeQueryClient()}>
        <ToastProvider>
          <TenantProvider value={membership}>
            <InstanceEditor instanceId={instanceId} />
          </TenantProvider>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>,
  );
}

describe("InstanceEditor", () => {
  it("keeps the way back to Module einrichten, also where the instance is not found", async () => {
    stub();
    show("gone");
    const link = await screen.findByRole("link", { name: "Module einrichten" });
    expect(link.getAttribute("href")).toBe("/t/flat/admin/modules");
    expect(await screen.findByText(modules.edit.notFound)).toBeTruthy();
  });
});
