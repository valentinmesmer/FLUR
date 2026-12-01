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
import clock from "@/modules/clock/messages/de.json";
import { ViewEditor } from "./ViewEditor";
import { layoutOf, moveInOrder } from "./view-model";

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
  module_type: "clock",
  name,
  enabled: true,
  available: true,
  config: {},
  config_version: 1,
  created_at: created,
  updated_at: created,
});

const DEFAULT_ITEMS: object[] = [{ instance_id: "a", size: "1x1" }];

function stub(items = DEFAULT_ITEMS) {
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
        source: "tenant",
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

function show(kind: "tenant" | "personal") {
  return render(
    <NextIntlClientProvider locale="de" messages={{ ui, errors, views, modules: { clock } }}>
      <QueryClientProvider client={makeQueryClient()}>
        <ToastProvider>
          <ViewEditor tenantId="t1" kind={kind} />
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>,
  );
}

const GRID = "Startbildschirm";
const LIST = "Widgets in Reihenfolge";

/** jsdom renders the grid (from `sm`) and the list (below), so queries are scoped to one of them. */
const grid = () => within(screen.getByRole("list", { name: GRID }));
const list = () => within(screen.getByRole("list", { name: LIST }));
const names = () =>
  list()
    .getAllByRole("listitem")
    .map((row) => row.querySelector("p")?.textContent);

describe("moveInOrder", () => {
  const flow = layoutOf(
    (["1x1", "1x1", "4x2", "2x1"] as const).map((size, index) => ({
      id: "ABCD".charAt(index),
      size,
    })),
  );
  const gaps = layoutOf([
    { id: "A", size: "1x1", col: 3, row: 0 },
    { id: "B", size: "2x2", col: 0, row: 2 },
    { id: "C", size: "1x1", col: 3, row: 5 },
  ]);

  it.each([
    ["wide up", flow, "C", -1, "ACBD"],
    ["wide down", flow, "C", 1, "ABDC"],
    ["small down", flow, "A", 1, "BACD"],
    ["small up past wide", flow, "D", -1, "ABDC"],
    ["first up", flow, "A", -1, "ABCD"],
    ["last down", flow, "D", 1, "ABCD"],
    ["free positions", gaps, "C", -1, "ACB"],
  ] as const)("%s", (_, placed, id, step, expected) => {
    const result = [...moveInOrder(placed, id, step)].sort(
      (a, b) => a.row - b.row || a.col - b.col,
    );
    expect(result.map((widget) => widget.id).join("")).toBe(expected);
  });
});

describe("ViewEditor", () => {
  it("adds a widget from the gallery in a chosen size and saves the tenant view with kiosk settings", async () => {
    const puts = stub();
    const user = userEvent.setup();
    show("tenant");
    expect(await screen.findByRole("list", { name: GRID })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Widget hinzufügen" }));
    const gallery = await screen.findByRole("dialog");
    expect(within(gallery).getByText("neu")).toBeTruthy();
    await user.click(within(gallery).getByRole("button", { name: "Küche hinzufügen" }));
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({
      url: expect.stringMatching(/\/api\/backend\/v1\/tenants\/t1\/views\/tenant$/),
      body: {
        items: [
          { instance_id: "a", size: "1x1" },
          { instance_id: "b", size: "2x1" },
        ],
        kiosk: { theme: "auto", dark_from: "22:00", dark_to: "06:00" },
      },
    });
  });

  it("changes the size of a widget at its block", async () => {
    const puts = stub();
    const user = userEvent.setup();
    show("tenant");
    await screen.findByRole("list", { name: GRID });
    await user.click(grid().getByRole("button", { name: /Größe von .* ändern/ }));
    await user.click(screen.getByLabelText("2 × 2"));
    expect(screen.queryByLabelText("2 × 2")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({ body: { items: [{ instance_id: "a", size: "2x2" }] } });
  });

  it("removes a widget; personal views send no kiosk settings", async () => {
    const puts = stub();
    const user = userEvent.setup();
    show("personal");
    await screen.findByRole("list", { name: GRID });
    expect(screen.queryByText("Kiosk")).toBeNull();
    await user.click(grid().getByRole("button", { name: "Flur entfernen" }));
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({
      url: expect.stringMatching(/\/views\/me$/),
      body: { items: [] },
    });
    expect((puts[0] as { body: object }).body).not.toHaveProperty("kiosk");
  });

  it("reorders in the phone list and saves positions in the new reading order", async () => {
    const puts = stub([
      { instance_id: "b", size: "2x1", col: 2, row: 1 },
      { instance_id: "a", size: "1x1", col: 0, row: 0 },
    ]);
    const user = userEvent.setup();
    show("personal");
    await screen.findByRole("list", { name: LIST });
    expect(names()).toEqual(["Flur", "Küche"]);
    const disabled = (name: string) =>
      (list().getByRole("button", { name }) as HTMLButtonElement).disabled;
    expect(disabled("Flur nach oben")).toBe(true);
    expect(disabled("Küche nach unten")).toBe(true);
    await user.click(list().getByRole("button", { name: "Küche nach oben" }));
    expect(names()).toEqual(["Küche", "Flur"]);
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({
      body: {
        items: [
          { instance_id: "b", size: "2x1", col: 0, row: 0 },
          { instance_id: "a", size: "1x1", col: 2, row: 0 },
        ],
      },
    });
  });

  it("changes the size and removes a widget in the phone list", async () => {
    const puts = stub();
    const user = userEvent.setup();
    show("tenant");
    await screen.findByRole("list", { name: LIST });
    await user.click(list().getByRole("combobox", { name: "Größe" }));
    await user.click(await screen.findByRole("option", { name: "2 × 2" }));
    await user.click(screen.getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(puts).toHaveLength(1));
    expect(puts[0]).toMatchObject({ body: { items: [{ instance_id: "a", size: "2x2" }] } });

    await user.click(list().getByRole("button", { name: "Flur entfernen" }));
    expect(screen.queryByRole("list", { name: LIST })).toBeNull();
  });
});
