// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "@/components/ui";
import { makeQueryClient } from "@/lib/query";
import errors from "@/messages/de/errors.json";
import modules from "@/messages/de/modules.json";
import ui from "@/messages/de/ui.json";
import { InstanceSecrets } from "./InstanceSecrets";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

// A module that has a secret: the form reads its label from the module catalog.
const example = { secrets: { password: { label: "Passwort", help: "Das Passwort des Kontos." } } };

const LIST = "/api/backend/v1/tenants/t1/instances/i1/secrets";

function stub(secrets: unknown[]) {
  const calls: { method: string; url: string; body?: string }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      const method = init?.method ?? "GET";
      calls.push({
        method,
        url: new URL(url, "http://flur.test").pathname,
        body: init?.body ? String(init.body) : undefined,
      });
      if (method === "GET") return Response.json(secrets);
      if (method === "PUT") {
        return Response.json({ name: "password", set: true, updated_at: "2026-11-14T10:00:00Z" });
      }
      return new Response(null, { status: 204 });
    }),
  );
  return calls;
}

function show() {
  render(
    <NextIntlClientProvider locale="de" messages={{ ui, errors, modules: { ...modules, example } }}>
      <QueryClientProvider client={makeQueryClient()}>
        <ToastProvider>
          <InstanceSecrets tenantId="t1" instanceId="i1" moduleType="example" />
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>,
  );
}

describe("InstanceSecrets", () => {
  it("shows the module's secret as not set and stores a value once", async () => {
    const calls = stub([{ name: "password", set: false, updated_at: null }]);
    const user = userEvent.setup();
    show();
    expect(await screen.findByText("Nicht gesetzt")).toBeTruthy();
    const field = screen.getByLabelText("Passwort") as HTMLInputElement;
    expect(field.type).toBe("password");
    await user.type(field, "hunter2");
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() =>
      expect(calls.find((call) => call.method === "PUT")).toEqual({
        method: "PUT",
        url: `${LIST}/password`,
        body: JSON.stringify({ value: "hunter2" }),
      }),
    );
    // The value leaves the form as soon as it is stored.
    await waitFor(() => expect(field.value).toBe(""));
  });

  it("shows when a secret was set, never its value, and removes it after confirmation", async () => {
    const calls = stub([{ name: "password", set: true, updated_at: "2026-11-13T10:00:00Z" }]);
    const user = userEvent.setup();
    show();
    expect(await screen.findByText(/Gesetzt am/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Ersetzen" })).toHaveProperty("disabled", true);
    await user.click(screen.getByRole("button", { name: "Entfernen" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(
      Array.from(dialog.querySelectorAll("button")).find(
        (b) => b.textContent === "Entfernen",
      ) as HTMLElement,
    );
    await waitFor(() =>
      expect(
        calls.some((call) => call.method === "DELETE" && call.url === `${LIST}/password`),
      ).toBe(true),
    );
  });

  it("renders nothing for a module without secrets", async () => {
    stub([]);
    show();
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
    expect(screen.queryByText("Geheimnisse")).toBeNull();
  });
});
