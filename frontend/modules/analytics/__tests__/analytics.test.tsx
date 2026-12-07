// SPDX-License-Identifier: MIT
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { type ReactNode, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TileSizeProvider, ToastProvider } from "@/components/ui";
import "@/components/ui/test-utils";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import coreErrors from "@/messages/de/errors.json";
// biome-ignore lint/style/noRestrictedImports: tests load the core catalogs like the app does
import ui from "@/messages/de/ui.json";
import { ModuleHost, type ModuleInstance, type TileSize } from "@/module-sdk";
import type { AnalyticsConfig } from "../config";
import messages from "../messages/de.json";
import type { Report } from "../report";
import { Tile } from "../Tile";
import { Widget } from "../Widget";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function instance(config: AnalyticsConfig = {}): ModuleInstance<AnalyticsConfig> {
  return {
    id: "i1",
    module_type: "analytics",
    name: "Auswertung",
    enabled: true,
    available: true,
    config,
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

const REPORT: Report = {
  today: "2026-11-21",
  period: "since_move_in",
  from: "2026-10-01",
  to: "2026-11-21",
  sections: ["participation", "tasks", "hours", "delay"],
  absences: false,
  moved_out: false,
  summary: { assigned: 11, done: 8, quota: 72.7 },
  participation: [
    {
      resident_id: "r1",
      name: "Mira",
      moved_out: false,
      assigned: 11,
      done: 7,
      absent: 5.71,
      quota: 115.6,
    },
    {
      resident_id: "r2",
      name: "Sona",
      moved_out: false,
      assigned: 11,
      done: 3,
      absent: 0,
      quota: 27.3,
    },
  ],
  tasks: [{ task_key: "kitchen", name: "Küche", assigned: 11, done: 7, absent: 0, quota: 63.6 }],
  hours: { total: 3, counts: [...Array(14).fill(0), 3, ...Array(9).fill(0)] },
  delay: { total: 3, round_days: 7, counts: [0, 2, 0, 0, 0, 0, 1, 0, 0] },
};

const RESIDENTS = [
  { id: "r1", display_name: "Mira", nickname: null },
  { id: "r2", display_name: "Sona", nickname: null },
];

const ME = {
  user: {},
  global_admin: false,
  memberships: [{ tenant_id: "t1", slug: "wg", name: "WG", role: "member", resident_id: "r1" }],
};

function Providers({ children, kind = "user" }: { children: ReactNode; kind?: "user" | "kiosk" }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <NextIntlClientProvider
      locale="de"
      messages={{ ui, errors: coreErrors, modules: { analytics: messages } }}
    >
      <QueryClientProvider client={client}>
        <ToastProvider>
          <ModuleHost
            tenantId="t1"
            actorKind={kind}
            timeZone="Europe/Berlin"
            moduleType="analytics"
          >
            {children}
          </ModuleHost>
        </ToastProvider>
      </QueryClientProvider>
    </NextIntlClientProvider>
  );
}

function stubFetch(handler: (url: string) => Response) {
  const calls: string[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      calls.push(url);
      return handler(url);
    }),
  );
  return calls;
}

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": status === 200 ? "application/json" : "application/problem+json" },
  });

describe("analytics widget", () => {
  it("keeps the last report on screen while a switch loads the next one", async () => {
    let release: (() => void) | undefined;
    stubFetch((url) => {
      if (!url.includes("absences=true")) return json(REPORT);
      return new Promise<Response>((resolve) => {
        release = () => resolve(json({ ...REPORT, absences: true }));
      }) as unknown as Response;
    });
    render(<Widget instance={instance()} />, { wrapper: Providers });
    expect(await screen.findByText("115,6 %")).toBeTruthy();
    fireEvent.click(screen.getByRole("switch", { name: messages.tasks.absences }));
    expect(screen.getByText("115,6 %")).toBeTruthy();
    expect(document.querySelector("[aria-busy='true']")).toBeNull();
    release?.();
  });

  it("renders every configured evaluation and asks for the default period", async () => {
    const calls = stubFetch(() => json(REPORT));
    render(<Widget instance={instance({ default_period: "quarter" })} />, { wrapper: Providers });

    expect(await screen.findByText("Beteiligung je Mitbewohner")).toBeTruthy();
    expect(calls[0]).toContain("/instances/i1/report?period=quarter&absences=false");
    expect(screen.getByText("115,6 %")).toBeTruthy();
    expect(screen.getByText("7/11 erledigt · 5,71 abwesend")).toBeTruthy();
    expect(screen.getByText("Erledigungsquote je Aufgabe")).toBeTruthy();
    expect(screen.getByText("Küche")).toBeTruthy();
    expect(screen.getByText("Erledigungen nach Uhrzeit")).toBeTruthy();
    expect(screen.getByRole("img", { name: "Erledigungen je Stunde des Tages" })).toBeTruthy();
    expect(screen.getByText("Verspätung in der Putz-Woche")).toBeTruthy();
    const quota = screen.getByRole("img", { name: "Sona: 27 %" });
    expect(within(quota.parentElement as HTMLElement).getByText("27,3 %")).toBeTruthy();
  });

  it("explains a missing required module instead of failing", async () => {
    stubFetch(() =>
      json(
        { status: 409, code: "analytics_requirement_missing", meta: { module_type: "chores" } },
        409,
      ),
    );
    render(<Widget instance={instance()} />, { wrapper: Providers });
    expect(await screen.findByText(/braucht einen Putzplan und einen Kalender/)).toBeTruthy();
  });
});

describe("analytics tile", () => {
  function tile(size: TileSize, kind: "user" | "kiosk" = "kiosk") {
    return render(
      <TileSizeProvider size={size}>
        <Tile instance={instance()} />
      </TileSizeProvider>,
      { wrapper: (props) => <Providers {...props} kind={kind} /> },
    );
  }

  it("a kiosk shows the average of all residents, no list", async () => {
    stubFetch(() => json(REPORT));
    tile("2x2");
    expect(await screen.findByText("71")).toBeTruthy();
    expect(screen.queryByText("Mira")).toBeNull();
    expect(screen.queryByText("Sona")).toBeNull();
  });

  it("a user sees only their own quota and row", async () => {
    stubFetch((url) => {
      if (url === "/api/backend/v1/me") return json(ME);
      if (url.includes("/residents")) return json(RESIDENTS);
      return json(REPORT);
    });
    tile("2x1", "user");
    expect(await screen.findByText("116 % erledigt · seit Einzug")).toBeTruthy();
    expect(screen.getAllByText("Mira").length).toBeGreaterThan(0);
    expect(screen.getAllByText("7 von 11").length).toBeGreaterThan(0);
    expect(screen.queryByText("Sona")).toBeNull();
  });

  it("is figure-only with the overall quota when the sections have no participation", async () => {
    stubFetch(() => json({ ...REPORT, participation: null }));
    tile("2x2");
    expect(await screen.findByText("73")).toBeTruthy();
    expect(screen.getByText("Seit letztem Mieterwechsel")).toBeTruthy();
    expect(screen.queryByText("Mira")).toBeNull();
  });

  it("says so when nothing could be evaluated", async () => {
    stubFetch(() =>
      json({ ...REPORT, participation: null, summary: { assigned: 0, done: 0, quota: null } }),
    );
    tile("1x1");
    expect(await screen.findByText("Noch nichts auszuwerten.")).toBeTruthy();
  });

  it("an unreachable evaluation is said in words", async () => {
    stubFetch(() => json({ status: 500, code: "internal_error" }, 500));
    tile("1x1");
    expect(await screen.findByText("Auswertung nicht erreichbar")).toBeTruthy();
  });
});
