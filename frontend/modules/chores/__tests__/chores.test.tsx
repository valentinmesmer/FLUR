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
import { ConfigForm } from "../ConfigForm";
import { type ChoresConfig, newTaskKey, withDefaults } from "../config";
import messages from "../messages/de.json";
import {
  type Assignment,
  markDone,
  markOpen,
  type Overview,
  pendingAssignments,
} from "../overview";
import { Tile } from "../Tile";
import { Widget } from "../Widget";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const CONFIG: ChoresConfig = {};

function instance(config: ChoresConfig = CONFIG): ModuleInstance<ChoresConfig> {
  return {
    id: "i1",
    module_type: "chores",
    name: "Putzplan",
    enabled: true,
    available: true,
    config,
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

function assignment(over: Partial<Assignment> & Pick<Assignment, "id" | "task_name">): Assignment {
  const residentId = over.resident_id ?? "r1";
  return {
    task_key: over.id,
    description: null,
    resident_id: residentId,
    resident_name: residentId === "r2" ? "Ben" : "Anna",
    status: "open",
    done_on: null,
    can_complete: true,
    can_reopen: false,
    ...over,
  };
}

/** Friday 2026-11-20 in the round Wed 18.11. – Tue 24.11. */
const OVERVIEW: Overview = {
  today: "2026-11-20",
  catch_up_days: 2,
  no_tasks: false,
  period: {
    start: "2026-11-18",
    last_day: "2026-11-24",
    catch_up_until: "2026-11-26",
    current: true,
    planned: false,
    has_previous: true,
    free: [],
    skipped: [],
    assignments: [
      assignment({ id: "a1", task_key: "a1", task_name: "Küche", resident_id: "r1" }),
      assignment({
        id: "a2",
        task_key: "a2",
        task_name: "Bad",
        resident_id: "r2",
        can_complete: false,
      }),
      assignment({ id: "a3", task_key: "a3", task_name: "Müll", resident_id: "r1" }),
    ],
  },
};

/** The round before (offset −1): one task can still be caught up, one is missed, one was late. */
const PAST: Overview = {
  ...OVERVIEW,
  period: {
    start: "2026-11-11",
    last_day: "2026-11-17",
    catch_up_until: "2026-11-19",
    current: false,
    planned: false,
    has_previous: true,
    free: [],
    skipped: [],
    assignments: [
      assignment({
        id: "b1",
        task_key: "b1",
        task_name: "Fenster",
        resident_id: "r1",
        status: "catch_up",
      }),
      assignment({
        id: "b2",
        task_key: "b2",
        task_name: "Flur",
        resident_id: "r2",
        status: "missed",
        can_complete: false,
      }),
      assignment({
        id: "b3",
        task_key: "b3",
        task_name: "Balkon",
        resident_id: "r1",
        status: "done_late",
        done_on: "2026-11-18",
        can_complete: false,
        can_reopen: true,
      }),
    ],
  },
};

/** The round ahead (offset +1): computed, nothing can be ticked. */
const AHEAD: Overview = {
  ...OVERVIEW,
  period: {
    start: "2026-11-25",
    last_day: "2026-12-01",
    catch_up_until: "2026-12-03",
    current: false,
    planned: true,
    has_previous: true,
    free: [],
    skipped: [],
    assignments: [
      assignment({
        id: "00000000-0000-0000-0000-000000000000",
        task_key: "kitchen",
        task_name: "Küche",
        resident_id: "r2",
        can_complete: false,
      }),
    ],
  },
};

const RESIDENTS = [
  { id: "r1", display_name: "Anna", nickname: null },
  { id: "r2", display_name: "Ben", nickname: null },
];

function me(residentId: string | null) {
  return {
    user: {},
    global_admin: false,
    memberships: [
      { tenant_id: "t1", slug: "wg", name: "WG", role: "member", resident_id: residentId },
    ],
  };
}

function Providers({ children, kiosk = false }: { children: ReactNode; kiosk?: boolean }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { chores: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost
            tenantId="t1"
            actorKind={kiosk ? "kiosk" : "user"}
            timeZone="Europe/Berlin"
            moduleType="chores"
          >
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

const BASE = "/api/backend/v1/tenants/t1/instances/i1";

/** The module routes and the core routes the SDK hooks call, with `state` as the overview. */
function stub(state: Overview | Response, residentId: string | null = "r1") {
  let overview = state;
  const fetchMock = vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    if (url === "/api/backend/v1/me") {
      return Response.json(me(residentId));
    }
    if (url.includes("/residents")) return Response.json(RESIDENTS);
    if (url === `${BASE}/overview?offset=-1`) return Response.json(PAST);
    if (url === `${BASE}/overview?offset=1`) return Response.json(AHEAD);
    if (url === `${BASE}/overview`) {
      return overview instanceof Response ? overview.clone() : Response.json(overview);
    }
    const done = url.match(/\/assignments\/([^/]+)\/(complete|reopen)$/);
    if (method === "POST" && done && !(overview instanceof Response)) {
      const change = done[2] === "complete" ? markDone : markOpen;
      overview = change(overview, done[1] ?? "") ?? overview;
      return Response.json({});
    }
    return new Response(null, { status: 404 });
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function show() {
  return render(
    <Providers>
      <Widget instance={instance()} />
    </Providers>,
  );
}

describe("overview helpers", () => {
  it("marks a task done within the round or late after it, and back", () => {
    const done = markDone(OVERVIEW, "a1");
    expect(done?.period.assignments[0]).toMatchObject({
      status: "done",
      done_on: "2026-11-20",
      can_reopen: true,
    });
    const late = markDone(PAST, "b1");
    expect(late?.period.assignments[0]?.status).toBe("done_late");
    expect(markOpen(done, "a1")?.period.assignments[0]).toMatchObject({
      status: "open",
      done_on: null,
      can_complete: true,
    });
    expect(markOpen(late, "b1")?.period.assignments[0]?.status).toBe("catch_up");
    expect(markDone(undefined, "a1")).toBeUndefined();
  });

  it("pending tasks: open ones of the current round plus catch-up ones of the round before", () => {
    const names = (list: Assignment[]) => list.map((a) => a.task_name);
    expect(names(pendingAssignments(OVERVIEW, "r1"))).toEqual(["Küche", "Müll"]);
    expect(names(pendingAssignments(OVERVIEW, "r1", PAST))).toEqual(["Fenster", "Küche", "Müll"]);
    expect(names(pendingAssignments(OVERVIEW, null, PAST))).toEqual([
      "Fenster",
      "Küche",
      "Bad",
      "Müll",
    ]);
    expect(pendingAssignments(PAST, "r1")).toEqual([]);
  });
});

describe("chores widget", () => {
  it("shows the current round, the catch-up window and the tasks with who does them; own tasks are marked", async () => {
    stub(OVERVIEW);
    show();
    const current = await screen.findByRole("list", {
      name: "Mi., 18.11. bis Di., 24.11.",
    });
    expect(screen.getByText("Diese Runde")).toBeTruthy();
    expect(screen.getByText(/Nachholen bis Do., 26.11./)).toBeTruthy();
    const rows = within(current).getAllByRole("listitem");
    expect(rows).toHaveLength(3);
    expect(await within(rows[0] as HTMLElement).findByText("Anna")).toBeTruthy();
    expect(await within(rows[1] as HTMLElement).findByText("Ben")).toBeTruthy();
    expect(within(rows[2] as HTMLElement).getByText("Anna")).toBeTruthy();
    // "Yours" is highlighted, the others are not.
    expect(rows[0]?.getAttribute("data-selected")).toBe("true");
    expect(rows[1]?.getAttribute("data-selected")).toBeNull();
    // Earlier rounds are not shown unless one navigates there.
    expect(screen.queryByText("Fenster")).toBeNull();
  });

  it("VG5: an old assignment of a resident who moved out shows the real name", async () => {
    stub({
      ...OVERVIEW,
      period: {
        ...OVERVIEW.period,
        assignments: [assignment({ id: "a9", task_name: "Treppenhaus", resident_id: "gone" })].map(
          (entry) => ({ ...entry, resident_name: "Klemens" }),
        ),
      },
    });
    show();
    expect(await screen.findByText("Klemens")).toBeTruthy();
    expect(screen.queryByText(/Nicht mehr in der Wohnung/)).toBeNull();
  });

  it("the previous round shows catch-up and missed tasks with a status word", async () => {
    stub(OVERVIEW);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Vorherige Runde" }));
    expect(await screen.findByText("Vergangene Runde")).toBeTruthy();
    expect(screen.getByText("Nachholen")).toBeTruthy();
    expect(screen.getByText("Verpasst")).toBeTruthy();
    expect(screen.getByText(/Nachgeholt Mi\., 18\.11\./)).toBeTruthy();
    // A missed task can no longer be ticked.
    expect(
      (screen.getByRole("checkbox", { name: "Flur als erledigt markieren" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    // Back to the current round.
    await user.click(screen.getByRole("button", { name: "Zur aktuellen Runde" }));
    expect(await screen.findByText("Diese Runde")).toBeTruthy();
  });

  it("names who is free and which tasks sit out, only when there are any", async () => {
    stub({ ...OVERVIEW, period: { ...OVERVIEW.period, free: ["Cem"], skipped: ["Fenster"] } });
    show();
    expect(await screen.findByText("Frei: Cem")).toBeTruthy();
    expect(screen.getByText("Setzt aus: Fenster")).toBeTruthy();
    cleanup();
    stub(OVERVIEW);
    show();
    await screen.findByText("Diese Runde");
    expect(screen.queryByText(/Frei:|Setzt aus:/)).toBeNull();
  });

  it("paging back is disabled without an earlier round; no way back on the current one", async () => {
    stub({ ...OVERVIEW, period: { ...OVERVIEW.period, has_previous: false } });
    show();
    const previous = await screen.findByRole("button", { name: "Vorherige Runde" });
    expect((previous as HTMLButtonElement).disabled).toBe(true);
    expect(
      (screen.getByRole("button", { name: "Nächste Runde" }) as HTMLButtonElement).disabled,
    ).toBe(false);
    expect(screen.queryByRole("button", { name: "Zur aktuellen Runde" })).toBeNull();
  });

  it("the next round is a preview that cannot be ticked", async () => {
    stub(OVERVIEW);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("button", { name: "Nächste Runde" }));
    expect(await screen.findByText("Kommende Runde")).toBeTruthy();
    expect(screen.getByText(/Vorschau, kann sich noch ändern/)).toBeTruthy();
    expect(
      (screen.getByRole("checkbox", { name: "Küche als erledigt markieren" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
  });

  it("ticking a task marks it done at once and posts it; ticking again takes it back", async () => {
    const fetchMock = stub(OVERVIEW);
    const user = userEvent.setup();
    show();
    await user.click(await screen.findByRole("checkbox", { name: "Küche als erledigt markieren" }));
    expect(
      await screen.findByRole("checkbox", { name: "Küche wieder auf offen setzen" }),
    ).toBeTruthy();
    expect(
      fetchMock.mock.calls.filter(([url]) => String(url).endsWith("/assignments/a1/complete")),
    ).toHaveLength(1);
    await user.click(screen.getByRole("checkbox", { name: "Küche wieder auf offen setzen" }));
    expect(
      await screen.findByRole("checkbox", { name: "Küche als erledigt markieren" }),
    ).toBeTruthy();
    expect(
      fetchMock.mock.calls.filter(([url]) => String(url).endsWith("/assignments/a1/reopen")),
    ).toHaveLength(1);
  });

  it("a failed tick is rolled back and explained", async () => {
    const fetchMock = stub(OVERVIEW);
    const user = userEvent.setup();
    show();
    const box = await screen.findByRole("checkbox", { name: "Küche als erledigt markieren" });
    fetchMock.mockImplementation(async (url: string, init?: RequestInit) => {
      if ((init?.method ?? "GET") === "POST") {
        return Response.json(
          { type: "about:blank", title: "Conflict", status: 409, code: "chores_window_closed" },
          { status: 409, headers: { "content-type": "application/problem+json" } },
        );
      }
      if (url === "/api/backend/v1/me") return Response.json(me("r1"));
      if (url.includes("/residents")) return Response.json(RESIDENTS);
      return Response.json(OVERVIEW);
    });
    await user.click(box);
    expect(
      await screen.findByText("Die Runde und die Zeit zum Nachputzen sind vorbei."),
    ).toBeTruthy();
    expect(
      await screen.findByRole("checkbox", { name: "Küche als erledigt markieren" }),
    ).toBeTruthy();
  });

  it("empty: one sentence when the plan has no tasks", async () => {
    stub({
      ...OVERVIEW,
      no_tasks: true,
      period: { ...OVERVIEW.period, assignments: [] },
    });
    show();
    expect(await screen.findByText(/Der Putzplan ist noch leer/)).toBeTruthy();
    // The widget only shows; the plan is edited in the administration.
    expect(screen.queryByRole("button", { name: "Küche" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Plan bearbeiten" })).toBeNull();
  });

  it("error: names the cause and offers a retry", async () => {
    stub(
      Response.json(
        { type: "about:blank", title: "x", status: 500, code: "internal_error" },
        { status: 500, headers: { "content-type": "application/problem+json" } },
      ),
    );
    show();
    expect(await screen.findByRole("button", { name: "Erneut versuchen" })).toBeTruthy();
  });
});

describe("chores tiles", () => {
  function tile(size: TileSize, kiosk = false) {
    return render(
      <Providers kiosk={kiosk}>
        <TileSizeProvider size={size}>
          <Tile instance={instance()} />
        </TileSizeProvider>
      </Providers>,
    );
  }

  it("1x1: the number of open tasks of the resident, no list", async () => {
    stub(OVERVIEW);
    tile("1x1");
    expect(await screen.findByText("Aufgaben offen")).toBeTruthy();
    // Two open tasks of this round plus "Fenster" to catch up from the round before, in warning yellow.
    const figure = await screen.findByText("3");
    expect(figure.className).toContain("text-warning");
    expect(screen.queryByText("Küche")).toBeNull();
  });

  it("2x1: the count as summary, the open tasks as lines without names of people", async () => {
    stub(OVERVIEW);
    tile("2x1");
    expect((await screen.findAllByText("Küche")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Müll").length).toBeGreaterThan(0);
    expect(await screen.findByText("3 offen")).toBeTruthy();
    expect(screen.getAllByText("Fenster").length).toBeGreaterThan(0);
    expect(screen.queryByText("3")).toBeNull();
  });

  it("2x2 on a kiosk: all open tasks, each with the person", async () => {
    stub(OVERVIEW);
    tile("2x2", true);
    expect((await screen.findAllByText("Bad")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Ben").length).toBeGreaterThan(0);
    expect(await screen.findByText("4 offen")).toBeTruthy();
    expect(screen.queryByText("4")).toBeNull();
  });

  it("nothing left: says so", async () => {
    // r2 has no catch-up task in the round before.
    stub(
      {
        ...OVERVIEW,
        period: {
          ...OVERVIEW.period,
          assignments: [
            assignment({ id: "z", task_name: "Küche", resident_id: "r2", status: "done" }),
          ],
        },
      },
      "r2",
    );
    tile("1x1");
    expect(await screen.findByText("Alles erledigt.")).toBeTruthy();
  });

  it("no tasks at all: says so", async () => {
    stub({ ...OVERVIEW, no_tasks: true, period: { ...OVERVIEW.period, assignments: [] } });
    tile("1x1");
    expect(await screen.findByText("Keine Aufgaben.")).toBeTruthy();
  });

  it("unreachable: says so", async () => {
    stub(Response.json({ code: "internal_error", status: 500 }, { status: 500 }));
    tile("1x1");
    expect(await screen.findByText("Putzplan nicht erreichbar")).toBeTruthy();
  });
});

function Form({
  initial,
  errors = [],
  disabled,
}: {
  initial: ChoresConfig;
  errors?: { path: string; code: string }[];
  disabled?: boolean;
}) {
  const [value, setValue] = useState(initial);
  return (
    <Providers>
      <ConfigForm
        instanceId="i1"
        value={value}
        onChange={setValue}
        schema={{}}
        errors={errors}
        helpers={{ get: vi.fn(), post: vi.fn() }}
        disabled={disabled}
      />
      <output data-testid="value">{JSON.stringify(value)}</output>
    </Providers>
  );
}

const current = () => JSON.parse(screen.getByTestId("value").textContent ?? "{}") as ChoresConfig;

describe("chores config form", () => {
  it("keys come from the name and stay unique; defaults are filled in", () => {
    expect(newTaskKey("Küche & Bad", [])).toBe("kueche-bad");
    expect(newTaskKey("Küche", ["kueche"])).toBe("kueche-2");
    expect(newTaskKey("!!!", [])).toBe("task");
    expect(newTaskKey("x".repeat(60), []).length).toBeLessThanOrEqual(40);
    expect(withDefaults({})).toEqual({
      start_weekday: "monday",
      length_days: 7,
      catch_up_days: 2,
      tasks_per_person: 1,
      tasks: [],
    });
  });

  it("previews the round: Wednesday to Tuesday for seven days", () => {
    stub(OVERVIEW);
    render(<Form initial={{ start_weekday: "wednesday" }} />);
    expect(screen.getByText(/Eine Runde: Mittwoch bis Dienstag/)).toBeTruthy();
  });

  it("changing the length writes the complete config; other lengths get a plain preview", async () => {
    stub(OVERVIEW);
    const user = userEvent.setup();
    render(<Form initial={{}} />);
    const input = screen.getByLabelText("Tage pro Runde");
    await user.clear(input);
    await user.type(input, "10");
    expect(current()).toMatchObject({ start_weekday: "monday", length_days: 10, catch_up_days: 2 });
    expect(screen.getByText("Eine Runde: 10 Tage.")).toBeTruthy();
  });

  it("says that rhythm changes apply from the next round on", () => {
    stub(OVERVIEW);
    render(<Form initial={{}} />);
    expect(screen.getByText(/Änderungen am Rhythmus gelten ab der nächsten Runde/)).toBeTruthy();
  });

  it("turning catch-up off stores 0 days and hides the days", async () => {
    stub(OVERVIEW);
    const user = userEvent.setup();
    render(<Form initial={CONFIG} />);
    await user.click(screen.getByRole("switch", { name: "Nachholen erlauben" }));
    expect(current().catch_up_days).toBe(0);
    expect(screen.queryByLabelText("Tage zum Nachholen")).toBeNull();
  });

  it("adds a task row, edits name, description and frequency, and removes it again", async () => {
    stub(OVERVIEW);
    const user = userEvent.setup();
    render(<Form initial={{ length_days: 7 }} />);
    expect(screen.getByText("Noch keine Aufgaben.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Aufgabe hinzufügen" }));
    await user.type(screen.getByLabelText("Aufgabe"), "Küche");
    await user.type(screen.getByLabelText("Beschreibung"), "Herd");
    const every = screen.getByLabelText("Alle … Runden");
    await user.clear(every);
    await user.type(every, "2");
    expect(current().tasks).toEqual([
      { key: "task", name: "Küche", description: "Herd", every_periods: 2 },
    ]);
    await user.click(screen.getByRole("button", { name: "Küche entfernen" }));
    expect(current().tasks).toEqual([]);
  });

  it("shows server errors at their field and works while the module is off", () => {
    stub(OVERVIEW);
    render(
      <Form
        initial={{ tasks: [{ key: "a", name: "A" }] }}
        errors={[
          { path: "length_days", code: "out_of_range" },
          { path: "tasks[0].name", code: "required" },
        ]}
      />,
    );
    expect(screen.getByText("Der Wert liegt außerhalb des erlaubten Bereichs.")).toBeTruthy();
    expect(screen.getByText("Dieses Feld ist erforderlich.")).toBeTruthy();
  });
});
