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

/** Opens the add dialog, which starts with an absence, and switches it to a todo. */
async function addTodoDialog(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Eintragen" }));
  const dialog = await screen.findByRole("dialog", { name: "Eintragen" });
  await user.click(within(dialog).getByRole("combobox", { name: "Art" }));
  await user.click(await screen.findByRole("option", { name: "Aufgabe" }));
  return dialog;
}

describe("calendar widget", () => {
  it("lists today in one section, the days ahead behind a button", async () => {
    const fetchMock = stub(CALENDAR);
    const user = userEvent.setup();
    show();
    const today = await screen.findByRole("list", { name: "Heute" });
    // One fixed query: three months back, a year long.
    expect(fetchMock.mock.calls[0]?.[0]).toBe(`${BASE}/entries?from=2026-08-01&to=2027-08-01`);
    const rows = within(today).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    // The absence began earlier, is listed once under today and says until when.
    const away = rows.find((row) => within(row).queryByText("Ben ist abwesend")) as HTMLElement;
    expect(within(away).getByText("Urlaub · bis So., 22.11.")).toBeTruthy();
    expect(screen.getAllByText("Ben ist abwesend")).toHaveLength(1);
    // The birthday is ahead: collapsed until asked.
    expect(screen.queryByText("Anna hat Geburtstag")).toBeNull();
    const toggle = screen.getByRole("button", { name: /^Demnächst/ });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    await user.click(toggle);
    const later = screen.getByRole("list", { name: "Mi., 25. November" });
    expect(within(later).getByText("Anna hat Geburtstag")).toBeTruthy();
    expect(within(later).getByText("wird 28")).toBeTruthy();
    // A birthday cannot be changed.
    expect(within(later).queryByRole("button")).toBeNull();
    await user.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Anna hat Geburtstag")).toBeNull();
  });

  it("merges overdue and today and leaves out what is over", async () => {
    const todo = (id: string, title: string, day: string, done_on: string | null) =>
      entry({ id, kind: "todo", title, starts_on: day, ends_on: day, done_on, can_complete: true });
    stub({
      ...CALENDAR,
      entries: [
        todo("done", "Bad putzen", "2026-11-17", "2026-11-17"),
        todo("late", "Müll rausbringen", "2026-11-18", null),
        todo("now", "Altglas wegbringen", "2026-11-20", null),
        todo("next", "Pflanzen gießen", "2026-11-21", null),
      ],
    });
    const user = userEvent.setup();
    show();
    const today = await screen.findByRole("list", { name: "Heute" });
    const rows = within(today).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    // Overdue first, saying how late it is, then today's.
    expect(within(rows[0] as HTMLElement).getByText("Müll rausbringen")).toBeTruthy();
    expect(within(rows[0] as HTMLElement).getByText("seit 2 Tagen")).toBeTruthy();
    expect(within(rows[1] as HTMLElement).getByText("Altglas wegbringen")).toBeTruthy();
    expect(within(rows[1] as HTMLElement).queryByText(/seit/)).toBeNull();
    expect(screen.queryByRole("list", { name: "Morgen" })).toBeNull();
    await user.click(screen.getByRole("button", { name: /^Demnächst/ }));
    expect(
      within(screen.getByRole("list", { name: "Morgen" })).getByText("Pflanzen gießen"),
    ).toBeTruthy();
    expect(screen.queryByText("Bad putzen")).toBeNull();
    // Ticking an overdue todo keeps it in the section, at its end and no longer late.
    await user.click(
      within(today).getByRole("checkbox", { name: "Müll rausbringen als erledigt markieren" }),
    );
    const ticked = await screen.findByRole("checkbox", {
      name: "Müll rausbringen wieder auf offen setzen",
    });
    const group = screen.getByRole("list", { name: "Heute" });
    expect(group.contains(ticked)).toBe(true);
    expect(within(group).queryByText(/seit/)).toBeNull();
    const after = within(group).getAllByRole("listitem");
    expect(after[after.length - 1]?.contains(ticked)).toBe(true);
  });

  it("lists a series once with its rule and opens it for the whole series", async () => {
    const bin = (day: string) =>
      entry({
        id: `bio-${day}`,
        kind: "todo",
        title: "Biomüll",
        starts_on: day,
        ends_on: day,
        series_id: "s1",
        recurrence: { frequency: "daily", interval: 3, until: null },
        can_edit: true,
        can_complete: true,
      });
    const fetchMock = stub({
      ...CALENDAR,
      entries: [bin("2026-11-17"), bin("2026-11-23"), bin("2026-11-26"), bin("2026-11-29")],
    });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("tab", { name: "Serien" }));
    const list = await screen.findByRole("list", { name: "Serien" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(1);
    expect(within(rows[0] as HTMLElement).getByText("Biomüll")).toBeTruthy();
    expect(
      within(rows[0] as HTMLElement).getByText("Alle 3 Tage · Nächstes Mal Mo., 23.11."),
    ).toBeTruthy();
    expect(within(rows[0] as HTMLElement).queryByRole("checkbox")).toBeNull();
    await user.click(within(list).getByRole("button", { name: "Biomüll ändern" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintrag ändern" });
    expect(
      (
        within(dialog).getByRole("radio", { name: "Die ganze Serie" }) as HTMLInputElement
      ).getAttribute("aria-checked"),
    ).toBe("true");
    await user.click(within(dialog).getByRole("button", { name: "Speichern" }));
    await waitFor(() => expect(writes(fetchMock, "PATCH")).toHaveLength(1));
    const [url, init] = writes(fetchMock, "PATCH")[0] as [string, RequestInit];
    expect(url).toBe(`${BASE}/entries/bio-2026-11-23`);
    expect(JSON.parse(String(init.body))).toMatchObject({ scope: "series" });
  });

  it("says so when there is no series, and shows no tabs when no kind can repeat", async () => {
    stub(CALENDAR);
    const user = userEvent.setup();
    const first = show();
    await user.click(await screen.findByRole("tab", { name: "Serien" }));
    expect(await screen.findByText("Es gibt keine wiederkehrenden Aufgaben.")).toBeTruthy();
    first.unmount();
    const noRepeat = KINDS.map((info) =>
      info.shape ? { ...info, shape: { ...info.shape, repeatable: false } } : info,
    );
    stub({ ...CALENDAR, kinds: noRepeat });
    show();
    await screen.findByRole("list", { name: "Heute" });
    expect(screen.queryByRole("tab")).toBeNull();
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
    const dialog = await addTodoDialog(user);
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

  it.each([
    ["an absence", KINDS, "Abwesenheit"],
    ["the first kind without absences", KINDS.slice(0, 2), null],
  ])("starts the add dialog with %s", async (_, kinds, selected) => {
    stub({ ...CALENDAR, kinds });
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Eintragen" }));
    const dialog = await screen.findByRole("dialog", { name: "Eintragen" });
    if (selected) {
      expect(within(dialog).getByRole("combobox", { name: "Art" }).textContent).toContain(selected);
    } else {
      expect(within(dialog).getByRole("textbox", { name: /Was ist zu tun/ })).toBeTruthy();
    }
  });

  it("shows no add button when nothing can be entered", async () => {
    stub({ ...CALENDAR, kinds: KINDS.map((info) => ({ ...info, can_create: false })) });
    show();
    await screen.findByRole("list", { name: "Heute" });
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
    const dialog = await addTodoDialog(user);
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

  it("says that nothing is on when today is empty", async () => {
    const past = { starts_on: "2026-11-02", ends_on: "2026-11-02", done_on: "2026-11-02" };
    stub({ ...CALENDAR, entries: [entry({ id: "d", kind: "todo", title: "Kehren", ...past })] });
    show();
    expect(await screen.findByText("Heute steht nichts an.")).toBeTruthy();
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
  const rows = () => screen.getAllByRole("listitem").map((row) => row.textContent);

  const OVERDUE = entry({
    id: "bio",
    kind: "todo",
    title: "Biomüll",
    starts_on: "2026-11-17",
    ends_on: "2026-11-17",
  });

  it("lists today only: overdue first, then today's todos, then the rest", async () => {
    const fetchMock = stub({ ...CALENDAR, entries: [...CALENDAR.entries, OVERDUE] });
    tile("2x2");
    await screen.findAllByText("Biomüll");
    expect(screen.getByText("2 offen")).toBeTruthy();
    expect(rows()).toEqual([
      "Biomüll3 Tage",
      "Altglas wegbringen",
      "Ben ist abwesendUrlaub · bis So., 22.11.",
    ]);
    expect(screen.queryByText("Anna hat Geburtstag")).toBeNull();
    expect(fetchMock.mock.calls[0]?.[0]).toBe(`${BASE}/entries?from=2026-08-01&to=2026-11-20`);
  });

  it("1x1 counts what is still on today", async () => {
    stub({ ...CALENDAR, entries: [...CALENDAR.entries, OVERDUE] });
    tile("1x1");
    expect(await screen.findByText("davon 1 überfällig")).toBeTruthy();
    expect(screen.getByText("3")).toBeTruthy();
  });

  it("1x1 with all todos ticked still counts the absence", async () => {
    stub({
      ...CALENDAR,
      entries: [
        CALENDAR.entries[0] as Entry,
        entry({ id: "t", kind: "todo", title: "Müll", done_on: "2026-11-20" }),
      ],
    });
    tile("1x1");
    expect(await screen.findByText("Eintrag heute")).toBeTruthy();
    expect(screen.getByText("1")).toBeTruthy();
  });

  it("ticks a todo off right in the tile", async () => {
    const open = entry({ id: "t", kind: "todo", title: "Müll", can_complete: true });
    const fetchMock = stub({ ...CALENDAR, entries: [open] });
    tile("2x1");
    await userEvent.click(
      await screen.findByRole("checkbox", { name: "Müll als erledigt markieren" }),
    );
    const patch = fetchMock.mock.calls.find((call) => call[1]?.method === "PATCH");
    expect(patch?.[0]).toBe(`${BASE}/entries/t`);
    expect(JSON.parse(String(patch?.[1]?.body))).toEqual({ done: true });
  });

  it("does not list a todo ticked today, it only says all is done", async () => {
    stub({
      ...CALENDAR,
      entries: [
        entry({ id: "t", kind: "todo", title: "Müll", done_on: "2026-11-20", can_complete: true }),
      ],
    });
    tile("2x1");
    expect(await screen.findByText("Erledigt")).toBeTruthy();
    expect(screen.queryByText("Müll")).toBeNull();
  });

  it("nothing for today is said in words, whatever comes later", async () => {
    stub({ ...CALENDAR, entries: [CALENDAR.entries[2] as Entry] });
    tile("1x1");
    expect(await screen.findByText("Heute steht nichts an.")).toBeTruthy();
  });

  it("an unreachable calendar is said in words", async () => {
    stub(Response.json({ code: "internal_error", status: 500 }, { status: 500 }));
    tile("1x1");
    expect(await screen.findByText("Kalender nicht erreichbar")).toBeTruthy();
  });
});
