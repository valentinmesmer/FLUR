// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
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
import {
  ApiError,
  type ApiSchemas,
  ModuleHost,
  type ModuleInstance,
  type TileSize,
} from "@/module-sdk";
import { ConfigForm } from "../ConfigForm";
import type { BringConfig } from "../config";
import { sortItems } from "../items";
import messages from "../messages/de.json";
import { Tile } from "../Tile";
import { Widget } from "../Widget";

type ListContents = ApiSchemas["ListContents"];

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const CONFIG: BringConfig = {
  email: "flat@example.org",
  list_uuid: "6f1c2b1e-3d4a-4b5c-8d6e-7f8a9b0c1d2e",
  show_recently: false,
};

function instance(config: BringConfig = CONFIG): ModuleInstance<BringConfig> {
  return {
    id: "i1",
    module_type: "bring",
    name: "Einkauf",
    enabled: true,
    available: true,
    config,
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

const LIST: ListContents = {
  purchase: [
    { name: "Milch", specification: ["1 l"] },
    { name: "Brot", specification: ["vollkorn", "bio"] },
  ],
  recently: [],
};

function Providers({ children }: { children: ReactNode }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { bring: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost tenantId="t1" actorKind="user" timeZone="Europe/Berlin" moduleType="bring">
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

const BASE = "/api/backend/v1/tenants/t1/instances/i1";

/**
 * A stateful stand-in for the Bring! module routes: the list changes with the writes, so refetches
 * after a mutation show the new state.
 */
function nameIn(init?: RequestInit): string {
  return (JSON.parse(String(init?.body)) as { name: string }).name;
}

function stubBring(initial: ListContents = LIST) {
  let state: ListContents = structuredClone(initial);
  const move = (from: "purchase" | "recently", to: "purchase" | "recently", name: string) => {
    const item = state[from].find((entry) => entry.name.toLowerCase() === name.toLowerCase());
    if (!item) return false;
    state = {
      ...state,
      [from]: state[from].filter((entry) => entry !== item),
      [to]: [item, ...state[to]],
    };
    return true;
  };
  const fetchMock = vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    const path = url.replace(BASE, "");
    if (method === "GET" && path === "/list") return Response.json(state);
    if (method === "POST" && path === "/items") return new Response(null, { status: 204 });
    if (method === "POST" && path === "/items/purchased") {
      move("purchase", "recently", nameIn(init));
      return new Response(null, { status: 204 });
    }
    if (method === "POST" && path === "/items/restore") {
      move("recently", "purchase", nameIn(init));
      return new Response(null, { status: 204 });
    }
    if (method === "PUT" && path === "/items/specification") {
      const body = JSON.parse(String(init?.body)) as { name: string; specification: string[] };
      state = {
        ...state,
        purchase: state.purchase.map((entry) =>
          entry.name === body.name ? { ...entry, specification: body.specification } : entry,
        ),
      };
      return new Response(null, { status: 204 });
    }
    return new Response(null, { status: 404 });
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function callsTo(fetchMock: ReturnType<typeof stubBring>, method: string, suffix: string) {
  return fetchMock.mock.calls.filter(
    ([url, init]) => (init?.method ?? "GET") === method && url.endsWith(suffix),
  );
}

function show(config: BringConfig = CONFIG) {
  return render(
    <Providers>
      <Widget instance={instance(config)} />
    </Providers>,
  );
}

describe("bring widget states and list", () => {
  it("shows the to-buy items alphabetically with their specification", async () => {
    stubBring();
    show();
    const list = await screen.findByRole("list", { name: "Einkauf" });
    const names = within(list)
      .getAllByRole("checkbox")
      .map((box) => box.getAttribute("aria-label"));
    expect(names).toEqual(["Brot als gekauft markieren", "Milch als gekauft markieren"]);
    expect(screen.getByText("vollkorn, bio")).toBeTruthy();
  });

  it("empty: one sentence and the action to add an item", async () => {
    stubBring({ purchase: [], recently: [] });
    show();
    expect(await screen.findByText("Die Liste ist leer.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Artikel hinzufügen" })).toBeTruthy();
  });

  it("error: names the cause (bring_auth_failed) without a retry loop", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(
        async () =>
          new Response(
            JSON.stringify({
              type: "about:blank",
              title: "bring_auth_failed",
              status: 502,
              code: "bring_auth_failed",
            }),
            { status: 502, headers: { "content-type": "application/problem+json" } },
          ),
      ),
    );
    show();
    expect(
      await screen.findByText(
        "Bring! hat die Anmeldung abgelehnt. Prüfe die E-Mail-Adresse und das Passwort des Moduls.",
      ),
    ).toBeTruthy();
  });
});

describe("bring writes", () => {
  it("tapping the checkbox marks the item bought at once, the toast offers undo, undo restores it", async () => {
    const name = "Seife (Honig-Milch/ neutral)";
    const fetchMock = stubBring({ purchase: [{ name, specification: [] }], recently: [] });
    const user = userEvent.setup();
    show();
    const label = `${name} als gekauft markieren`;
    await user.click(await screen.findByRole("checkbox", { name: label }));
    expect(screen.queryByRole("checkbox", { name: label })).toBeNull();
    expect(await screen.findByText(`${name} ist gekauft.`)).toBeTruthy();
    const bought = callsTo(fetchMock, "POST", "/items/purchased");
    expect(bought).toHaveLength(1);
    expect(nameIn(bought[0]?.[1])).toBe(name);

    await user.click(screen.getByRole("button", { name: "Rückgängig" }));
    const restored = callsTo(fetchMock, "POST", "/items/restore");
    expect(restored).toHaveLength(1);
    expect(nameIn(restored[0]?.[1])).toBe(name);
    expect(await screen.findByRole("checkbox", { name: label })).toBeTruthy();
  });

  it("adds an item with specification tags as one body", async () => {
    const fetchMock = stubBring({ purchase: [], recently: [] });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Artikel hinzufügen" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByRole("textbox", { name: "Artikel" }), "Butter");
    await user.type(within(dialog).getByRole("textbox", { name: "Angabe" }), "1 Packung{enter}");
    await user.click(within(dialog).getByRole("button", { name: "Hinzufügen" }));
    await vi.waitFor(() => expect(callsTo(fetchMock, "POST", "/items")).toHaveLength(1));
    const body = JSON.parse(String(callsTo(fetchMock, "POST", "/items")[0]?.[1]?.body));
    expect(body).toEqual({ name: "Butter", specification: ["1 Packung"] });
  });

  it("a specification tag may not contain a comma", async () => {
    const fetchMock = stubBring({ purchase: [], recently: [] });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Artikel hinzufügen" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByRole("textbox", { name: "Angabe" }), "eins, zwei");
    await user.click(within(dialog).getByRole("button", { name: "Angabe hinzufügen" }));
    expect(within(dialog).getByText("Eine Angabe darf kein Komma enthalten.")).toBeTruthy();
    expect(within(dialog).queryByText("eins, zwei")).toBeNull();
    expect(callsTo(fetchMock, "POST", "/items")).toHaveLength(0);
  });

  it("edits the specification with the item name and the tags in the body", async () => {
    const fetchMock = stubBring();
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Angaben zu Brot bearbeiten" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Angabe vollkorn entfernen" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Angabe" }), "dinkel{enter}");
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await vi.waitFor(() =>
      expect(callsTo(fetchMock, "PUT", "/items/specification")).toHaveLength(1),
    );
    const body = JSON.parse(
      String(callsTo(fetchMock, "PUT", "/items/specification")[0]?.[1]?.body),
    );
    expect(body).toEqual({ name: "Brot", specification: ["bio", "dinkel"] });
  });
});

describe("bring config form", () => {
  function form(
    props: Partial<Parameters<typeof ConfigForm>[0]> & { post?: () => Promise<unknown> } = {},
  ) {
    const onChange = vi.fn();
    const post = vi.fn(props.post ?? (async () => [{ list_uuid: "aaaa", name: "Haushalt" }]));
    render(
      <Providers>
        <ConfigForm
          instanceId="i1"
          value={CONFIG}
          onChange={onChange}
          schema={{}}
          errors={props.errors ?? []}
          helpers={{ get: vi.fn(), post } as unknown as Parameters<typeof ConfigForm>[0]["helpers"]}
        />
      </Providers>,
    );
    return { onChange, post };
  }

  it("loads the account lists for the instance and email, and picks one by uuid", async () => {
    const { onChange, post } = form();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Listen laden" }));
    await user.click(await screen.findByRole("button", { name: "Haushalt" }));
    expect(post).toHaveBeenCalledWith("/lists", {
      instance_id: "i1",
      email: "flat@example.org",
    });
    expect(onChange).toHaveBeenCalledWith(expect.objectContaining({ list_uuid: "aaaa" }));
  });

  it("a rejected login shows the Bring! message in the lists section", async () => {
    const { post } = form({
      post: async () => {
        throw new ApiError({ status: 502, code: "bring_auth_failed", detail: null, meta: null });
      },
    });
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Listen laden" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(post).toHaveBeenCalledTimes(1);
  });

  it("a password that is not set yet is reported in the lists section", async () => {
    form({
      post: async () => {
        throw new ApiError({ status: 409, code: "secret_missing", detail: null, meta: null });
      },
    });
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Listen laden" }));
    expect(await screen.findByText("Dieses Geheimnis ist noch nicht gesetzt.")).toBeTruthy();
  });

  it("has no password or secret field: the password is an instance secret", () => {
    form();
    expect(screen.queryByLabelText(/Passwort|Geheimnis/)).toBeNull();
  });

  it("toggles showing recently bought items", () => {
    const { onChange } = form();
    fireEvent.click(screen.getByRole("switch", { name: "Zuletzt gekauft anzeigen" }));
    expect(onChange).toHaveBeenCalledWith(expect.objectContaining({ show_recently: true }));
  });
});

function names(count: number): ListContents {
  return {
    purchase: Array.from({ length: count }, (_, i) => ({
      name: `Artikel ${String(i + 1).padStart(2, "0")}`,
      specification: [],
    })),
    recently: [],
  };
}

function showTile(size: TileSize) {
  return render(
    <Providers>
      <TileSizeProvider size={size}>
        <Tile instance={instance()} />
      </TileSizeProvider>
    </Providers>,
  );
}

describe("bring tiles", () => {
  it("1x1: the count with its caption and the label, no list", async () => {
    stubBring();
    showTile("1x1");
    expect(await screen.findByText("2")).toBeTruthy();
    expect(screen.getByText("Artikel zu kaufen")).toBeTruthy();
    expect(screen.getByText("Einkauf")).toBeTruthy();
    expect(screen.queryByText("Brot")).toBeNull();
  });

  it("2x1: the count as summary in the header, the names alphabetically", async () => {
    stubBring();
    showTile("2x1");
    expect((await screen.findAllByText("Brot")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Milch").length).toBeGreaterThan(0);
    expect(screen.getByText("2 Artikel")).toBeTruthy();
    expect(screen.queryByText("Artikel zu kaufen")).toBeNull();
  });

  it("2x2: summary, items with their specification, as many as fit, no figure", async () => {
    stubBring(names(10));
    showTile("2x2");
    expect(await screen.findByText("Artikel 08")).toBeTruthy();
    expect(screen.queryByText("Artikel 09")).toBeNull(); // eight rows without layout (TL5)
    expect(screen.getByText("10 Artikel")).toBeTruthy();
    expect(screen.queryByText("10")).toBeNull();
    cleanup();
    stubBring();
    showTile("2x2");
    expect(await screen.findByText("vollkorn, bio")).toBeTruthy();
  });

  it("an empty list is one sentence, no zero", async () => {
    stubBring({ purchase: [], recently: [] });
    showTile("1x1");
    expect(await screen.findByText("Nichts zu kaufen.")).toBeTruthy();
    expect(screen.queryByText("0")).toBeNull();
  });

  it("loading shows no error, an unreachable list does", async () => {
    stubBring();
    showTile("2x1");
    expect(screen.queryByText("Liste nicht erreichbar")).toBeNull();
    await screen.findAllByText("Brot");
    cleanup();
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(null, { status: 502 })),
    );
    showTile("1x1");
    expect(await screen.findByText("Liste nicht erreichbar")).toBeTruthy();
  });
});

describe("sortItems", () => {
  it.each([
    ["case-insensitive", ["brot", "Apfel", "Chips"], ["Apfel", "brot", "Chips"]],
    ["umlauts with the de locale", ["Zucker", "Äpfel", "Butter"], ["Äpfel", "Butter", "Zucker"]],
    ["empty", [], []],
  ])("%s", (_label, input, expected) => {
    const items = input.map((name) => ({ name, specification: [] }));
    expect(sortItems(items, "de").map((item) => item.name)).toEqual(expected);
  });

  it("does not change its input", () => {
    const items = [
      { name: "b", specification: [] },
      { name: "a", specification: [] },
    ];
    sortItems(items, "de");
    expect(items[0]?.name).toBe("b");
  });
});
