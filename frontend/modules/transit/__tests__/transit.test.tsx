// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { type ReactNode, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type TileSize, TileSizeProvider, ToastProvider } from "@/components/ui";
// Polyfills for the Radix primitives jsdom lacks (pointer capture, scrolling).
import "@/components/ui/test-utils";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import coreErrors from "@/messages/de/errors.json";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import ui from "@/messages/de/ui.json";
import { type ApiSchemas, ModuleHost, type ModuleInstance } from "@/module-sdk";
import { ConfigForm } from "../ConfigForm";
import { DEFAULT_REFRESH_SECONDS, refreshIntervalMs, type TransitConfig } from "../config";
import { groupDepartures, minutesUntil, TIME_CLASS, timeTone, upcoming } from "../departure";
import messages from "../messages/de.json";
import { Tile } from "../Tile";
import { Widget } from "../Widget";

type Departure = ApiSchemas["TransitDepartureView"];
type Departures = ApiSchemas["TransitDeparturesResponse"];

/** The instant the snapshot was taken; only `Date` is faked so queries and user events run. */
const NOW = new Date("2026-11-12T07:00:00Z");

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const CONFIG: TransitConfig = {
  station: { id: "de-DELFI_de:09162:130", name: "Josephsplatz" },
  transport_types: ["UBAHN"],
  delay_threshold_minutes: 2,
  refresh_seconds: 60,
};

function instance(config: TransitConfig = CONFIG): ModuleInstance<TransitConfig> {
  return {
    id: "i1",
    module_type: "transit",
    name: "Abfahrten Josephsplatz",
    enabled: true,
    available: true,
    config,
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

function departure(
  overrides: Partial<Departure> & Pick<Departure, "line" | "destination">,
): Departure {
  return {
    transport_type: "UBAHN",
    planned_at: "2026-11-12T07:02:00Z",
    realtime_at: "2026-11-12T07:02:00Z",
    delay_minutes: 0,
    delayed: false,
    cancelled: false,
    realtime: true,
    messages: [],
    ...overrides,
  };
}

const SNAPSHOT: Departures = {
  fetched_at: "2026-11-12T07:00:00Z",
  stale: false,
  departures: [
    departure({
      line: "U2",
      destination: "Messestadt Ost",
      planned_at: "2026-11-12T07:01:00Z",
      realtime_at: "2026-11-12T07:04:00Z",
      delay_minutes: 3,
      delayed: true,
      messages: ["Bauarbeiten zwischen Sendlinger Tor und Hauptbahnhof"],
    }),
    departure({
      line: "U2",
      destination: "Kieferngarten",
      planned_at: "2026-11-12T07:06:00Z",
      realtime_at: "2026-11-12T07:06:00Z",
    }),
    departure({
      line: "U3",
      destination: "Moosach",
      planned_at: "2026-11-12T07:08:00Z",
      realtime_at: "2026-11-12T07:08:00Z",
      cancelled: true,
    }),
  ],
};

const EMPTY: Departures = { ...SNAPSHOT, departures: [] };

function Providers({ children }: { children: ReactNode }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { transit: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost tenantId="t1" actorKind="user" timeZone="Europe/Berlin" moduleType="transit">
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

/** Answers the departures route with `answer`; returns the fetch mock. */
function stubDepartures(answer: () => Response | Promise<Response>) {
  const fetchMock = vi.fn(async (_url: string) => answer());
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

const ok = (body: unknown) => () => Response.json(body);
const upstreamDown = () =>
  new Response(
    JSON.stringify({
      type: "about:blank",
      title: "integration_unavailable",
      status: 502,
      code: "integration_unavailable",
    }),
    { status: 502, headers: { "content-type": "application/problem+json" } },
  );

describe("transit widget states", () => {
  it("loading: the panel is there and no departures are shown yet", () => {
    stubDepartures(() => new Promise<Response>(() => {}));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    expect(screen.getByRole("region", { name: "Abfahrten Josephsplatz" })).toBeTruthy();
    expect(
      within(screen.getByRole("region", { name: "Abfahrten Josephsplatz" })).queryByRole("list"),
    ).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("empty: one sentence when no departures are left", async () => {
    stubDepartures(ok(EMPTY));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    expect(await screen.findByText("Keine Abfahrten in den nächsten Minuten.")).toBeTruthy();
  });

  it("attribution: links Transitous sources and the OpenStreetMap copyright", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    const transitous = await screen.findByRole("link", { name: "Transitous" });
    const osm = screen.getByRole("link", { name: "OpenStreetMap-Mitwirkende" });
    expect(transitous.getAttribute("href")).toBe("https://transitous.org/sources/");
    expect(osm.getAttribute("href")).toBe("https://www.openstreetmap.org/copyright");
    for (const link of [transitous, osm]) {
      expect(link.getAttribute("target")).toBe("_blank");
      expect(link.getAttribute("rel")).toBe("noopener noreferrer");
    }
  });

  it("error: says what happened and retries on request", async () => {
    const fetchMock = stubDepartures(upstreamDown);
    const user = userEvent.setup();
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    expect(
      await screen.findByText(
        "Ein angebundener Dienst antwortet nicht. Versuche es später erneut.",
      ),
    ).toBeTruthy();
    fetchMock.mockImplementation(async () => Response.json(SNAPSHOT));
    await user.click(screen.getByRole("button", { name: "Erneut versuchen" }));
    expect(await screen.findByText("Messestadt Ost")).toBeTruthy();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("stale: shows the last snapshot with the time it was taken", async () => {
    stubDepartures(ok({ ...SNAPSHOT, stale: true }));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    expect(
      await screen.findByText("Stand von 08:00. Transitous antwortet gerade nicht."),
    ).toBeTruthy();
    expect(screen.getByText("Messestadt Ost")).toBeTruthy();
  });
});

describe("transit widget rows", () => {
  it("TR4: a delay above the threshold is shown and emphasised with the planned time", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    expect(await screen.findByText("+3 Min.")).toBeTruthy();
    expect(screen.getByText("planmäßig 08:01")).toBeTruthy();
    expect(screen.getByText("08:04")).toBeTruthy();
    expect(screen.getByText("4 Min").className).toContain("text-warning");
    expect(screen.getByText("6 Min").className).not.toContain("text-warning");
    // The on-time departure has no delay badge.
    expect(screen.getAllByText("+3 Min.")).toHaveLength(1);
  });

  it("cancelled departures say so and strike the destination through", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    expect(await screen.findByText("Fällt aus")).toBeTruthy();
    expect(screen.getByText("Moosach").className).toContain("line-through");
  });

  it("shows all departures of the configured transport types in one list, in time order", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    const destinations = await screen.findAllByText(/^(Messestadt Ost|Kieferngarten|Moosach)$/);
    expect(destinations.map((node) => node.textContent)).toEqual([
      "Messestadt Ost",
      "Kieferngarten",
      "Moosach",
    ]);
    expect(screen.queryByRole("tablist")).toBeNull();
  });

  it("a row with messages opens a sheet with them", async () => {
    stubDepartures(ok(SNAPSHOT));
    const user = userEvent.setup();
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    await user.click(await screen.findByRole("button", { name: /Messestadt Ost/ }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText("Bauarbeiten zwischen Sendlinger Tor und Hauptbahnhof"),
    ).toBeTruthy();
  });
});

describe("minutesUntil and upcoming", () => {
  const at = (offsetSeconds: number) =>
    new Date(NOW.getTime() + offsetSeconds * 1000).toISOString();

  it.each([
    ["30 s ahead", 30, 0],
    ["exactly now", 0, 0],
    ["4 min 59 s ahead", 299, 4],
    ["5 min ahead", 300, 5],
    ["1 s ago", -1, -1],
    ["1 min ago", -60, -1],
  ])("%s -> %i minutes", (_name, offset, minutes) => {
    expect(minutesUntil(at(offset), NOW)).toBe(minutes);
  });

  it("drops departures that have left and keeps the order of the rest", () => {
    const list = [
      departure({ line: "U1", destination: "a", realtime_at: at(-60) }),
      departure({ line: "U2", destination: "b", realtime_at: at(0) }),
      departure({ line: "U3", destination: "c", realtime_at: at(299) }),
    ];
    expect(upcoming(list, NOW).map((d) => d.destination)).toEqual(["b", "c"]);
  });
});

describe("grouping", () => {
  const at = (minutes: number) => new Date(NOW.getTime() + minutes * 60_000).toISOString();
  const mixed: Departures = {
    ...SNAPSHOT,
    departures: [
      departure({
        line: "U2",
        destination: "Messestadt Ost",
        direction: "outward",
        realtime_at: at(2),
      }),
      departure({
        line: "54",
        destination: "Ostbahnhof",
        transport_type: "BUS",
        direction: "outward",
        realtime_at: at(3),
      }),
      departure({
        line: "U2",
        destination: "Feldmoching",
        direction: "return",
        realtime_at: at(4),
      }),
      departure({
        line: "U8",
        destination: "Neuperlach Zentrum",
        direction: "outward",
        realtime_at: at(9),
      }),
      departure({
        line: "54",
        destination: "Ostbahnhof",
        transport_type: "BUS",
        direction: "outward",
        planned_at: at(11),
        realtime_at: at(11),
      }),
    ],
  };

  it("groups by type, then by direction across lines, earliest first", () => {
    const groups = groupDepartures(mixed.departures);
    expect(
      groups.map((g) => [
        g.type,
        g.departures.length,
        g.directions.map((d) => `${d.destinations.join("+")} x${d.departures.length}`),
      ]),
    ).toEqual([
      ["UBAHN", 3, ["Messestadt Ost+Neuperlach Zentrum x2", "Feldmoching x1"]],
      ["BUS", 2, ["Ostbahnhof x2"]],
    ]);
  });

  it("the widget shows a heading per type and per direction", async () => {
    stubDepartures(ok(mixed));
    render(
      <Providers>
        <Widget instance={instance({ ...CONFIG, grouping: "type_direction" })} />
      </Providers>,
    );
    expect(await screen.findByRole("heading", { name: "U-Bahn" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Stadtbus" })).toBeTruthy();
    // One direction spans the lines running the same way and names all their destinations.
    expect(
      screen.getByRole("heading", { name: "Messestadt Ost · Neuperlach Zentrum" }),
    ).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Feldmoching" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Ostbahnhof" })).toBeTruthy();
  });

  it("with one type there is no type heading", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(
      <Providers>
        <Widget instance={instance({ ...CONFIG, grouping: "type_direction" })} />
      </Providers>,
    );
    expect(
      await screen.findByRole("heading", { name: "Messestadt Ost · Kieferngarten · Moosach" }),
    ).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "U-Bahn" })).toBeNull();
  });

  it("grouping by type has headings per type only with several types", async () => {
    stubDepartures(ok(mixed));
    render(
      <Providers>
        <Widget instance={instance({ ...CONFIG, grouping: "type" })} />
      </Providers>,
    );
    expect(await screen.findByRole("heading", { name: "U-Bahn" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Stadtbus" })).toBeTruthy();
    expect(screen.queryAllByRole("heading", { level: 4 })).toHaveLength(0);
    expect(screen.getAllByText("Ostbahnhof")).toHaveLength(2);
    cleanup();
    stubDepartures(ok(SNAPSHOT));
    render(
      <Providers>
        <Widget instance={instance({ ...CONFIG, grouping: "type" })} />
      </Providers>,
    );
    await screen.findByText("Kieferngarten");
    expect(screen.queryAllByRole("heading", { level: 3 })).toHaveLength(0);
  });

  it("without grouping the widget has no headings", async () => {
    stubDepartures(ok(mixed));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    await screen.findAllByText("Ostbahnhof");
    expect(screen.queryAllByRole("heading", { level: 3 })).toHaveLength(0);
  });

  it("two-high tiles group by direction under short headings, one-high ones keep one list", async () => {
    stubDepartures(ok(mixed));
    render(tile("2x2", { ...CONFIG, grouping: "type_direction" }));
    const listed = () => screen.getAllByRole("listitem").map((node) => node.textContent);
    await screen.findByText("Stadtbus · Richtung Ostbahnhof");
    // Several types: the type label comes first; only the first destination of a direction counts.
    expect(listed()).toContain("U-Bahn · Richtung Messestadt Ost");
    expect(listed()).toContain("U-Bahn · Richtung Feldmoching");
    cleanup();
    render(tile("2x1", { ...CONFIG, grouping: "type_direction" }));
    await screen.findAllByText("Ostbahnhof");
    expect(screen.queryByText(/Richtung/)).toBeNull();
  });

  const NAMED = {
    ...CONFIG,
    transport_types: ["UBAHN", "BUS"] as typeof CONFIG.transport_types,
    grouping: "type_direction" as const,
    direction_names: { UBAHN: { outward: "Messestadt", return: " " }, BUS: { return: "Stadt" } },
  };

  it("an own direction name heads the group in the widget, a blank one falls back to the destinations", async () => {
    stubDepartures(ok(mixed));
    render(
      <Providers>
        <Widget instance={instance(NAMED)} />
      </Providers>,
    );
    expect(await screen.findByRole("heading", { name: "Messestadt" })).toBeTruthy();
    expect(
      screen.queryByRole("heading", { name: "Messestadt Ost · Neuperlach Zentrum" }),
    ).toBeNull();
    expect(screen.getByRole("heading", { name: "Feldmoching" })).toBeTruthy();
    // The name belongs to its own type: the bus outward direction has none.
    expect(screen.getByRole("heading", { name: "Ostbahnhof" })).toBeTruthy();
  });

  it("an own direction name replaces the whole tile heading, keeping the type label", async () => {
    stubDepartures(ok(mixed));
    render(tile("2x2", NAMED));
    await screen.findByText("Stadtbus · Richtung Ostbahnhof");
    const listed = screen.getAllByRole("listitem").map((node) => node.textContent);
    expect(listed).toContain("U-Bahn · Messestadt");
    expect(listed).toContain("U-Bahn · Richtung Feldmoching");
  });

  it("with one type the direction heading has no type label", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(tile("2x2", { ...CONFIG, grouping: "type_direction" }));
    expect(await screen.findByText("Richtung Messestadt Ost")).toBeTruthy();
  });

  it("grouping by type heads the types only with several", async () => {
    stubDepartures(ok(mixed));
    render(tile("2x2", { ...CONFIG, grouping: "type" }));
    await screen.findAllByText("Stadtbus");
    expect(screen.getAllByRole("listitem").map((node) => node.textContent)).toContain("U-Bahn");
    cleanup();
    stubDepartures(ok(SNAPSHOT));
    render(tile("2x2", { ...CONFIG, grouping: "type" }));
    await screen.findAllByText("Kieferngarten");
    expect(screen.queryByText("U-Bahn")).toBeNull();
  });
});

function tile(size: TileSize, config: TransitConfig = CONFIG) {
  return (
    <Providers>
      <TileSizeProvider size={size}>
        <Tile instance={instance(config)} />
      </TileSizeProvider>
    </Providers>
  );
}

describe("transit tiles", () => {
  it("1x1: the figure is the next departure, no list", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(tile("1x1"));
    expect(await screen.findByText("Messestadt Ost")).toBeTruthy();
    expect(screen.getByText("4").className).toContain("text-warning");
    expect(screen.getByText("Min")).toBeTruthy();
    expect(screen.getByText("U2")).toBeTruthy();
    expect(screen.queryByText("Kieferngarten")).toBeNull();
  });

  it("2x1: no figure, the list starts with the next departure", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(tile("2x1"));
    await screen.findAllByText("Messestadt Ost");
    const rows = screen.getAllByRole("listitem").map((node) => node.textContent);
    expect(rows).toHaveLength(3);
    expect(rows[0]).toContain("Messestadt Ost");
    expect(rows[1]).toContain("Kieferngarten");
    expect(screen.getAllByText("4 Min")[0]?.className).toContain("text-warning");
    expect(screen.queryByText("4")).toBeNull();
  });

  it("2x2: the list holds every departure, no figure", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(tile("2x2"));
    await screen.findAllByText("Messestadt Ost");
    const rows = screen.getAllByRole("listitem").map((node) => node.textContent);
    expect(rows).toHaveLength(SNAPSHOT.departures.length);
    expect(rows[0]).toContain("Messestadt Ost");
    expect(screen.queryByText("4")).toBeNull();
  });

  it("a departure within the minute reads 0 Min in the figure", async () => {
    stubDepartures(
      ok({
        ...SNAPSHOT,
        departures: [
          departure({ line: "U1", destination: "Fasanerie", realtime_at: "2026-11-12T07:00:30Z" }),
        ],
      }),
    );
    render(tile("1x1"));
    expect(await screen.findByText("0")).toBeTruthy();
    expect(screen.getByText("Min")).toBeTruthy();
    expect(screen.queryByText("jetzt")).toBeNull();
  });

  it("the figure skips a cancelled departure", async () => {
    stubDepartures(
      ok({
        ...SNAPSHOT,
        departures: [
          departure({ line: "U1", destination: "Fasanerie", cancelled: true }),
          departure({
            line: "U2",
            destination: "Kieferngarten",
            realtime_at: "2026-11-12T07:05:00Z",
          }),
        ],
      }),
    );
    render(tile("1x1"));
    expect(await screen.findByText("Kieferngarten")).toBeTruthy();
    expect(screen.getByText("5")).toBeTruthy();
  });

  it("every departure cancelled: a dash and Fällt aus", async () => {
    stubDepartures(
      ok({
        ...SNAPSHOT,
        departures: [departure({ line: "U1", destination: "Fasanerie", cancelled: true })],
      }),
    );
    render(tile("1x1"));
    expect(await screen.findByText("–")).toBeTruthy();
    expect(screen.getByText("Fällt aus")).toBeTruthy();
  });

  it("past departures of a stale snapshot are dropped", async () => {
    stubDepartures(ok(SNAPSHOT));
    vi.setSystemTime(new Date("2026-11-12T07:05:00Z"));
    render(tile("2x1"));
    expect((await screen.findAllByText("Kieferngarten")).length).toBeGreaterThan(0);
    expect(screen.queryByText("Messestadt Ost")).toBeNull();
  });

  it("a cancelled departure says Fällt aus and is struck through", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(tile("2x2"));
    await screen.findAllByText("Fällt aus");
    expect(screen.getAllByText("Moosach")[0]?.className).toContain("line-through");
  });

  it("loading shows no sentence", () => {
    stubDepartures(() => new Promise<Response>(() => {}));
    render(tile("2x1"));
    expect(screen.queryByText("Keine Daten")).toBeNull();
    expect(screen.queryByText("Keine Abfahrten in den nächsten Minuten.")).toBeNull();
  });

  it("error without data says Keine Daten", async () => {
    stubDepartures(upstreamDown);
    render(tile("2x1"));
    expect(await screen.findByText("Keine Daten")).toBeTruthy();
  });

  it("empty says so in one sentence", async () => {
    stubDepartures(ok(EMPTY));
    render(tile("2x2"));
    expect(await screen.findByText("Keine Abfahrten in den nächsten Minuten.")).toBeTruthy();
  });
});

describe("transit config form", () => {
  const stations = [
    {
      id: "de-DELFI_de:09162:6",
      name: "Marienplatz",
      place: "München",
      transport_types: ["UBAHN", "SBAHN", "BUS", "TRAM"],
    },
    {
      id: "de-DELFI_de:09162:130",
      name: "Josephsplatz",
      place: "München",
      transport_types: ["UBAHN", "BUS", "TRAM"],
    },
  ];

  function helpers(calls: string[]) {
    return {
      get: async (path: string) => {
        calls.push(path);
        return stations;
      },
      post: async () => [],
    } as unknown as Parameters<typeof ConfigForm>[0]["helpers"];
  }

  function form(props: Partial<Parameters<typeof ConfigForm>[0]> = {}) {
    const onChange = vi.fn();
    const calls: string[] = [];
    render(
      <Providers>
        <ConfigForm
          instanceId="i1"
          value={CONFIG}
          onChange={onChange}
          schema={{}}
          errors={[]}
          helpers={helpers(calls)}
          {...props}
        />
      </Providers>,
    );
    return { onChange, calls };
  }

  it("searches stops while typing and chooses one with its id", async () => {
    const { onChange, calls } = form();
    const user = userEvent.setup();
    expect(screen.queryByRole("textbox", { name: "Name der Haltestelle" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Haltestelle ändern" }));
    await user.type(screen.getByRole("textbox", { name: "Name der Haltestelle" }), "Marien");
    await user.click(await screen.findByRole("button", { name: /Marienplatz/ }));
    expect(calls).toContain("/stations?q=Marien");
    expect(onChange).toHaveBeenCalledWith(
      expect.objectContaining({
        station: { id: "de-DELFI_de:09162:6", name: "Marienplatz" },
        // Choosing a stop starts with everything it serves.
        transport_types: ["UBAHN", "SBAHN", "BUS", "TRAM"],
      }),
    );
    expect(screen.queryByRole("textbox", { name: "Name der Haltestelle" })).toBeNull();
  });

  it("toggles transport types and keeps the order of the list", async () => {
    const { onChange } = form();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("checkbox", { name: "Tram" }));
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ transport_types: ["UBAHN", "TRAM"] }),
    );
    await user.click(screen.getByRole("checkbox", { name: "U-Bahn" }));
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ transport_types: [] }));
  });

  it("offers only the transport types the chosen stop serves", async () => {
    form();
    expect(await screen.findByRole("checkbox", { name: "Tram" })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: "Stadtbus" })).toBeTruthy();
    expect(screen.queryByRole("checkbox", { name: "S-Bahn" })).toBeNull();
    expect(screen.queryByRole("checkbox", { name: "Regionalzug" })).toBeNull();
  });

  it("picks a badge colour with one click and only for chosen types", async () => {
    const { onChange } = form();
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Violett" }));
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ colors: { UBAHN: "violet" } }),
    );
    // Tram is offered by the stop but not chosen: no colour choice for it.
    expect(screen.getAllByRole("button", { name: "Violett" })).toHaveLength(1);
  });

  it("limits the interval field to 60-300 seconds", () => {
    form();
    const field = screen.getByLabelText("Aktualisierung in Sekunden") as HTMLInputElement;
    expect([field.value, field.min, field.max]).toEqual(["60", "60", "300"]);
  });

  it("has no direction settings any more", () => {
    form();
    expect(screen.queryByRole("button", { name: "Richtung hinzufügen" })).toBeNull();
    expect(screen.queryByRole("checkbox", { name: "H" })).toBeNull();
  });

  it("reports server problems next to the field they name", () => {
    form({
      errors: [
        { path: "station.id", code: "required" },
        { path: "refresh_seconds", code: "out_of_range" },
      ],
    });
    expect(screen.getByText("Dieses Feld ist erforderlich.")).toBeTruthy();
    expect(screen.getByText("Der Wert liegt außerhalb des erlaubten Bereichs.")).toBeTruthy();
  });

  it("chooses the grouping, none by default", async () => {
    const { onChange } = form();
    expect(screen.getByRole("radio", { name: "Keine" }).getAttribute("aria-checked")).toBe("true");
    await userEvent
      .setup({ advanceTimers: vi.advanceTimersByTime })
      .click(screen.getByRole("radio", { name: "Nach Verkehrsmittel und Richtung" }));
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ grouping: "type_direction" }),
    );
  });

  it("asks for direction names only when grouping by direction", () => {
    form();
    expect(screen.queryByText("Namen der Richtungen")).toBeNull();
    cleanup();
    form({ value: { ...CONFIG, grouping: "type_direction" } });
    expect(screen.getByRole("textbox", { name: "Hinrichtung – U-Bahn" })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Rückrichtung – U-Bahn" })).toBeTruthy();
  });

  it("stores a direction name per type and drops it again when emptied", () => {
    const value = { ...CONFIG, grouping: "type_direction" as const };
    const { onChange } = form({ value });
    fireEvent.change(screen.getByRole("textbox", { name: "Hinrichtung – U-Bahn" }), {
      target: { value: "Innenstadt" },
    });
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ direction_names: { UBAHN: { outward: "Innenstadt" } } }),
    );
    cleanup();
    const named = { ...value, direction_names: { UBAHN: { outward: "Innenstadt" } } };
    const second = form({ value: named });
    fireEvent.change(screen.getByRole("textbox", { name: "Hinrichtung – U-Bahn" }), {
      target: { value: "" },
    });
    expect(second.onChange.mock.lastCall?.[0]).not.toHaveProperty("direction_names");
  });

  it("changes a number setting as a whole object", async () => {
    const { onChange } = form();
    fireEvent.change(screen.getByRole("spinbutton", { name: "Verspätung ab Minuten" }), {
      target: { value: "6" },
    });
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ delay_threshold_minutes: 6 }),
    );
  });
});

describe("TR7: time tone", () => {
  it.each([
    [true, false, "live"],
    [true, true, "late"],
    [false, false, "planned"],
  ] as const)("realtime %s, delayed %s is %s", (realtime, delayed, tone) => {
    expect(timeTone(departure({ line: "U3", destination: "Moosach", realtime, delayed }))).toBe(
      tone,
    );
    expect(TIME_CLASS[tone]).toMatch(/^text-/);
  });
});

describe("TR7: timetable-only departures", () => {
  const TIMETABLE: Departures = {
    ...SNAPSHOT,
    departures: [
      departure({
        line: "RE 5",
        destination: "Nürnberg Hbf",
        transport_type: "BAHN",
        realtime: false,
      }),
    ],
  };
  const BAHN_CONFIG: TransitConfig = { ...CONFIG, transport_types: ["BAHN"] };

  it("the widget says that the times are timetable times, not realtime", async () => {
    stubDepartures(ok(TIMETABLE));
    render(
      <Providers>
        <Widget instance={instance(BAHN_CONFIG)} />
      </Providers>,
    );
    expect(
      await screen.findByText("Grüne Zeiten kommen in Echtzeit, graue nur aus dem Fahrplan."),
    ).toBeTruthy();
    expect(screen.getByText("Fahrplan").className).toContain("sr-only");
  });

  it("no notice when every departure has realtime data", async () => {
    stubDepartures(ok(SNAPSHOT));
    render(
      <Providers>
        <Widget instance={instance()} />
      </Providers>,
    );
    await screen.findByText("Messestadt Ost");
    expect(
      screen.queryByText("Grüne Zeiten kommen in Echtzeit, graue nur aus dem Fahrplan."),
    ).toBeNull();
  });

  it("the tile shows a timetable time in grey, named for screen readers", async () => {
    stubDepartures(ok(TIMETABLE));
    render(
      <Providers>
        <TileSizeProvider size="2x1">
          <Tile instance={instance(BAHN_CONFIG)} />
        </TileSizeProvider>
      </Providers>,
    );
    const word = await screen.findByText("Fahrplan");
    expect(word.className).toContain("sr-only");
    expect(word.parentElement?.className).toContain("text-text-muted");
    expect(screen.queryByText(/Plan$/)).toBeNull();
  });

  it("the 1x1 figure of a timetable time is grey", async () => {
    stubDepartures(ok(TIMETABLE));
    const { container } = render(
      <Providers>
        <TileSizeProvider size="1x1">
          <Tile instance={instance(BAHN_CONFIG)} />
        </TileSizeProvider>
      </Providers>,
    );
    await screen.findByText("Nürnberg Hbf");
    expect(container.querySelector(".text-display .text-text-muted")).toBeTruthy();
  });
});

describe("transit polling floor", () => {
  it("polls external data at most once a minute, also without a configured interval", () => {
    expect(DEFAULT_REFRESH_SECONDS).toBe(60);
    expect(refreshIntervalMs({})).toBe(60_000);
    expect(refreshIntervalMs({ refresh_seconds: 120 })).toBe(120_000);
  });
});
