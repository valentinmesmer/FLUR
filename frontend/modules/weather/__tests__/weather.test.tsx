// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, within } from "@testing-library/react";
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
import { ModuleHost, type ModuleInstance } from "@/module-sdk";
import { ConfigForm } from "../ConfigForm";
import { DEFAULT_REFRESH_SECONDS, refreshIntervalMs, type WeatherConfig } from "../config";
import {
  type Alert,
  addDays,
  alertValidity,
  eventName,
  type Hour,
  localDate,
  precipitationOutlook,
  roundTemperature,
  severityTone,
  upcomingHours,
  type Weather,
  worstSeverity,
} from "../forecast";
import messages from "../messages/de.json";
import { Tile } from "../Tile";
import { Widget } from "../Widget";

/** The instant the snapshot was taken (15:05 in Berlin); only `Date` is faked so queries run. */
const NOW = new Date("2026-12-07T14:05:00Z");
const number = (value: number) => new Intl.NumberFormat("de").format(value);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const CONFIG: WeatherConfig = {
  location: { name: "München", latitude: 48.14, longitude: 11.58 },
  refresh_seconds: 600,
};

function instance(config: WeatherConfig = CONFIG): ModuleInstance<WeatherConfig> {
  return {
    id: "i1",
    module_type: "weather",
    name: "Wetter München",
    enabled: true,
    available: true,
    config,
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

function hour(at: string, overrides: Partial<Hour> = {}): Hour {
  return {
    at,
    temperature: 1,
    condition: "cloudy",
    night: false,
    precipitation: 0,
    precipitation_probability: null,
    wind_speed: null,
    wind_gust: null,
    ...overrides,
  };
}

function alert(overrides: Partial<Alert> = {}): Alert {
  return {
    id: "a1",
    event: "FROST",
    headline: "Amtliche WARNUNG vor FROST",
    description: "Es tritt leichter Frost zwischen -1 °C und -4 °C auf.",
    instruction: "Gegebenenfalls Vorkehrungen gegen Frost treffen.",
    severity: "minor",
    onset: "2026-12-07T09:00:00Z",
    expires: "2026-12-07T18:00:00Z",
    ...overrides,
  };
}

const SNAPSHOT: Weather = {
  fetched_at: "2026-12-07T14:05:00Z",
  stale: false,
  current: {
    observed_at: "2026-12-07T14:00:00Z",
    temperature: -2,
    condition: "cloudy",
    night: false,
    wind_speed: 4,
    wind_gust: 9,
    humidity: 87,
    precipitation: 0,
    pressure: 1040.6,
  },
  hours: [
    hour("2026-12-07T14:00:00Z", { temperature: -2 }),
    hour("2026-12-07T15:00:00Z", {
      temperature: -1,
      condition: "rain",
      precipitation: 0.4,
      precipitation_probability: 60,
    }),
    hour("2026-12-07T16:00:00Z", { temperature: 0, condition: "rain", precipitation: 0.6 }),
    hour("2026-12-07T17:00:00Z", { temperature: 0 }),
  ],
  days: [
    {
      date: "2026-12-07",
      temperature_min: -4,
      temperature_max: 1,
      condition: "cloudy",
      precipitation: 1,
    },
    {
      date: "2026-12-08",
      temperature_min: -3,
      temperature_max: 2,
      condition: "partly_cloudy",
      precipitation: 0,
    },
    {
      date: "2026-12-09",
      temperature_min: 0,
      temperature_max: 5,
      condition: "rain",
      precipitation: 3.2,
    },
  ],
  alerts: [],
};

function Providers({ children }: { children: ReactNode }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { weather: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost tenantId="t1" actorKind="user" timeZone="Europe/Berlin" moduleType="weather">
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

/** Answers the weather route with `answer`; returns the fetch mock. */
function stubWeather(answer: () => Response | Promise<Response>) {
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

function tile(size: TileSize, config: WeatherConfig = CONFIG) {
  return (
    <Providers>
      <TileSizeProvider size={size}>
        <Tile instance={instance(config)} />
      </TileSizeProvider>
    </Providers>
  );
}

function widget() {
  return (
    <Providers>
      <Widget instance={instance()} />
    </Providers>
  );
}

describe("weather rules", () => {
  it("upcomingHours drops the hours that are over and sorts", () => {
    const hours = [
      hour("2026-12-07T16:00:00Z"),
      hour("2026-12-07T13:00:00Z"),
      hour("2026-12-07T14:00:00Z"),
    ];
    expect(upcomingHours(hours, NOW).map((h) => h.at)).toEqual([
      "2026-12-07T14:00:00Z",
      "2026-12-07T16:00:00Z",
    ]);
  });

  it("outlook: dry, rain from, rain until, snow and the 12 hour horizon", () => {
    const dry = [hour("2026-12-07T14:00:00Z"), hour("2026-12-07T15:00:00Z")];
    expect(precipitationOutlook(dry, NOW)).toEqual({ kind: "dry" });
    expect(precipitationOutlook([], NOW)).toEqual({ kind: "dry" });

    expect(precipitationOutlook(SNAPSHOT.hours, NOW)).toEqual({
      kind: "from",
      snow: false,
      at: "2026-12-07T15:00:00Z",
    });

    const raining = [
      hour("2026-12-07T14:00:00Z", { precipitation: 0.3, condition: "rain" }),
      hour("2026-12-07T15:00:00Z", { precipitation: 0.1, condition: "rain" }),
      hour("2026-12-07T16:00:00Z"),
    ];
    expect(precipitationOutlook(raining, NOW)).toEqual({
      kind: "now",
      snow: false,
      until: "2026-12-07T16:00:00Z",
    });

    const snowing = [
      hour("2026-12-07T14:00:00Z"),
      hour("2026-12-07T15:00:00Z", { precipitation: 0.5, condition: "sleet" }),
    ];
    expect(precipitationOutlook(snowing, NOW)).toMatchObject({ kind: "from", snow: true });

    const lasting = [0, 1, 2].map((i) =>
      hour(`2026-12-07T${14 + i}:00:00Z`, { precipitation: 1, condition: "snow" }),
    );
    expect(precipitationOutlook(lasting, NOW)).toEqual({
      kind: "now",
      snow: true,
      until: undefined,
    });

    // Rain beyond the 12 hour horizon does not count.
    const late = Array.from({ length: 14 }, (_, i) =>
      hour(new Date(NOW.getTime() - 5 * 60_000 + i * 3_600_000).toISOString(), {
        precipitation: i === 13 ? 2 : 0,
      }),
    );
    expect(precipitationOutlook(late, NOW)).toEqual({ kind: "dry" });
  });

  it("a drizzle below 0.1 mm is dry", () => {
    const drizzle = [hour("2026-12-07T14:00:00Z", { precipitation: 0.09 })];
    expect(precipitationOutlook(drizzle, NOW)).toEqual({ kind: "dry" });
  });

  it("warnings: worst severity, tone and readable event names", () => {
    expect(worstSeverity([])).toBeUndefined();
    expect(worstSeverity([alert({ severity: "minor" }), alert({ severity: "severe" })])).toBe(
      "severe",
    );
    expect(severityTone(undefined)).toBeUndefined();
    expect(severityTone("minor")).toBeUndefined();
    expect(severityTone("moderate")).toBe("warning");
    expect(severityTone("severe")).toBe("danger");
    expect(severityTone("extreme")).toBe("danger");
    expect(eventName("STARKER REGEN")).toBe("Starker Regen");
    expect(eventName("STURMBÖEN")).toBe("Sturmböen");
  });

  it("temperatures round to whole numbers and never read -0", () => {
    expect(Object.is(roundTemperature(-0.4), 0)).toBe(true);
    expect(roundTemperature(-2.5)).toBe(-2);
    expect(roundTemperature(14.6)).toBe(15);
  });

  it("local dates follow the zone and days add up over month ends", () => {
    const lateEvening = new Date("2026-12-06T23:30:00Z");
    expect(localDate(lateEvening, "UTC")).toBe("2026-12-06");
    expect(localDate(lateEvening, "Europe/Berlin")).toBe("2026-12-07");
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2026-12-07", 0)).toBe("2026-12-07");
  });

  it("warning validity: not started, running, unbounded", () => {
    const soon = alert({ onset: "2026-12-07T20:00:00Z", expires: "2026-12-08T06:00:00Z" });
    expect(alertValidity(soon, NOW)).toEqual({ kind: "from", at: "2026-12-07T20:00:00Z" });
    expect(alertValidity(alert(), NOW)).toEqual({ kind: "until", at: "2026-12-07T18:00:00Z" });
    expect(alertValidity(alert({ onset: null, expires: null }), NOW)).toEqual({ kind: "open" });
  });

  it("refresh interval from the config, default 600 s", () => {
    expect(refreshIntervalMs({ refresh_seconds: 300 })).toBe(300_000);
    expect(refreshIntervalMs({})).toBe(DEFAULT_REFRESH_SECONDS * 1000);
  });
});

describe("weather tile", () => {
  it("1x1: the temperature is the figure, the caption says when rain starts", async () => {
    stubWeather(ok(SNAPSHOT));
    render(tile("1x1"));
    expect(await screen.findByText(number(-2))).toBeTruthy();
    expect(screen.getByText("°C")).toBeTruthy();
    // 15:00 UTC is 16:00 in Berlin.
    expect(screen.getByText("Regen ab 16 Uhr")).toBeTruthy();
    expect(screen.queryByRole("listitem")).toBeNull();
  });

  it("1x1: without rain the caption is the condition", async () => {
    stubWeather(ok({ ...SNAPSHOT, hours: [hour("2026-12-07T14:00:00Z")] }));
    render(tile("1x1"));
    expect(await screen.findByText("Bewölkt")).toBeTruthy();
  });

  it("1x1: rain that is running says until when", async () => {
    stubWeather(
      ok({
        ...SNAPSHOT,
        hours: [
          hour("2026-12-07T14:00:00Z", { precipitation: 0.5, condition: "rain" }),
          hour("2026-12-07T15:00:00Z"),
        ],
      }),
    );
    render(tile("1x1"));
    expect(await screen.findByText("Regen bis 16 Uhr")).toBeTruthy();
  });

  it("1x1: a severe warning takes the caption and turns the figure red", async () => {
    stubWeather(
      ok({
        ...SNAPSHOT,
        alerts: [alert({ event: "STURMBÖEN", severity: "severe" })],
      }),
    );
    render(tile("1x1"));
    expect(await screen.findByText("Warnung: Sturmböen")).toBeTruthy();
    expect(screen.getByText(number(-2)).className).toContain("text-danger");
  });

  it("1x1: a minor warning changes neither caption nor tone", async () => {
    stubWeather(ok({ ...SNAPSHOT, alerts: [alert()] }));
    render(tile("1x1"));
    expect(await screen.findByText("Regen ab 16 Uhr")).toBeTruthy();
    expect(screen.getByText(number(-2)).className).not.toContain("text-danger");
  });

  it("1x1: a missing temperature shows a dash", async () => {
    stubWeather(ok({ ...SNAPSHOT, current: { ...SNAPSHOT.current, temperature: null } }));
    render(tile("1x1"));
    expect(await screen.findByText("–")).toBeTruthy();
    expect(screen.getByText("Bewölkt")).toBeTruthy();
  });

  it("2x1: now on the left, the hours on the right, no days", async () => {
    stubWeather(ok(SNAPSHOT));
    render(tile("2x1"));
    expect((await screen.findAllByText(`${number(-2)}°`)).length).toBeGreaterThan(0);
    // The caption is the outlook while rain is coming, else the condition.
    expect(screen.getByText("Regen ab 16 Uhr")).toBeTruthy();
    // Today's high and low sit under the condition.
    expect(screen.getByText(`H: ${number(1)}° · T: ${number(-4)}°`)).toBeTruthy();
    const hours = within(screen.getByRole("list", { name: "Nächste Stunden" })).getAllByRole(
      "listitem",
    );
    // 14:00 UTC is the running hour (the glance); the strip starts with 16 Uhr and its chance of rain.
    expect(hours[0]?.textContent).toContain("16 Uhr");
    expect(hours[0]?.textContent).toContain("60 %");
    expect(screen.queryByText("Jetzt")).toBeNull();
    expect(screen.queryByRole("list", { name: "Nächste Tage" })).toBeNull();
  });

  it("2x2: now, the hours and the days with their range bars", async () => {
    stubWeather(ok(SNAPSHOT));
    render(tile("2x2"));
    const days = within(await screen.findByRole("list", { name: "Nächste Tage" })).getAllByRole(
      "listitem",
    );
    expect(days.map((row) => row.textContent)).toEqual([
      expect.stringContaining("Heute"),
      expect.stringContaining("Morgen"),
      expect.stringContaining("Mi"),
    ]);
    expect(days[0]?.textContent).toContain(`${number(-4)}°`);
    expect(days[0]?.textContent).toContain(`${number(1)}°`);
    expect(screen.getByRole("list", { name: "Nächste Stunden" })).toBeTruthy();
    // The first day row carries high and low, so the glance leaves them out.
    expect(screen.queryByText(`H: ${number(1)}° · T: ${number(-4)}°`)).toBeNull();
  });

  it("1x2: now with the hours as rows below, no days", async () => {
    stubWeather(ok(SNAPSHOT));
    render(tile("1x2"));
    expect((await screen.findAllByText(`${number(-2)}°`)).length).toBeGreaterThan(0);
    const hours = within(screen.getByRole("list", { name: "Nächste Stunden" })).getAllByRole(
      "listitem",
    );
    expect(hours[0]?.textContent).toContain("16 Uhr");
    expect(hours[0]?.textContent).toContain("60 %");
    expect(screen.queryByRole("list", { name: "Nächste Tage" })).toBeNull();
  });

  it("warnings are not listed on the tile in any size", async () => {
    stubWeather(ok({ ...SNAPSHOT, alerts: [alert()] }));
    render(tile("2x2"));
    await screen.findByRole("list", { name: "Nächste Stunden" });
    expect(screen.queryByText("Warnungen")).toBeNull();
    expect(screen.queryByText("Frost")).toBeNull();
  });

  it("no data: loading is a skeleton, an error says there is nothing", async () => {
    stubWeather(() => new Promise<Response>(() => {}));
    render(tile("1x1"));
    expect(screen.queryByText("Keine Daten")).toBeNull();
    cleanup();
    stubWeather(upstreamDown);
    render(tile("1x1"));
    expect(await screen.findByText("Keine Daten")).toBeTruthy();
  });
});

describe("weather widget", () => {
  it("loading: the panel is there and nothing else", () => {
    stubWeather(() => new Promise<Response>(() => {}));
    render(widget());
    const panel = screen.getByRole("region", { name: "Wetter München" });
    expect(within(panel).queryByRole("list")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("shows now, the hours, the days and the source", async () => {
    stubWeather(ok(SNAPSHOT));
    render(widget());
    const now = await screen.findByRole("region", { name: "Jetzt" });
    expect(within(now).getByText(`${number(-2)}°`)).toBeTruthy();
    expect(within(now).getByText("Bewölkt")).toBeTruthy();
    expect(within(now).getByText("Gemessen um 15:00")).toBeTruthy();
    // Wind, humidity and pressure follow below the forecast.
    expect(screen.getByText("4 km/h, Böen 9 km/h")).toBeTruthy();
    expect(screen.getByText("87 %")).toBeTruthy();
    expect(screen.getByText("1.041 hPa")).toBeTruthy();

    const hours = within(screen.getByRole("list", { name: "Nächste Stunden" })).getAllByRole(
      "listitem",
    );
    expect(hours).toHaveLength(4);
    expect(hours[0]?.textContent).toContain("Jetzt");
    expect(hours[1]?.textContent).toContain("16 Uhr");
    // The chance of precipitation shows from 20 % on.
    expect(hours[1]?.textContent).toContain("60 %");

    const days = within(screen.getByRole("list", { name: "Nächste Tage" })).getAllByRole(
      "listitem",
    );
    expect(days.map((row) => row.textContent)).toEqual([
      expect.stringContaining("Heute"),
      expect.stringContaining("Morgen"),
      expect.stringContaining("Mittwoch, 9. Dezember"),
    ]);
    expect(screen.getByText("Quelle: Deutscher Wetterdienst (DWD), über Bright Sky")).toBeTruthy();
    // No warnings, no warnings section.
    expect(screen.queryByRole("heading", { name: "Warnungen" })).toBeNull();
  });

  it("past hours are dropped", async () => {
    stubWeather(
      ok({
        ...SNAPSHOT,
        hours: [hour("2026-12-07T12:00:00Z"), ...SNAPSHOT.hours],
      }),
    );
    render(widget());
    await screen.findByRole("list", { name: "Nächste Stunden" });
    const hours = within(screen.getByRole("list", { name: "Nächste Stunden" })).getAllByRole(
      "listitem",
    );
    expect(hours).toHaveLength(4);
  });

  it("warnings: row with severity, a tap opens the texts", async () => {
    stubWeather(
      ok({
        ...SNAPSHOT,
        alerts: [
          alert({
            severity: "severe",
            event: "STURMBÖEN",
            headline: "Amtliche WARNUNG vor STURMBÖEN",
          }),
          alert({ id: "a2" }),
        ],
      }),
    );
    const user = userEvent.setup();
    render(widget());
    const list = await screen.findByRole("list", { name: "Warnungen" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(rows[0]?.textContent).toContain("Sturmböen");
    expect(rows[0]?.textContent).toContain("Unwetter");
    expect(rows[1]?.textContent).toContain("Frost");
    // A minor warning carries no badge, only the validity.
    expect(rows[1]?.textContent).toContain("bis 19:00");

    await user.click(within(rows[1] as HTMLElement).getByRole("button"));
    expect(await screen.findByText("Amtliche WARNUNG vor FROST")).toBeTruthy();
    expect(screen.getByText("Gegebenenfalls Vorkehrungen gegen Frost treffen.")).toBeTruthy();
  });

  it("warnings sit below the forecast, the values and above the source", async () => {
    stubWeather(ok({ ...SNAPSHOT, alerts: [alert()] }));
    render(widget());
    const warnings = await screen.findByRole("heading", { name: "Warnungen" });
    const days = screen.getByRole("heading", { name: "Nächste Tage" });
    const source = screen.getByText("Quelle: Deutscher Wetterdienst (DWD), über Bright Sky");
    expect(days.compareDocumentPosition(warnings) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(
      warnings.compareDocumentPosition(source) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it("shows today's high and low below the condition", async () => {
    stubWeather(ok(SNAPSHOT));
    render(widget());
    const now = await screen.findByRole("region", { name: "Jetzt" });
    expect(within(now).getByText(/^H: .*° · T: .*°$/u)).toBeTruthy();
  });

  it("a warning that starts later says from when, on another day with the weekday", async () => {
    stubWeather(
      ok({
        ...SNAPSHOT,
        alerts: [alert({ onset: "2026-12-08T10:00:00Z", expires: "2026-12-08T18:00:00Z" })],
      }),
    );
    render(widget());
    const list = await screen.findByRole("list", { name: "Warnungen" });
    expect(within(list).getByText(/^ab Di\.? 11:00$/u)).toBeTruthy();
  });

  it("an unbounded warning says until further notice", async () => {
    stubWeather(ok({ ...SNAPSHOT, alerts: [alert({ onset: null, expires: null })] }));
    render(widget());
    expect(await screen.findByText("Bis auf Weiteres")).toBeTruthy();
  });

  it("error: says what happened and retries on request", async () => {
    const fetchMock = stubWeather(upstreamDown);
    const user = userEvent.setup();
    render(widget());
    expect(
      await screen.findByText(
        "Ein angebundener Dienst antwortet nicht. Versuche es später erneut.",
      ),
    ).toBeTruthy();
    fetchMock.mockImplementation(async () => Response.json(SNAPSHOT));
    await user.click(screen.getByRole("button", { name: "Erneut versuchen" }));
    const now = await screen.findByRole("region", { name: "Jetzt" });
    expect(within(now).getByText(`${number(-2)}°`)).toBeTruthy();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("stale: shows the last snapshot with the time it was taken", async () => {
    stubWeather(ok({ ...SNAPSHOT, stale: true }));
    render(widget());
    expect(
      await screen.findByText("Stand von 15:05. Der Wetterdienst antwortet gerade nicht."),
    ).toBeTruthy();
    expect(
      within(screen.getByRole("region", { name: "Jetzt" })).getByText(`${number(-2)}°`),
    ).toBeTruthy();
  });

  it("an empty forecast says so instead of an empty list", async () => {
    stubWeather(ok({ ...SNAPSHOT, hours: [] }));
    render(widget());
    expect(await screen.findByText("Keine Vorhersage für die nächsten Stunden.")).toBeTruthy();
  });

  it("missing values are left out", async () => {
    stubWeather(
      ok({
        ...SNAPSHOT,
        current: {
          ...SNAPSHOT.current,
          observed_at: null,
          wind_speed: null,
          humidity: null,
          precipitation: null,
          pressure: null,
        },
      }),
    );
    render(widget());
    await screen.findByRole("region", { name: "Jetzt" });
    expect(screen.queryByText("Luftfeuchtigkeit")).toBeNull();
    expect(screen.queryByText("Wind")).toBeNull();
    expect(screen.queryByText(/^Gemessen/u)).toBeNull();
  });
});

describe("weather config form", () => {
  const MUNICH = {
    name: "München",
    region: "Bayern, Deutschland",
    latitude: 48.14,
    longitude: 11.58,
  };
  const BERLIN = { name: "Berlin", region: "Deutschland", latitude: 52.52, longitude: 13.41 };

  function form(props: Partial<Parameters<typeof ConfigForm>[0]> = {}) {
    const onChange = vi.fn();
    const calls: string[] = [];
    const helpers = {
      get: async (path: string) => {
        calls.push(path);
        return [MUNICH, BERLIN];
      },
      post: async () => [],
    } as unknown as Parameters<typeof ConfigForm>[0]["helpers"];
    render(
      <Providers>
        <ConfigForm
          instanceId="i1"
          value={{ location: MUNICH, refresh_seconds: 600 }}
          onChange={onChange}
          schema={{}}
          errors={[]}
          helpers={helpers}
          {...props}
        />
      </Providers>,
    );
    return { onChange, calls };
  }

  it("shows the chosen place by name and no coordinate fields", () => {
    form();
    expect(screen.getByText("Gewählt: München")).toBeTruthy();
    expect(screen.queryByLabelText(/Breitengrad|Längengrad/)).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Ortsname" })).toBeNull();
  });

  it("searches places while typing and stores name and rounded coordinates", async () => {
    const { onChange, calls } = form();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Ort ändern" }));
    await user.type(screen.getByRole("textbox", { name: "Ortsname" }), "Berl");
    await user.click(await screen.findByRole("button", { name: /Berlin/ }));
    expect(calls).toContain("/places?q=Berl");
    expect(onChange).toHaveBeenCalledWith({
      location: { name: "Berlin", latitude: 52.52, longitude: 13.41 },
      refresh_seconds: 600,
    });
    expect(screen.queryByRole("textbox", { name: "Ortsname" })).toBeNull();
  });

  it("asks to search while no place is chosen", () => {
    form({ value: { location: { name: "", latitude: 0, longitude: 0 } } });
    expect(screen.getByText("Noch kein Ort gewählt.")).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Ortsname" })).toBeTruthy();
  });

  it("limits the interval field to 300-1800 seconds", () => {
    form();
    const field = screen.getByLabelText("Aktualisierung in Sekunden") as HTMLInputElement;
    expect([field.value, field.min, field.max]).toEqual(["600", "300", "1800"]);
  });
});
