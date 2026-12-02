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
import type { CalendarConfig } from "../config";
import { type Calendar, type Entry, type KindInfo, markTicked } from "../entries";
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

function instance(config: CalendarConfig = {}): ModuleInstance<CalendarConfig> {
  return {
    id: "i1",
    module_type: "calendar",
    name: "Kalender",
    enabled: true,
    available: true,
    config,
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

function entry(over: Partial<Entry> & Pick<Entry, "kind">): Entry {
  return {
    id: null,
    title: null,
    starts_on: "2026-11-20",
    ends_on: "2026-11-20",
    resident_id: null,
    resident_name: null,
    age: null,
    done_on: null,
    series_id: null,
    recurrence: null,
    can_edit: false,
    can_complete: false,
    ...over,
  };
}

const KINDS: KindInfo[] = [
  {
    kind: "todo",
    can_create: true,
    residents: [],
    shape: {
      title: "required",
      resident: "forbidden",
      spans_days: false,
      completable: true,
      repeatable: true,
    },
  },
  { kind: "birthday", can_create: false, residents: [], shape: null },
  {
    kind: "absence",
    can_create: true,
    residents: [{ id: "r1", name: "Anna" }],
    shape: {
      title: "optional",
      resident: "required",
      spans_days: true,
      completable: false,
      repeatable: false,
    },
  },
];

const CALENDAR: Calendar = {
  today: "2026-11-20",
  kinds: KINDS,
  entries: [
    entry({
      id: "abs",
      kind: "absence",
      title: "Urlaub",
      starts_on: "2026-11-18",
      ends_on: "2026-11-22",
      resident_id: "r2",
      resident_name: "Ben",
    }),
    entry({
      id: "todo",
      kind: "todo",
      title: "Altglas wegbringen",
      can_edit: true,
      can_complete: true,
    }),
    entry({
      kind: "birthday",
      starts_on: "2026-11-25",
      ends_on: "2026-11-25",
      resident_id: "r1",
      resident_name: "Anna",
      age: 28,
    }),
  ],
};

function Providers({ children }: { children: ReactNode }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { calendar: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost tenantId="t1" actorKind="user" timeZone="Europe/Berlin" moduleType="calendar">
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

const BASE = "/api/backend/v1/tenants/t1/instances/i1";

/** The module routes: any range answers with `state`; writes answer with an empty object. */
function stub(initial: Calendar | Response) {
  let state = initial;
  const fetchMock = vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    if (method === "GET" && url.startsWith(`${BASE}/entries?`)) {
      return state instanceof Response ? state.clone() : Response.json(state);
    }
    if (method === "DELETE") return new Response(null, { status: 204 });
    const ticked = url.match(/\/entries\/([^/]+)$/);
    if (method === "PATCH" && ticked && !(state instanceof Response)) {
      const { done } = JSON.parse(String(init?.body)) as { done?: boolean };
      if (done !== undefined) state = markTicked(state, ticked[1] ?? "", done) ?? state;
    }
    if (url.startsWith(`${BASE}/entries`)) return Response.json({}, { status: 200 });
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

function show() {
  return render(
    <Providers>
      <Widget instance={instance()} />
    </Providers>,
  );
}

describe("calendar widget", () => {
  it("lists the month from today on and reaches back for what is overdue", async () => {
    const fetchMock = stub(CALENDAR);
    show();
    expect(await screen.findByText("November 2026")).toBeTruthy();
    const today = await screen.findByRole("list", { name: "Heute" });
    expect(fetchMock.mock.calls[0]?.[0]).toBe(`${BASE}/entries?from=2026-08-01&to=2026-11-30`);
    const rows = within(today).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    // The absence began earlier, is listed once under today and says until when.
    expect(within(rows[0] as HTMLElement).getByText("Ben ist abwesend")).toBeTruthy();
    expect(within(rows[0] as HTMLElement).getByText("Urlaub · bis So., 22.11.")).toBeTruthy();
    expect(screen.getAllByText("Ben ist abwesend")).toHaveLength(1);
    // A birthday carries the age and cannot be changed.
    const later = screen.getByRole("list", { name: "Mi., 25. November" });
    expect(within(later).getByText("Anna hat Geburtstag")).toBeTruthy();
    expect(within(later).getByText("wird 28")).toBeTruthy();
    expect(within(later).queryByRole("button")).toBeNull();
    // Nothing to go back to and nothing earlier.
    expect(screen.queryByRole("button", { name: "Heute" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Frühere anzeigen" })).toBeNull();
  });

  it("puts overdue todos first and hides what is over until asked", async () => {
    const todo = (id: string, title: string, day: string, done_on: string | null) =>
      entry({ id, kind: "todo", title, starts_on: day, ends_on: day, done_on, can_complete: true });
    stub({
      ...CALENDAR,
      entries: [
        todo("done", "Bad putzen", "2026-11-17", "2026-11-17"),
        todo("late", "Müll rausbringen", "2026-11-18", null),
        todo("next", "Pflanzen gießen", "2026-11-21", null),
      ],
    });
    const user = userEvent.setup();
    show();
    const overdue = await screen.findByRole("list", { name: "Überfällig" });
    expect(within(overdue).getByText("Müll rausbringen")).toBeTruthy();
    expect(within(overdue).getByText("Mi., 18.11.")).toBeTruthy();
    expect(screen.getByRole("list", { name: "Morgen" })).toBeTruthy();
    expect(screen.queryByText("Bad putzen")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Frühere anzeigen" }));
    expect(
      within(screen.getByRole("list", { name: "Di., 17. November" })).getByText("Bad putzen"),
    ).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Frühere ausblenden" }));
    expect(screen.queryByText("Bad putzen")).toBeNull();
    // Ticking an overdue todo leaves it in place, without the badge.
    await user.click(
      within(overdue).getByRole("checkbox", { name: "Müll rausbringen als erledigt markieren" }),
    );
    const ticked = await screen.findByRole("checkbox", {
      name: "Müll rausbringen wieder auf offen setzen",
    });
    const group = screen.getByRole("list", { name: "Überfällig" });
    expect(group.contains(ticked)).toBe(true);
    expect(within(group).queryByText("Überfällig")).toBeNull();
  });

  it("moves through the months, asks for each one and finds the way back", async () => {
    const fetchMock = stub(CALENDAR);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Nächster Monat" }));
    expect(await screen.findByText("Dezember 2026")).toBeTruthy();
    // The stubbed entries do not touch December.
    expect(await screen.findByText("In diesem Monat ist nichts eingetragen.")).toBeTruthy();
    expect(
      fetchMock.mock.calls.some(([url]) => url === `${BASE}/entries?from=2026-12-01&to=2026-12-31`),
    ).toBe(true);
    // A new entry starts on the first of the shown month.
    await user.click(screen.getByRole("button", { name: "Eintragen" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintragen" });
    await user.type(within(dialog).getByRole("textbox", { name: /Was ist zu tun/ }), "Kehren");
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    const [, init] = writes(fetchMock, "POST")[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toMatchObject({ starts_on: "2026-12-01" });
    await user.click(await screen.findByRole("button", { name: "Heute" }));
    expect(await screen.findByText("November 2026")).toBeTruthy();
    expect(await screen.findByRole("list", { name: "Heute" })).toBeTruthy();
  });

  it("ticks a todo at once and posts it", async () => {
    const fetchMock = stub(CALENDAR);
    const user = userEvent.setup();
    show();
    await user.click(
      await screen.findByRole("checkbox", { name: "Altglas wegbringen als erledigt markieren" }),
    );
    expect(
      await screen.findByRole("checkbox", { name: "Altglas wegbringen wieder auf offen setzen" }),
    ).toBeTruthy();
    await waitFor(() => expect(writes(fetchMock, "PATCH")).toHaveLength(1));
    const [url, init] = writes(fetchMock, "PATCH")[0] as [string, RequestInit];
    expect(url).toBe(`${BASE}/entries/todo`);
    expect(JSON.parse(String(init.body))).toEqual({ done: true });
  });

  it("offers changing only what the caller may change", async () => {
    stub(CALENDAR);
    show();
    expect(await screen.findByRole("button", { name: "Altglas wegbringen ändern" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Ben ist abwesend ändern" })).toBeNull();
  });

  it("adds a todo for today", async () => {
    const fetchMock = stub(CALENDAR);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Eintragen" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintragen" });
    // Both kinds can be entered, the first one is preselected.
    expect(within(dialog).getByRole("combobox", { name: "Art" })).toBeTruthy();
    // A todo needs a text.
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    expect(await within(dialog).findByText("Bitte einen Text eingeben.")).toBeTruthy();
    await user.type(within(dialog).getByRole("textbox", { name: /Was ist zu tun/ }), "Bad lüften");
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    const [url, init] = writes(fetchMock, "POST")[0] as [string, RequestInit];
    expect(url).toBe(`${BASE}/entries`);
    expect(JSON.parse(String(init.body))).toEqual({
      kind: "todo",
      title: "Bad lüften",
      starts_on: "2026-11-20",
    });
  });

  it("shows no add button when nothing can be entered", async () => {
    stub({ ...CALENDAR, kinds: KINDS.map((info) => ({ ...info, can_create: false })) });
    show();
    await screen.findByText("November 2026");
    expect(screen.queryByRole("button", { name: "Eintragen" })).toBeNull();
  });

  it("changes a todo and deletes it after a confirmation that names it", async () => {
    const fetchMock = stub(CALENDAR);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Altglas wegbringen ändern" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintrag ändern" });
    const title = within(dialog).getByRole("textbox", {
      name: /Was ist zu tun/,
    }) as HTMLInputElement;
    expect(title.value).toBe("Altglas wegbringen");
    await user.clear(title);
    await user.type(title, "Glas und Papier");
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PATCH")).toHaveLength(1));
    const [url, init] = writes(fetchMock, "PATCH")[0] as [string, RequestInit];
    expect(url).toBe(`${BASE}/entries/todo`);
    expect(JSON.parse(String(init.body))).toEqual({
      title: "Glas und Papier",
      starts_on: "2026-11-20",
      scope: "this",
    });

    await user.click(await screen.findByRole("button", { name: "Altglas wegbringen ändern" }));
    await user.click(
      within(await screen.findByRole("dialog", { name: "Eintrag ändern" })).getByRole("button", {
        name: "Löschen",
      }),
    );
    const confirm = await screen.findByRole("alertdialog");
    expect(
      within(confirm).getByText(/„Altglas wegbringen“ wird aus dem Kalender entfernt/),
    ).toBeTruthy();
    await user.click(within(confirm).getByRole("button", { name: "Eintrag löschen" }));
    await waitFor(() => expect(writes(fetchMock, "DELETE")).toHaveLength(1));
    expect(writes(fetchMock, "DELETE")[0]?.[0]).toBe(`${BASE}/entries/todo?scope=this`);
  });

  it("adds a repeating todo with its rule", async () => {
    const fetchMock = stub(CALENDAR);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Eintragen" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintragen" });
    await user.type(within(dialog).getByRole("textbox", { name: /Was ist zu tun/ }), "Bad putzen");
    // No end day until the todo repeats.
    expect(within(dialog).queryByText("Endet am")).toBeNull();
    await user.click(within(dialog).getByRole("combobox", { name: "Wiederholen" }));
    await user.click(await screen.findByRole("option", { name: "Alle 2 Wochen" }));
    expect(within(dialog).getByText("Endet am")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Eintragen" }));
    await waitFor(() => expect(writes(fetchMock, "POST")).toHaveLength(1));
    const [, init] = writes(fetchMock, "POST")[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toEqual({
      kind: "todo",
      title: "Bad putzen",
      starts_on: "2026-11-20",
      recurrence: { frequency: "weekly", interval: 2 },
    });
  });

  it("changes a whole series and deletes the later occurrences after asking", async () => {
    const series = entry({
      id: "bad",
      kind: "todo",
      title: "Bad putzen",
      can_edit: true,
      can_complete: true,
      series_id: "s1",
      recurrence: { frequency: "weekly", interval: 1, until: null },
    });
    const fetchMock = stub({ ...CALENDAR, entries: [series] });
    const user = userEvent.setup();
    show();
    expect(await screen.findByText("Wöchentlich")).toBeTruthy();
    await user.click(await screen.findByRole("button", { name: "Bad putzen ändern" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintrag ändern" });
    await user.click(within(dialog).getByRole("radio", { name: "Die ganze Serie" }));
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PATCH")).toHaveLength(1));
    const [, init] = writes(fetchMock, "PATCH")[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toMatchObject({ scope: "series" });

    await user.click(await screen.findByRole("button", { name: "Bad putzen ändern" }));
    const again = await screen.findByRole("dialog", { name: "Eintrag ändern" });
    await user.click(within(again).getByRole("radio", { name: "Diesen und alle folgenden" }));
    await user.click(within(again).getByRole("button", { name: "Löschen" }));
    const confirm = await screen.findByRole("alertdialog");
    expect(within(confirm).getByText(/ab diesem Tag aus dem Kalender entfernt/)).toBeTruthy();
    await user.click(within(confirm).getByRole("button", { name: "Eintrag löschen" }));
    await waitFor(() => expect(writes(fetchMock, "DELETE")).toHaveLength(1));
    expect(writes(fetchMock, "DELETE")[0]?.[0]).toBe(`${BASE}/entries/bad?scope=this_and_future`);
  });

  it("makes a single todo repeat from the change dialog", async () => {
    const fetchMock = stub(CALENDAR);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Altglas wegbringen ändern" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintrag ändern" });
    expect(within(dialog).queryByRole("radio")).toBeNull();
    await user.click(within(dialog).getByRole("combobox", { name: "Wiederholen" }));
    await user.click(await screen.findByRole("option", { name: "Monatlich" }));
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PATCH")).toHaveLength(1));
    const [, init] = writes(fetchMock, "PATCH")[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toMatchObject({
      recurrence: { frequency: "monthly", interval: 1 },
    });
  });

  it("does not offer repeating for an entry that already repeats", async () => {
    stub({
      ...CALENDAR,
      entries: [
        entry({
          id: "bad",
          kind: "todo",
          title: "Bad putzen",
          can_edit: true,
          can_complete: true,
          series_id: "s1",
          recurrence: { frequency: "weekly", interval: 1, until: null },
        }),
      ],
    });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Bad putzen ändern" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintrag ändern" });
    expect(within(dialog).queryByRole("combobox", { name: "Wiederholen" })).toBeNull();
  });

  it("says that nothing is left when the month is over for today", async () => {
    const past = { starts_on: "2026-11-02", ends_on: "2026-11-02", done_on: "2026-11-02" };
    stub({ ...CALENDAR, entries: [entry({ id: "d", kind: "todo", title: "Kehren", ...past })] });
    show();
    expect(
      await screen.findByText("Ab heute ist in diesem Monat nichts mehr eingetragen."),
    ).toBeTruthy();
  });

  it("says so when the calendar shows no kind at all", async () => {
    stub({ ...CALENDAR, kinds: [], entries: [] });
    show();
    expect(await screen.findByText(/Dieser Kalender zeigt nichts/)).toBeTruthy();
  });

  it("shows an error with a retry while nothing is loaded", async () => {
    stub(Response.json({ code: "internal_error", status: 500 }, { status: 500 }));
    show();
    expect(await screen.findByRole("button", { name: /erneut|Nochmal|Wiederholen/i })).toBeTruthy();
  });
});

describe("calendar tile", () => {
  function tile(size: TileSize) {
    return render(
      <Providers>
        <TileSizeProvider size={size}>
          <Tile instance={instance()} />
        </TileSizeProvider>
      </Providers>,
    );
  }

  it("1x1 counts today's entries and lists nothing", async () => {
    stub(CALENDAR);
    tile("1x1");
    expect(await screen.findByText("Einträge heute")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
    expect(screen.queryByText("Anna hat Geburtstag")).toBeNull();
  });

  it("2x1 says the count in the header and lists the entries", async () => {
    stub(CALENDAR);
    tile("2x1");
    expect(await screen.findByText("2 heute")).toBeTruthy();
    expect(screen.queryByText("Einträge heute")).toBeNull();
    expect(screen.queryByText("2")).toBeNull();
    expect(screen.getAllByText("Ben ist abwesend").length).toBeGreaterThan(0);
  });

  it("2x2 lists what is coming up with its day", async () => {
    const fetchMock = stub(CALENDAR);
    tile("2x2");
    // The renderer keeps a hidden copy of the list to measure it, so every text shows twice.
    expect((await screen.findAllByText("Anna hat Geburtstag")).length).toBeGreaterThan(0);
    expect(screen.queryByText("2")).toBeNull();
    expect(screen.getAllByText("Mi., 25.11.").length).toBeGreaterThan(0);
    // Today's lines carry no day; an absence that began earlier counts as today.
    expect(screen.queryByText("Fr., 20.11.")).toBeNull();
    expect(screen.getAllByText("Ben ist abwesend").length).toBeGreaterThan(0);
    expect(fetchMock.mock.calls[0]?.[0]).toBe(`${BASE}/entries?from=2026-08-01&to=2026-12-03`);
  });

  it("TLG16: nothing today, one entry tomorrow says so and labels the line with its day", async () => {
    stub({
      ...CALENDAR,
      entries: [
        entry({
          id: "t",
          kind: "todo",
          title: "Müll",
          starts_on: "2026-11-21",
          ends_on: "2026-11-21",
        }),
      ],
    });
    tile("2x1");
    expect(await screen.findByText("Heute nichts geplant")).toBeTruthy();
    expect(screen.getAllByText("morgen").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Müll").length).toBeGreaterThan(0);
  });

  it("2x2 groups Heute, Morgen and Nächste Tage", async () => {
    stub({
      ...CALENDAR,
      entries: [
        ...CALENDAR.entries,
        entry({
          id: "t2",
          kind: "todo",
          title: "Müll",
          starts_on: "2026-11-21",
          ends_on: "2026-11-21",
        }),
      ],
    });
    tile("2x2");
    await screen.findAllByText("Müll");
    expect(screen.getAllByRole("listitem").map((row) => row.textContent)).toEqual([
      "Heute",
      "Ben ist abwesendUrlaub · bis So., 22.11.",
      "Altglas wegbringen",
      "Morgen",
      "Müll",
      "Nächste Tage",
      "Mi., 25.11.Anna hat Geburtstagwird 28",
    ]);
  });

  it("leaves a done todo out", async () => {
    const todo = CALENDAR.entries[1] as Entry;
    stub({ ...CALENDAR, entries: [{ ...todo, done_on: "2026-11-20" }] });
    tile("2x2");
    expect(await screen.findByText("In den nächsten zwei Wochen nichts eingetragen.")).toBeTruthy();
  });

  const OVERDUE = entry({
    id: "bio",
    kind: "todo",
    title: "Biomüll",
    starts_on: "2026-11-17",
    ends_on: "2026-11-17",
  });

  it("2x1 lists overdue todos with their day in the detail before today's entries", async () => {
    stub({ ...CALENDAR, entries: [...CALENDAR.entries, OVERDUE] });
    tile("2x1");
    expect(await screen.findByText("1 überfällig · 2 heute")).toBeTruthy();
    expect(screen.getAllByText("Biomüll").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Di., 17.11.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Überfällig").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Altglas wegbringen").length).toBeGreaterThan(0);
  });

  it("1x2 shows overdue and today together, the badge marking the overdue one", async () => {
    stub({ ...CALENDAR, entries: [...CALENDAR.entries, OVERDUE] });
    tile("1x2");
    expect((await screen.findAllByText("Biomüll")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Altglas wegbringen").length).toBeGreaterThan(0);
    // One cell wide shows no detail, so the badge is what says it is overdue.
    expect(screen.getAllByText("Überfällig").length).toBeGreaterThan(0);
    expect(screen.queryByText("Di., 17.11.")).toBeNull();
  });

  it("2x2 puts overdue todos first in Heute", async () => {
    stub({ ...CALENDAR, entries: [...CALENDAR.entries, OVERDUE] });
    tile("2x2");
    await screen.findAllByText("Biomüll");
    expect(screen.getAllByRole("listitem").map((row) => row.textContent)).toEqual([
      "Heute",
      "BiomüllDi., 17.11.Überfällig",
      "Ben ist abwesendUrlaub · bis So., 22.11.",
      "Altglas wegbringen",
      "Nächste Tage",
      "Mi., 25.11.Anna hat Geburtstagwird 28",
    ]);
  });

  it("2x2 gives every row of a group the same shape and every todo its repeat rule", async () => {
    const every3 = { frequency: "daily" as const, interval: 3, until: null };
    stub({
      ...CALENDAR,
      entries: [
        { ...OVERDUE, recurrence: every3 },
        entry({ id: "bio2", kind: "todo", title: "Biomüll", recurrence: every3 }),
        entry({
          id: "bio3",
          kind: "todo",
          title: "Biomüll",
          starts_on: "2026-11-23",
          ends_on: "2026-11-23",
          recurrence: every3,
        }),
      ],
    });
    tile("2x2");
    await screen.findAllByText("1 überfällig · 1 heute");
    expect(screen.getAllByRole("listitem").map((row) => row.textContent)).toEqual([
      "Heute",
      "BiomüllDi., 17.11. · Alle 3 TageÜberfällig",
      "BiomüllAlle 3 Tage",
      "Nächste Tage",
      "Mo., 23.11.BiomüllAlle 3 Tage",
    ]);
  });

  it("1x1 counts overdue todos with today's entries", async () => {
    stub({ ...CALENDAR, entries: [...CALENDAR.entries, OVERDUE] });
    tile("1x1");
    expect(await screen.findByText("Heute und überfällig")).toBeTruthy();
    expect(screen.getByText("3")).toBeTruthy();
  });

  it("only overdue todos say so instead of nothing today", async () => {
    stub({ ...CALENDAR, entries: [OVERDUE] });
    tile("2x1");
    expect(await screen.findByText("1 überfällig")).toBeTruthy();
  });

  it("nothing today but later entries shows a zero", async () => {
    stub({ ...CALENDAR, entries: [CALENDAR.entries[2] as Entry] });
    tile("1x1");
    expect(await screen.findByText("0")).toBeTruthy();
  });

  it("nothing in two weeks is said in words, also at 1x1", async () => {
    stub({ ...CALENDAR, entries: [] });
    tile("1x1");
    expect(await screen.findByText("In den nächsten zwei Wochen nichts eingetragen.")).toBeTruthy();
  });

  it("an unreachable calendar is said in words", async () => {
    stub(Response.json({ code: "internal_error", status: 500 }, { status: 500 }));
    tile("1x1");
    expect(await screen.findByText("Kalender nicht erreichbar")).toBeTruthy();
  });
});
