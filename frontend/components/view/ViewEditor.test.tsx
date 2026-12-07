// SPDX-License-Identifier: MIT
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "@/components/ui";
import { makeQueryClient } from "@/lib/query";
import errors from "@/messages/de/errors.json";
import ui from "@/messages/de/ui.json";
import views from "@/messages/de/views.json";
import transit from "@/modules/transit/messages/de.json";
import { ViewEditor } from "./ViewEditor";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.scrollIntoView ??= () => {};

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const instance = (id: string, name: string, created = "2026-01-01T00:00:00Z") => ({
  id,
  module_type: "transit",
  name,
  enabled: true,
  available: true,
  config: {},
  config_version: 1,
  created_at: created,
  updated_at: created,
});

const DEFAULT_ITEMS: object[] = [{ instance_id: "a", size: "1x1", col: 0, row: 0 }];

/** Which view the API answers: the tenant view (`kiosk`) or a personal one of a layout. */
type Answer = { source: "tenant" | "personal"; layout: string };

function stub(items = DEFAULT_ITEMS, answer?: Answer) {
  const puts: unknown[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      if (init?.method === "PUT") {
        puts.push({ url, body: JSON.parse(String(init.body)) });
        return Response.json({ source: "tenant", document: {}, skipped: [], updated_at: null });
      }
      if (url.endsWith("/instances")) {
        return Response.json([
          instance("a", "Flur"),
          instance("b", "Küche", "2026-06-01T00:00:00Z"),
        ]);
      }
      return Response.json({
        source: answer?.source ?? "tenant",
        layout: answer?.layout ?? (url.includes("/views/me/") ? "desktop" : "kiosk"),
        skipped: [],
        updated_at: "2026-03-01T00:00:00Z",
        document: {
          items,
          kiosk: { theme: "auto", dark_from: "22:00", dark_to: "06:00" },
        },
      });
    }),
  );
  return puts;
}

/** The device: a phone below 40 rem, else a computer or tablet. */
function device(layout: "phone" | "desktop") {
  vi.stubGlobal("matchMedia", () => ({
    matches: layout === "desktop",
    addEventListener() {},
    removeEventListener() {},
  }));
}

function show(kind: "tenant" | "personal") {
  return render(
    <NextIntlClientProvider locale="de" messages={{ ui, errors, views, modules: { transit } }}>
      <QueryClientProvider client={makeQueryClient()}>
        <ToastProvider>
          <ViewEditor tenantId="t1" kind={kind} />
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>,
  );
}

const GRID = "Startbildschirm";

const grid = () => within(screen.getByRole("list", { name: GRID }));

describe("ViewEditor", () => {
  it("adds a widget from the gallery and saves the kiosk view with kiosk settings", async () => {
    const puts = stub();
    const user = userEvent.setup();
    device("desktop");
    show("tenant");
    expect(await screen.findByRole("list", { name: GRID })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Widget hinzufügen" }));
    const gallery = await screen.findByRole("dialog");
    expect(within(gallery).getByText("neu")).toBeTruthy();
    await user.click(within(gallery).getByRole("button", { name: "Küche hinzufügen" }));
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({
      url: expect.stringMatching(/\/views\/tenant\/kiosk$/),
      body: {
        items: [
          { instance_id: "a", size: "1x1", col: 0, row: 0 },
          { instance_id: "b", size: "2x1", col: 1, row: 0 },
        ],
        kiosk: { theme: "auto", dark_from: "22:00", dark_to: "06:00" },
      },
    });
  });

  it("changes the size of a widget at its block", async () => {
    const puts = stub();
    const user = userEvent.setup();
    device("desktop");
    show("tenant");
    await screen.findByRole("list", { name: GRID });
    await user.click(grid().getByRole("button", { name: /Größe von .* ändern/ }));
    await user.click(screen.getByLabelText("2 × 2"));
    expect(screen.queryByLabelText("2 × 2")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({ body: { items: [{ instance_id: "a", size: "2x2" }] } });
  });

  it("edits the desktop view on a computer; personal views send no kiosk settings", async () => {
    const puts = stub();
    const user = userEvent.setup();
    device("desktop");
    show("personal");
    await screen.findByRole("list", { name: GRID });
    expect(screen.queryByText("Kiosk")).toBeNull();
    expect(screen.queryByRole("tablist")).toBeNull();
    expect(screen.getByText(/Ansicht für Computer und Tablet/)).toBeTruthy();
    await user.click(grid().getByRole("button", { name: "Flur entfernen" }));
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({
      url: expect.stringMatching(/\/views\/me\/desktop$/),
      body: { items: [] },
    });
    expect((puts[0] as { body: object }).body).not.toHaveProperty("kiosk");
  });

  it("edits the phone view on a phone: the kiosk view, on two columns, is the start", async () => {
    const puts = stub(
      [
        { instance_id: "b", size: "2x1", col: 2, row: 1 },
        { instance_id: "a", size: "4x1", col: 0, row: 0 },
      ],
      { source: "tenant", layout: "kiosk" },
    );
    const user = userEvent.setup();
    device("phone");
    show("personal");
    await screen.findByRole("list", { name: GRID });
    expect(screen.getByText(/Ansicht für dein Handy/)).toBeTruthy();
    await user.click(grid().getByRole("button", { name: "Flur entfernen" }));
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({
      url: expect.stringMatching(/\/views\/me\/phone$/),
      body: { items: [{ instance_id: "b", size: "2x1", col: 0, row: 1 }] },
    });
  });

  it("offers only sizes that fit two columns on a phone", async () => {
    stub([{ instance_id: "a", size: "1x1", col: 0, row: 0 }]);
    const user = userEvent.setup();
    device("phone");
    show("personal");
    await screen.findByRole("list", { name: GRID });
    await user.click(grid().getByRole("button", { name: /Größe von .* ändern/ }));
    expect(screen.getByLabelText("2 × 2")).toBeTruthy();
    expect(screen.queryByLabelText("4 × 1")).toBeNull();
    expect(screen.queryByLabelText("3 × 1")).toBeNull();
  });

  it("switches the preview format of the kiosk view without touching the draft", async () => {
    stub();
    const user = userEvent.setup();
    device("desktop");
    show("tenant");
    const tab = (name: string) => screen.getByRole("tab", { name });
    await screen.findByRole("list", { name: GRID });
    expect(tab("Tablet hoch").getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("list", { name: GRID }).closest(".max-w-3xl")).toBeTruthy();

    await user.click(tab("Volle Breite"));
    expect(screen.getByRole("list", { name: GRID }).closest(".max-w-3xl")).toBeNull();

    await user.click(tab("Tablet quer"));
    expect(screen.getByRole("list", { name: GRID }).closest(".max-w-5xl")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Speichern" }).hasAttribute("disabled")).toBe(true);
  });
});
