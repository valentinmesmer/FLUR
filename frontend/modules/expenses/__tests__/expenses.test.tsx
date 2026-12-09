// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { type ReactNode, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TileSizeProvider, ToastProvider } from "@/components/ui";
// Polyfills for the Radix primitives jsdom lacks (pointer capture, scrolling).
import "@/components/ui/test-utils";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import coreErrors from "@/messages/de/errors.json";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import ui from "@/messages/de/ui.json";
import { ModuleHost, type ModuleInstance, type TileSize } from "@/module-sdk";
import type { ExpensesConfig } from "../config";
import type { Entry, EntryPage, Overview } from "../entries";
import messages from "../messages/de.json";
import { Tile } from "../Tile";
import { Widget } from "../Widget";

beforeEach(() => {
  // Friday 20 November 2026; only the date is faked, timers keep running.
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-20T10:00:00Z") });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function instance(): ModuleInstance<ExpensesConfig> {
  return {
    id: "i1",
    module_type: "expenses",
    name: "WG-Kasse",
    enabled: true,
    available: true,
    config: {},
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

const OVERVIEW: Overview = {
  currency: "EUR",
  total_spent_cents: 3000,
  balances: [
    {
      resident_id: "r1",
      name: "Anna",
      moved_out: false,
      balance_cents: 2000,
      paid_cents: 3000,
      share_cents: 1000,
    },
    {
      resident_id: "r2",
      name: "Ben",
      moved_out: false,
      balance_cents: -1000,
      paid_cents: 0,
      share_cents: 1000,
    },
    {
      resident_id: "r3",
      name: "Cem",
      moved_out: false,
      balance_cents: -1000,
      paid_cents: 0,
      share_cents: 1000,
    },
  ],
  settlements: [
    { from_id: "r2", to_id: "r1", amount_cents: 1000 },
    { from_id: "r3", to_id: "r1", amount_cents: 1000 },
  ],
};

const EVEN: Overview = {
  ...OVERVIEW,
  balances: OVERVIEW.balances.map((balance) => ({ ...balance, balance_cents: 0 })),
  settlements: [],
};

const NOTHING: Overview = { ...OVERVIEW, total_spent_cents: 0, balances: [], settlements: [] };

const GROCERIES: Entry = {
  id: "e1",
  kind: "expense",
  title: "Wocheneinkauf",
  amount_cents: 3000,
  payer_id: "r1",
  payer_name: "Anna",
  spent_on: "2026-11-19",
  split: "equal",
  shares: [
    { resident_id: "r1", name: "Anna", amount_cents: 1000 },
    { resident_id: "r2", name: "Ben", amount_cents: 1000 },
    { resident_id: "r3", name: "Cem", amount_cents: 1000 },
  ],
};

const PAID_BACK: Entry = {
  id: "e2",
  kind: "transfer",
  title: null,
  amount_cents: 500,
  payer_id: "r2",
  payer_name: "Ben",
  spent_on: "2026-11-18",
  split: "amounts",
  shares: [{ resident_id: "r1", name: "Anna", amount_cents: 500 }],
};

const REFUND: Entry = {
  id: "e3",
  kind: "income",
  title: "Kaution zurück",
  amount_cents: 900,
  payer_id: "r2",
  payer_name: "Ben",
  spent_on: "2026-11-17",
  split: "shares",
  shares: [
    { resident_id: "r1", name: "Anna", amount_cents: 600, weight: 2 },
    { resident_id: "r2", name: "Ben", amount_cents: 300, weight: 1 },
  ],
};

const ENTRIES: EntryPage = { page: 1, page_size: 50, total: 2, items: [GROCERIES, PAID_BACK] };

const RESIDENTS = [
  { id: "r1", display_name: "Anna", nickname: null },
  { id: "r2", display_name: "Ben", nickname: null },
  { id: "r3", display_name: "Cem", nickname: null },
];

function Providers({ children, kiosk = false }: { children: ReactNode; kiosk?: boolean }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { expenses: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost
            tenantId="t1"
            actorKind={kiosk ? "kiosk" : "user"}
            timeZone="Europe/Berlin"
            moduleType="expenses"
          >
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

const BASE = "/api/backend/v1/tenants/t1/instances/i1/expenses";

interface Setup {
  overview?: Overview | Response;
  entries?: EntryPage;
  resident?: string | null;
}

/** The module routes and the core routes the SDK hooks call. Writes answer with the entry. */
function stub({ overview = OVERVIEW, entries = ENTRIES, resident = "r1" }: Setup = {}) {
  const fetchMock = vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    if (url === "/api/backend/v1/me") {
      return Response.json({
        user: {},
        global_admin: false,
        memberships: [
          { tenant_id: "t1", slug: "wg", name: "WG", role: "member", resident_id: resident },
        ],
      });
    }
    if (url.includes("/residents")) return Response.json(RESIDENTS);
    if (method === "GET" && url === `${BASE}/overview`) {
      return overview instanceof Response ? overview.clone() : Response.json(overview);
    }
    if (method === "GET" && url.startsWith(`${BASE}/entries?`)) return Response.json(entries);
    if (method === "DELETE") return new Response(null, { status: 204 });
    if (url.startsWith(`${BASE}/entries`)) return Response.json({ ...GROCERIES, id: "new" });
    return new Response(null, { status: 404 });
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function writes(fetchMock: ReturnType<typeof stub>, method: string) {
  return fetchMock.mock.calls.filter(
    ([, init]) => (init as RequestInit | undefined)?.method === method,
  );
}

function body(call: unknown): unknown {
  return JSON.parse(String(((call as [string, RequestInit])[1] as RequestInit).body));
}

function show(kiosk = false) {
  return render(
    <Providers kiosk={kiosk}>
      <Widget instance={instance()} />
    </Providers>,
  );
}

describe("expenses widget: balances", () => {
  it("lists every resident with what they get or owe and marks the own row", async () => {
    stub();
    show();
    const list = await screen.findByRole("list", { name: "Salden" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(3);
    expect(within(rows[0] as HTMLElement).getByText("Anna")).toBeTruthy();
    expect(within(rows[0] as HTMLElement).getByText(/bekommt 20,00\s€/)).toBeTruthy();
    // Who is acting arrives after the balances.
    await waitFor(() =>
      expect(
        within(rows[0] as HTMLElement).getByText(/^Du · bezahlt 30,00\s€ · Anteil 10,00\s€$/),
      ).toBeTruthy(),
    );
    expect(within(rows[1] as HTMLElement).getByText(/schuldet 10,00\s€/)).toBeTruthy();
    expect(
      within(rows[1] as HTMLElement).getByText(/^bezahlt 0,00\s€ · Anteil 10,00\s€$/),
    ).toBeTruthy();
  });

  it("VG3: a resident who moved out stays listed with a marker while their balance is not 0", async () => {
    const fetchMock = stub({
      overview: {
        ...OVERVIEW,
        balances: [
          OVERVIEW.balances[0] as Overview["balances"][number],
          {
            resident_id: "r4",
            name: "Klemens",
            moved_out: true,
            balance_cents: -300,
            paid_cents: 0,
            share_cents: 300,
          },
        ],
        settlements: [{ from_id: "r4", to_id: "r1", amount_cents: 300 }],
      },
    });
    const user = userEvent.setup();
    show();
    const list = await screen.findByRole("list", { name: "Salden" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(within(rows[1] as HTMLElement).getByText("Klemens")).toBeTruthy();
    expect(within(rows[1] as HTMLElement).getByText(/ausgezogen/)).toBeTruthy();
    expect(within(rows[0] as HTMLElement).queryByText(/ausgezogen/)).toBeNull();
    // Settling the debt with them still works.
    await user.click(
      await screen.findByRole("button", {
        name: "Zahlung von Klemens an Anna als bezahlt eintragen",
      }),
    );
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    expect((body(writes(fetchMock, "POST")[0]) as { payer_id: string }).payer_id).toBe("r4");
  });

  it("shows the total and the own statistics", async () => {
    stub();
    show();
    const stats = await screen.findByRole("list", { name: "Statistik" });
    const row = (label: string) => within(stats).getByText(label).closest("li")?.textContent ?? "";
    expect(row("Gesamtausgaben")).toMatch(/30,00\s€/);
    await waitFor(() => expect(within(stats).getByText("Meine Ausgaben")).toBeTruthy());
    expect(row("Meine Ausgaben")).toMatch(/10,00\s€/);
    expect(row("Von mir bezahlt")).toMatch(/30,00\s€/);
  });

  it("suggests the settlement and records one as a transfer dated today", async () => {
    const fetchMock = stub();
    const user = userEvent.setup();
    show();
    const suggestions = await screen.findByRole("list", { name: "So wird ausgeglichen" });
    expect(within(suggestions).getByText("Ben zahlt Anna")).toBeTruthy();
    await user.click(
      within(suggestions).getByRole("button", {
        name: "Zahlung von Ben an Anna als bezahlt eintragen",
      }),
    );
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    const [url] = writes(fetchMock, "POST")[0] as [string];
    expect(url).toBe(`${BASE}/entries`);
    expect(body(writes(fetchMock, "POST")[0])).toEqual({
      kind: "transfer",
      amount_cents: 1000,
      payer_id: "r2",
      spent_on: "2026-11-20",
      split: "amounts",
      shares: [{ resident_id: "r1", amount_cents: 1000 }],
    });
    // The toast offers to undo it: that deletes the new entry.
    await user.click(await screen.findByRole("button", { name: "Rückgängig" }));
    await waitFor(() => expect(writes(fetchMock, "DELETE")).toHaveLength(1));
    expect(writes(fetchMock, "DELETE")[0]?.[0]).toBe(`${BASE}/entries/new`);
  });

  it("shows an empty state with an action before the first entry", async () => {
    stub({ overview: NOTHING });
    show();
    expect(await screen.findByText("Noch keine Ausgaben.")).toBeTruthy();
  });

  it("shows an error with a retry when the balances cannot be loaded", async () => {
    stub({ overview: Response.json({ code: "internal_error" }, { status: 500 }) });
    show();
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Erneut versuchen" })).toBeTruthy();
  });
});

describe("expenses widget: entries", () => {
  async function openEntries() {
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("tab", { name: "Ausgaben" }));
    return user;
  }

  it("lists the entries newest first with payer, people, date and amount", async () => {
    stub();
    await openEntries();
    const list = await screen.findByRole("list", { name: "Ausgaben" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(within(rows[0] as HTMLElement).getByText("Wocheneinkauf")).toBeTruthy();
    expect(
      within(rows[0] as HTMLElement).getByText("Anna hat bezahlt · 3 Personen · 19.11."),
    ).toBeTruthy();
    expect(within(rows[0] as HTMLElement).getByText(/30,00\s€/)).toBeTruthy();
    // A transfer reads "payer to receiver".
    expect(within(rows[1] as HTMLElement).getByText("Rückzahlung")).toBeTruthy();
    expect(within(rows[1] as HTMLElement).getByText("Ben an Anna · 18.11.")).toBeTruthy();
  });

  it("shows an income distinctly", async () => {
    stub({
      entries: {
        page: 1,
        page_size: 50,
        total: 2,
        items: [GROCERIES, REFUND],
      },
    });
    await openEntries();
    const rows = within(await screen.findByRole("list", { name: "Ausgaben" })).getAllByRole(
      "listitem",
    );
    expect(
      within(rows[0] as HTMLElement).getByText("Anna hat bezahlt · 3 Personen · 19.11."),
    ).toBeTruthy();
    expect(within(rows[1] as HTMLElement).getByText("Kaution zurück")).toBeTruthy();
    expect(
      within(rows[1] as HTMLElement).getByText("Einnahme · Ben hat erhalten · 2 Personen · 17.11."),
    ).toBeTruthy();
    expect(within(rows[1] as HTMLElement).getByText(/\+9,00\s€/)).toBeTruthy();
  });

  it("reopens an income split by shares with its parts", async () => {
    const fetchMock = stub({ entries: { page: 1, page_size: 50, total: 1, items: [REFUND] } });
    const user = await openEntries();
    await user.click(await screen.findByRole("button", { name: /Kaution zurück/ }));
    const dialog = await screen.findByRole("dialog", { name: "Einnahme ändern" });
    expect(within(dialog).getByRole("combobox", { name: /Erhalten von/ }).textContent).toContain(
      "Ben",
    );
    expect(
      within(dialog).getByRole("radio", { name: "Nach Anteilen" }).getAttribute("aria-checked"),
    ).toBe("true");
    expect(
      (within(dialog).getByRole("textbox", { name: "Anteile von Anna" }) as HTMLInputElement).value,
    ).toBe("2");
    expect(
      (within(dialog).getByRole("textbox", { name: "Anteile von Ben" }) as HTMLInputElement).value,
    ).toBe("1");
    // Cem was not involved.
    expect(
      (within(dialog).getByRole("textbox", { name: "Anteile von Cem" }) as HTMLInputElement).value,
    ).toBe("");
    expect(within(dialog).queryByRole("radio", { name: "Rückzahlung" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PUT")).toHaveLength(1));
    expect(body(writes(fetchMock, "PUT")[0])).toEqual({
      kind: "income",
      title: "Kaution zurück",
      amount_cents: 900,
      payer_id: "r2",
      spent_on: "2026-11-17",
      split: "shares",
      weights: [
        { resident_id: "r1", weight: 2 },
        { resident_id: "r2", weight: 1 },
      ],
    });
  });

  it("says so when there are no entries yet and offers more only while there are some", async () => {
    stub({ entries: { page: 1, page_size: 50, total: 0, items: [] } });
    await openEntries();
    expect((await screen.findAllByText("Noch keine Ausgaben.")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Mehr laden" })).toBeNull();
  });

  it("offers to load the next page when there are more entries", async () => {
    const fetchMock = stub({ entries: { ...ENTRIES, total: 60 } });
    const user = await openEntries();
    await user.click(await screen.findByRole("button", { name: "Mehr laden" }));
    await waitFor(() =>
      expect(
        fetchMock.mock.calls.some(([url]) => url === `${BASE}/entries?page=2&page_size=50`),
      ).toBe(true),
    );
  });

  it("V4: old entries show the real names of residents who moved out", async () => {
    stub({
      entries: {
        page: 1,
        page_size: 50,
        total: 1,
        items: [
          {
            ...GROCERIES,
            id: "old",
            payer_id: "r4",
            payer_name: "Klemens",
            shares: [{ resident_id: "r4", name: "Klemens", amount_cents: 3000 }],
          },
        ],
      },
    });
    await openEntries();
    expect(await screen.findByText("Klemens hat bezahlt · 1 Person · 19.11.")).toBeTruthy();
  });

  it("changes an entry with PUT and deletes it after a confirmation that names it", async () => {
    const fetchMock = stub();
    const user = await openEntries();
    await user.click(await screen.findByRole("button", { name: /Wocheneinkauf/ }));
    const dialog = await screen.findByRole("dialog", { name: "Ausgabe ändern" });
    const title = within(dialog).getByRole("textbox", { name: /Wofür/ }) as HTMLInputElement;
    expect(title.value).toBe("Wocheneinkauf");
    expect(
      (within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }) as HTMLInputElement).value,
    ).toBe("30,00");
    await user.clear(title);
    await user.type(title, "Großeinkauf");
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PUT")).toHaveLength(1));
    expect(writes(fetchMock, "PUT")[0]?.[0]).toBe(`${BASE}/entries/e1`);
    expect(body(writes(fetchMock, "PUT")[0])).toEqual({
      kind: "expense",
      title: "Großeinkauf",
      amount_cents: 3000,
      payer_id: "r1",
      spent_on: "2026-11-19",
      split: "equal",
      participants: ["r1", "r2", "r3"],
    });

    await user.click(await screen.findByRole("button", { name: /Wocheneinkauf/ }));
    await user.click(
      within(await screen.findByRole("dialog", { name: "Ausgabe ändern" })).getByRole("button", {
        name: "Löschen",
      }),
    );
    const confirm = await screen.findByRole("alertdialog");
    expect(within(confirm).getByText(/„Wocheneinkauf“ wird aus der Kasse entfernt/)).toBeTruthy();
    await user.click(within(confirm).getByRole("button", { name: "Eintrag löschen" }));
    await waitFor(() => expect(writes(fetchMock, "DELETE")).toHaveLength(1));
    expect(writes(fetchMock, "DELETE")[0]?.[0]).toBe(`${BASE}/entries/e1`);
  });
});

describe("expenses entry dialog", () => {
  it("VG6: editing an old expense keeps a participant who moved out selected", async () => {
    const fetchMock = stub({
      entries: {
        page: 1,
        page_size: 50,
        total: 1,
        items: [
          {
            ...GROCERIES,
            shares: [
              { resident_id: "r1", name: "Anna", amount_cents: 1500 },
              { resident_id: "r4", name: "Klemens", amount_cents: 1500 },
            ],
          },
        ],
      },
    });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("tab", { name: "Ausgaben" }));
    await user.click(await screen.findByRole("button", { name: /Wocheneinkauf/ }));
    const dialog = await screen.findByRole("dialog", { name: "Ausgabe ändern" });
    const klemens = within(dialog).getByRole("checkbox", { name: "Klemens" });
    expect(klemens.getAttribute("aria-checked")).toBe("true");
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PUT")).toHaveLength(1));
    expect((body(writes(fetchMock, "PUT")[0]) as { participants: string[] }).participants).toEqual([
      "r1",
      "r4",
    ]);
  });

  it("VG1: a resident who moved out is not offered in a new entry", async () => {
    stub();
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Eintrag" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintrag hinzufügen" });
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    // The residents endpoint only returns who lives in the flat today.
    expect(within(dialog).queryByRole("checkbox", { name: "Klemens" })).toBeNull();
    expect(within(dialog).getAllByRole("checkbox")).toHaveLength(3);
  });

  async function openDialog() {
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Eintrag" }));
    return { user, dialog: await screen.findByRole("dialog", { name: "Eintrag hinzufügen" }) };
  }

  it("adds an expense split equally; the own resident pays and everybody is preselected", async () => {
    const fetchMock = stub();
    const { user, dialog } = await openDialog();
    // A title and a valid amount are required.
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    expect(await within(dialog).findByText("Bitte einen Titel eingeben.")).toBeTruthy();
    expect(within(dialog).getByText(/Bitte einen Betrag über 0/)).toBeTruthy();
    expect(writes(fetchMock, "POST")).toHaveLength(0);

    await user.type(within(dialog).getByRole("textbox", { name: /Wofür/ }), "Pizza");
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "10,5");
    expect(
      within(dialog).getByText("Anna hat bezahlt · heute · gleichmäßig auf 3 Personen"),
    ).toBeTruthy();
    expect(within(dialog).queryByRole("checkbox")).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    expect(within(dialog).getByRole("combobox", { name: /Bezahlt von/ }).textContent).toContain(
      "Anna",
    );
    for (const name of ["Anna", "Ben", "Cem"]) {
      expect(within(dialog).getByRole("checkbox", { name }).getAttribute("aria-checked")).toBe(
        "true",
      );
    }
    await user.click(within(dialog).getByRole("checkbox", { name: "Cem" }));
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    expect(body(writes(fetchMock, "POST")[0])).toEqual({
      kind: "expense",
      title: "Pizza",
      amount_cents: 1050,
      payer_id: "r1",
      spent_on: "2026-11-20",
      split: "equal",
      participants: ["r1", "r2"],
    });
  });

  it("standard expense: title and amount only, the defaults are sent", async () => {
    const fetchMock = stub();
    const { user, dialog } = await openDialog();
    expect(within(dialog).queryByRole("combobox")).toBeNull();
    await user.type(within(dialog).getByRole("textbox", { name: /Wofür/ }), "Brot");
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "3");
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    expect(body(writes(fetchMock, "POST")[0])).toEqual({
      kind: "expense",
      title: "Brot",
      amount_cents: 300,
      payer_id: "r1",
      spent_on: "2026-11-20",
      split: "equal",
      participants: ["r1", "r2", "r3"],
    });
  });

  it("an existing entry opens with all details shown", async () => {
    stub();
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("tab", { name: "Ausgaben" }));
    await user.click(await screen.findByRole("button", { name: /Wocheneinkauf/ }));
    const dialog = await screen.findByRole("dialog", { name: /ändern/ });
    expect(within(dialog).getByRole("combobox", { name: /Bezahlt von/ })).toBeTruthy();
    expect(within(dialog).queryByRole("button", { name: "Anpassen" })).toBeNull();
  });

  it("splits by amounts with a live remainder and refuses amounts that do not add up", async () => {
    const fetchMock = stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    await user.type(within(dialog).getByRole("textbox", { name: /Wofür/ }), "Kino");
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "10");
    await user.click(within(dialog).getByRole("radio", { name: "Beträge" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Betrag von Anna" }), "6,80");
    expect(within(dialog).getByText(/noch 3,20\s€ zu verteilen/)).toBeTruthy();

    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    expect(
      await within(dialog).findByText("Die Beträge ergeben nicht den Gesamtbetrag."),
    ).toBeTruthy();
    expect(writes(fetchMock, "POST")).toHaveLength(0);

    await user.type(within(dialog).getByRole("textbox", { name: "Betrag von Ben" }), "3,20");
    expect(within(dialog).getByText("Alles verteilt.")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    expect(body(writes(fetchMock, "POST")[0])).toMatchObject({
      split: "amounts",
      amount_cents: 1000,
      shares: [
        { resident_id: "r1", amount_cents: 680 },
        { resident_id: "r2", amount_cents: 320 },
      ],
    });
  });

  it("splits by shares: everybody starts with one part, a blank part leaves somebody out", async () => {
    const fetchMock = stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    await user.type(within(dialog).getByRole("textbox", { name: /Wofür/ }), "Miete");
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "10");
    await user.click(within(dialog).getByRole("radio", { name: "Nach Anteilen" }));
    const anna = within(dialog).getByRole("textbox", { name: "Anteile von Anna" });
    expect((anna as HTMLInputElement).value).toBe("1");
    await user.clear(anna);
    await user.type(anna, "2");
    await user.clear(within(dialog).getByRole("textbox", { name: "Anteile von Cem" }));
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    expect(body(writes(fetchMock, "POST")[0])).toEqual({
      kind: "expense",
      title: "Miete",
      amount_cents: 1000,
      payer_id: "r1",
      spent_on: "2026-11-20",
      split: "shares",
      weights: [
        { resident_id: "r1", weight: 2 },
        { resident_id: "r2", weight: 1 },
      ],
    });
  });

  it("refuses parts that are not whole numbers from 1 to 100", async () => {
    const fetchMock = stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    await user.type(within(dialog).getByRole("textbox", { name: /Wofür/ }), "Miete");
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "10");
    await user.click(within(dialog).getByRole("radio", { name: "Nach Anteilen" }));
    const anna = within(dialog).getByRole("textbox", { name: "Anteile von Anna" });
    await user.clear(anna);
    await user.type(anna, "101");
    expect(within(dialog).getByText("ungültig")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    expect(
      await within(dialog).findByText("Bitte ganze Anteile von 1 bis 100 eingeben."),
    ).toBeTruthy();
    expect(writes(fetchMock, "POST")).toHaveLength(0);
  });

  it("adds an income received by somebody and splits it equally", async () => {
    const fetchMock = stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("radio", { name: "Einnahme" }));
    expect(
      within(dialog).getByText(/Anna hat erhalten · heute · gleichmäßig auf 3 Personen/),
    ).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    expect(within(dialog).getByRole("combobox", { name: /Erhalten von/ })).toBeTruthy();
    await user.type(within(dialog).getByRole("textbox", { name: /Wofür/ }), "Kaution zurück");
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "1.234,56");
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    expect(body(writes(fetchMock, "POST")[0])).toEqual({
      kind: "income",
      title: "Kaution zurück",
      amount_cents: 123_456,
      payer_id: "r1",
      spent_on: "2026-11-20",
      split: "equal",
      participants: ["r1", "r2", "r3"],
    });
  });

  it("adds a transfer by hand: no title or split, only payer and receiver", async () => {
    const fetchMock = stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("radio", { name: "Rückzahlung" }));
    expect(within(dialog).queryByRole("textbox", { name: /Wofür/ })).toBeNull();
    expect(within(dialog).queryByRole("radio", { name: "Gleichmäßig" })).toBeNull();
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "5");
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    expect(await within(dialog).findByText(/jemand anderen/)).toBeTruthy();
    await user.click(within(dialog).getByRole("combobox", { name: /An/ }));
    await user.click(await screen.findByRole("option", { name: "Ben" }));
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    expect(body(writes(fetchMock, "POST")[0])).toEqual({
      kind: "transfer",
      amount_cents: 500,
      payer_id: "r1",
      spent_on: "2026-11-20",
      split: "amounts",
      shares: [{ resident_id: "r2", amount_cents: 500 }],
    });
  });

  it("shows the name of every resident next to its input in both split modes", async () => {
    stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    for (const mode of ["Nach Anteilen", "Beträge"]) {
      await user.click(within(dialog).getByRole("radio", { name: mode }));
      for (const name of ["Anna", "Ben", "Cem"]) {
        const input = within(dialog).getByRole("textbox", {
          name: mode === "Beträge" ? `Betrag von ${name}` : `Anteile von ${name}`,
        });
        const row = input.parentElement?.parentElement as HTMLElement;
        expect(within(row).getByText(name)).toBeTruthy();
        // The input sits in its own fixed column, so it can never squeeze the name away.
        expect(input.parentElement?.className).toMatch(
          /\bw-24\b.*\bshrink-0\b|\bshrink-0\b.*\bw-24\b/,
        );
      }
    }
  });

  it("shows the resulting amount per person live for a split by shares", async () => {
    stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "10");
    await user.click(within(dialog).getByRole("radio", { name: "Nach Anteilen" }));
    const row = (name: string) =>
      within(dialog).getByRole("textbox", { name: `Anteile von ${name}` }).parentElement
        ?.parentElement as HTMLElement;
    // 1:1:1 of 10,00: the leftover cent goes to the first.
    expect(within(row("Anna")).getByText(/3,34\s€/)).toBeTruthy();
    expect(within(row("Ben")).getByText(/3,33\s€/)).toBeTruthy();
    const anna = within(dialog).getByRole("textbox", { name: "Anteile von Anna" });
    await user.clear(anna);
    await user.type(anna, "2");
    await user.clear(within(dialog).getByRole("textbox", { name: "Anteile von Cem" }));
    // 2:1 of 10,00 is 6,67 / 3,33; Cem is out.
    expect(within(row("Anna")).getByText(/6,67\s€/)).toBeTruthy();
    expect(within(row("Ben")).getByText(/3,33\s€/)).toBeTruthy();
    expect(within(row("Cem")).getByText("–")).toBeTruthy();
    expect(row("Cem").className).toMatch(/opacity-60/);
    // Zero also leaves somebody out; garbage is flagged and does not crash.
    await user.type(within(dialog).getByRole("textbox", { name: "Anteile von Cem" }), "0");
    expect(within(row("Cem")).getByText("–")).toBeTruthy();
    await user.clear(anna);
    await user.type(anna, "x");
    expect(within(row("Anna")).getByText("ungültig")).toBeTruthy();
    // Changing the total updates the amounts.
    await user.clear(anna);
    await user.type(anna, "1");
    const total = within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ });
    await user.clear(total);
    await user.type(total, "1.234,56");
    expect(within(row("Anna")).getByText(/617,28\s€/)).toBeTruthy();
  });

  it("keeps the typed parts when switching between the split modes", async () => {
    stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "10");
    await user.click(within(dialog).getByRole("radio", { name: "Beträge" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Betrag von Anna" }), "4");
    await user.click(within(dialog).getByRole("radio", { name: "Nach Anteilen" }));
    const weight = within(dialog).getByRole("textbox", { name: "Anteile von Ben" });
    await user.clear(weight);
    await user.type(weight, "3");
    await user.click(within(dialog).getByRole("radio", { name: "Beträge" }));
    expect(
      (within(dialog).getByRole("textbox", { name: "Betrag von Anna" }) as HTMLInputElement).value,
    ).toBe("4");
    expect(within(dialog).getByText(/noch 6,00\s€ zu verteilen/)).toBeTruthy();
    await user.click(within(dialog).getByRole("radio", { name: "Nach Anteilen" }));
    expect(
      (within(dialog).getByRole("textbox", { name: "Anteile von Ben" }) as HTMLInputElement).value,
    ).toBe("3");
  });

  it("keeps the remainder right while typing odd amounts and without a total", async () => {
    stub();
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    await user.click(within(dialog).getByRole("radio", { name: "Beträge" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Betrag von Anna" }), "12,5");
    expect(within(dialog).getByText("Erst den Gesamtbetrag eingeben.")).toBeTruthy();
    const total = within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ });
    await user.type(total, "1.234,56");
    expect(within(dialog).getByText(/noch 1\.222,06\s€ zu verteilen/)).toBeTruthy();
    await user.clear(total);
    await user.type(total, "10");
    expect(within(dialog).getByText(/2,50\s€ zu viel verteilt/)).toBeTruthy();
    await user.type(within(dialog).getByRole("textbox", { name: "Betrag von Ben" }), "abc");
    expect(
      within(dialog).getByRole("textbox", { name: "Betrag von Ben" }).getAttribute("aria-invalid"),
    ).toBe("true");
  });

  it("shows a rejection of the split by the backend at the split section", async () => {
    const fetchMock = stub();
    const base = fetchMock.getMockImplementation() as (
      u: string,
      i?: RequestInit,
    ) => Promise<Response>;
    fetchMock.mockImplementation(async (url, init) =>
      init?.method === "POST"
        ? Response.json(
            {
              code: "validation_failed",
              status: 422,
              meta: { errors: [{ path: "shares", code: "split_mismatch" }] },
            },
            { status: 422 },
          )
        : base(url, init),
    );
    const { user, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Anpassen" }));
    await user.type(within(dialog).getByRole("textbox", { name: /Wofür/ }), "Kino");
    await user.type(within(dialog).getByRole("textbox", { name: /Betrag \(EUR\)/ }), "10");
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert.textContent).toBe("Die Beträge ergeben nicht den Gesamtbetrag.");
  });

  it("reopens an entry split by amounts with exactly its amounts", async () => {
    const fetchMock = stub({
      entries: {
        page: 1,
        page_size: 50,
        total: 1,
        items: [
          {
            ...GROCERIES,
            split: "amounts",
            amount_cents: 1050,
            shares: [
              { resident_id: "r1", name: "Anna", amount_cents: 650 },
              { resident_id: "r3", name: "Cem", amount_cents: 400 },
            ],
          },
        ],
      },
    });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("tab", { name: "Ausgaben" }));
    await user.click(await screen.findByRole("button", { name: /Wocheneinkauf/ }));
    const dialog = await screen.findByRole("dialog", { name: "Ausgabe ändern" });
    const value = (name: string) =>
      (within(dialog).getByRole("textbox", { name }) as HTMLInputElement).value;
    expect(value("Betrag von Anna")).toBe("6,50");
    expect(value("Betrag von Ben")).toBe("");
    expect(value("Betrag von Cem")).toBe("4,00");
    expect(within(dialog).getByText("Alles verteilt.")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PUT")).toHaveLength(1));
    expect(body(writes(fetchMock, "PUT")[0])).toMatchObject({
      split: "amounts",
      amount_cents: 1050,
      shares: [
        { resident_id: "r1", amount_cents: 650 },
        { resident_id: "r3", amount_cents: 400 },
      ],
    });
  });

  it("a kiosk has no resident of its own: the payer is chosen from the list", async () => {
    stub({ resident: null });
    const user = userEvent.setup();
    show(true);
    await user.click(await screen.findByRole("button", { name: "Eintrag" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintrag hinzufügen" });
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: /Bezahlt von/ }).textContent).toContain(
        "Anna",
      ),
    );
  });
});

describe("expenses tile", () => {
  function tile(size: TileSize, kiosk = false) {
    return render(
      <Providers kiosk={kiosk}>
        <TileSizeProvider size={size}>
          <Tile instance={instance()} />
        </TileSizeProvider>
      </Providers>,
    );
  }

  it("1x1 shows the own balance with its meaning", async () => {
    stub();
    tile("1x1");
    expect(await screen.findByText("bekommst du")).toBeTruthy();
    expect(screen.getByText("20,00")).toBeTruthy();
    expect(screen.getByText("€")).toBeTruthy();
  });

  it("2x1 shows the sign in the summary and the settlements the resident is part of", async () => {
    stub({ resident: "r2" });
    tile("2x1");
    expect(await screen.findByText(/−10,00\s€/)).toBeTruthy();
    expect(screen.getByText("An Anna")).toBeTruthy();
  });

  it("a kiosk shows the total of the open settlements at 1x1", async () => {
    stub({ resident: null });
    tile("1x1", true);
    expect(await screen.findByText("offen")).toBeTruthy();
    expect(screen.getByText("20,00")).toBeTruthy();
  });

  it("a kiosk sees the open settlements of everybody", async () => {
    stub({ resident: null });
    tile("2x1", true);
    expect(await screen.findByText("2 Ausgleiche")).toBeTruthy();
    expect(screen.getByText("Ben an Anna")).toBeTruthy();
    expect(screen.getByText("Cem an Anna")).toBeTruthy();
  });

  it("says so when everything is even, when nothing was entered and when unreachable", async () => {
    stub({ overview: EVEN });
    tile("2x1");
    expect(await screen.findByText("Alles ausgeglichen.")).toBeTruthy();
    cleanup();
    stub({ overview: NOTHING });
    tile("2x1");
    expect(await screen.findByText("Noch keine Ausgaben.")).toBeTruthy();
    cleanup();
    stub({ overview: Response.json({ code: "internal_error" }, { status: 500 }) });
    tile("2x1");
    expect(await screen.findByText("Ausgaben nicht erreichbar")).toBeTruthy();
  });
});
