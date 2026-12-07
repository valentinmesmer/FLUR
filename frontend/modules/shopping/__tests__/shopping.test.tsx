// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { type ReactNode, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TileSizeProvider, ToastProvider } from "@/components/ui";
// Polyfills for the Radix primitives jsdom lacks (pointer capture, scrolling).
import "@/components/ui/test-utils";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import coreErrors from "@/messages/de/errors.json";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import ui from "@/messages/de/ui.json";
import { ModuleHost, type ModuleInstance, type TileSize } from "@/module-sdk";
import type { ShoppingConfig } from "../config";
import { type Item, type List, markTicked, splitItems } from "../items";
import messages from "../messages/de.json";
import { Tile } from "../Tile";
import { Widget } from "../Widget";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const instance: ModuleInstance<ShoppingConfig> = {
  id: "i1",
  module_type: "shopping",
  name: "Einkauf",
  enabled: true,
  available: true,
  config: {},
  config_version: 1,
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
};

const item = (id: string, name: string, done = false, bought_by: string | null = null): Item => ({
  id,
  name,
  done,
  bought_by,
});

const LIST: List = {
  items: [item("brot", "Brot"), item("milch", "Milch"), item("eier", "Eier", true, "Anna")],
};

function Providers({ children }: { children: ReactNode }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { shopping: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost tenantId="t1" actorKind="user" timeZone="Europe/Berlin" moduleType="shopping">
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

const BASE = "/api/backend/v1/tenants/t1/instances/i1";

/** A stateful stand-in for the module routes: the list changes with the writes. */
function stubShopping(initial: List = LIST) {
  let state: List = structuredClone(initial);
  const fetchMock = vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    const path = url.replace(BASE, "");
    if (method === "GET" && path === "/items") return Response.json(state);
    if (method === "POST" && path === "/items") {
      const { name } = JSON.parse(String(init?.body)) as { name: string };
      const created = item(`new-${name}`, name);
      state = { items: [...state.items, created] };
      return Response.json(created, { status: 201 });
    }
    const id = path.replace("/items/", "");
    const found = state.items.find((entry) => entry.id === id);
    if (found && method === "PATCH") {
      const { done } = JSON.parse(String(init?.body)) as { done: boolean };
      state = { items: state.items.map((entry) => (entry === found ? { ...found, done } : entry)) };
      return Response.json({ ...found, done });
    }
    if (found && method === "DELETE") {
      state = { items: state.items.filter((entry) => entry !== found) };
      return new Response(null, { status: 204 });
    }
    return new Response(null, { status: 404 });
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function callsTo(fetchMock: ReturnType<typeof stubShopping>, method: string, suffix: string) {
  return fetchMock.mock.calls.filter(
    ([url, init]) => (init?.method ?? "GET") === method && url.endsWith(suffix),
  );
}

function show() {
  return render(
    <Providers>
      <Widget instance={instance} />
    </Providers>,
  );
}

describe("shopping widget", () => {
  it("separates what is to buy from what was bought today, with who bought it", async () => {
    stubShopping();
    show();
    const toBuy = await screen.findByRole("list", { name: "Zu kaufen" });
    expect(
      within(toBuy)
        .getAllByRole("checkbox")
        .map((box) => box.getAttribute("aria-label")),
    ).toEqual(["Brot als gekauft markieren", "Milch als gekauft markieren"]);
    const bought = screen.getByRole("list", { name: "Heute gekauft" });
    expect(
      within(bought)
        .getAllByRole("checkbox")
        .map((box) => box.getAttribute("aria-label")),
    ).toEqual(["Eier wieder auf die Liste setzen"]);
    expect(within(bought).getByText("Gekauft von Anna")).toBeTruthy();
    expect(within(toBuy).queryByText(/Gekauft von/)).toBeNull();
  });

  it("without anything bought there is no section for it", async () => {
    stubShopping({ items: [item("brot", "Brot")] });
    show();
    await screen.findByRole("list", { name: "Zu kaufen" });
    expect(screen.queryByText("Heute gekauft")).toBeNull();
  });

  it("everything bought: says nothing is left to buy above the bought items", async () => {
    stubShopping({ items: [item("eier", "Eier", true, "Anna")] });
    show();
    expect(await screen.findByText("Nichts zu kaufen.")).toBeTruthy();
    expect(screen.getByRole("list", { name: "Heute gekauft" })).toBeTruthy();
  });

  it("empty: one sentence, the field to add stays", async () => {
    stubShopping({ items: [] });
    show();
    expect(await screen.findByText("Die Liste ist leer.")).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Artikel" })).toBeTruthy();
  });

  it("error: says so and offers a retry", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(null, { status: 502 })),
    );
    show();
    expect(await screen.findByRole("button", { name: /noch einmal|Erneut/i })).toBeTruthy();
  });

  it("ticking an item off shows it ticked at once and sends the tick", async () => {
    const fetchMock = stubShopping();
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("checkbox", { name: "Brot als gekauft markieren" }));
    expect(
      await screen.findByRole("checkbox", { name: "Brot wieder auf die Liste setzen" }),
    ).toBeTruthy();
    const calls = callsTo(fetchMock, "PATCH", "/items/brot");
    expect(calls).toHaveLength(1);
    expect(JSON.parse(String(calls[0]?.[1]?.body))).toEqual({ done: true });
  });

  it("an item ticked off is put back with a tap", async () => {
    const fetchMock = stubShopping();
    const user = userEvent.setup();
    show();
    await user.click(
      await screen.findByRole("checkbox", { name: "Eier wieder auf die Liste setzen" }),
    );
    expect(
      await screen.findByRole("checkbox", { name: "Eier als gekauft markieren" }),
    ).toBeTruthy();
    expect(JSON.parse(String(callsTo(fetchMock, "PATCH", "/items/eier")[0]?.[1]?.body))).toEqual({
      done: false,
    });
  });

  it("adds a trimmed name and clears the field", async () => {
    const fetchMock = stubShopping({ items: [] });
    const user = userEvent.setup();
    show();
    const field = (await screen.findByRole("textbox", { name: "Artikel" })) as HTMLInputElement;
    expect((screen.getByRole("button", { name: "Hinzufügen" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
    await user.type(field, "  Butter {enter}");
    await vi.waitFor(() => expect(callsTo(fetchMock, "POST", "/items")).toHaveLength(1));
    expect(JSON.parse(String(callsTo(fetchMock, "POST", "/items")[0]?.[1]?.body))).toEqual({
      name: "Butter",
    });
    expect(
      await screen.findByRole("checkbox", { name: "Butter als gekauft markieren" }),
    ).toBeTruthy();
    expect(field.value).toBe("");
  });

  it("removes an item", async () => {
    const fetchMock = stubShopping();
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Milch entfernen" }));
    await vi.waitFor(() => expect(callsTo(fetchMock, "DELETE", "/items/milch")).toHaveLength(1));
    expect(screen.queryByRole("checkbox", { name: "Milch als gekauft markieren" })).toBeNull();
  });
});

function showTile(size: TileSize) {
  return render(
    <Providers>
      <TileSizeProvider size={size}>
        <Tile instance={instance} />
      </TileSizeProvider>
    </Providers>,
  );
}

describe("shopping tiles", () => {
  it("1x1: the number of items to buy with its caption, no list", async () => {
    stubShopping();
    showTile("1x1");
    expect(await screen.findByText("2")).toBeTruthy();
    expect(screen.getByText("Artikel zu kaufen")).toBeTruthy();
    expect(screen.queryByText("Brot")).toBeNull();
  });

  it("2x2: only items still to buy, one checkbox each, the count as summary", async () => {
    const fetchMock = stubShopping();
    const user = userEvent.setup();
    showTile("2x2");
    expect(await screen.findByText("2 Artikel")).toBeTruthy();
    expect(screen.queryByText("Eier")).toBeNull();
    await user.click(screen.getByRole("checkbox", { name: "Brot als gekauft markieren" }));
    await vi.waitFor(() => expect(callsTo(fetchMock, "PATCH", "/items/brot")).toHaveLength(1));
    expect(await screen.findByText("1 Artikel")).toBeTruthy();
  });

  it("everything bought: says nothing is left instead of a count of zero", async () => {
    stubShopping({ items: [item("eier", "Eier", true, "Anna")] });
    showTile("2x1");
    expect(await screen.findByText("Nichts zu kaufen.")).toBeTruthy();
    expect(screen.queryByText("Eier")).toBeNull();
  });

  it("an empty list is one sentence", async () => {
    stubShopping({ items: [] });
    showTile("1x1");
    expect(await screen.findByText("Nichts zu kaufen.")).toBeTruthy();
  });

  it("an unreachable list is told apart from a loading one", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(null, { status: 502 })),
    );
    showTile("1x1");
    expect(await screen.findByText("Liste nicht erreichbar")).toBeTruthy();
  });
});

describe("splitItems and markTicked", () => {
  it("splits into open and ticked, each in the order given", () => {
    const { open, done } = splitItems(LIST);
    expect(open.map((entry) => entry.name)).toEqual(["Brot", "Milch"]);
    expect(done.map((entry) => entry.name)).toEqual(["Eier"]);
    expect(splitItems(undefined)).toEqual({ open: [], done: [] });
  });

  it("ticks one item and leaves the rest and the input alone", () => {
    const ticked = markTicked(LIST, "brot", true);
    expect(ticked?.items.map((entry) => entry.done)).toEqual([true, false, true]);
    expect(LIST.items[0]?.done).toBe(false);
    expect(markTicked(undefined, "brot", true)).toBeUndefined();
  });
});
