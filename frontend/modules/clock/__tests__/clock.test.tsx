// SPDX-License-Identifier: MIT
import { act, cleanup, render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ThemeProvider, TileSizeProvider } from "@/components/ui";
// biome-ignore lint/style/noRestrictedImports: tests load the core ui catalog like the app does
import ui from "@/messages/de/ui.json";
import { ModuleHost, type ModuleInstance, type TileSize } from "@/module-sdk";
import messages from "../messages/de.json";
import { Tile } from "../Tile";
import { isoWeek } from "../time";
import { Widget } from "../Widget";

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function instance(config: Record<string, unknown>): ModuleInstance {
  return {
    id: "i1",
    module_type: "clock",
    name: "Uhr",
    enabled: true,
    available: true,
    config,
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
  };
}

function show(
  config: Record<string, unknown>,
  size: TileSize | "detail" = "detail",
  timeZone = "Europe/Berlin",
) {
  return render(
    <NextIntlClientProvider locale="de" messages={{ ui, modules: { clock: messages } }}>
      <ThemeProvider>
        <ModuleHost tenantId="t1" actorKind="user" timeZone={timeZone} moduleType="clock">
          {size === "detail" ? (
            <Widget instance={instance(config)} />
          ) : (
            <TileSizeProvider size={size}>
              <Tile instance={instance(config)} />
            </TileSizeProvider>
          )}
        </ModuleHost>
      </ThemeProvider>
    </NextIntlClientProvider>,
  );
}

describe("clock", () => {
  it("CL1: shows the tenant zone, not the browser zone", () => {
    vi.setSystemTime(new Date("2026-11-12T22:30:00Z"));
    show({ show_seconds: false });
    expect(screen.getByText("23:30")).toBeTruthy();
    expect(screen.getByText(/12\. November 2026/)).toBeTruthy();
  });

  it("CL2: without seconds shows none and ticks on the minute change", () => {
    vi.setSystemTime(new Date("2026-11-12T10:00:30Z"));
    show({ show_seconds: false });
    expect(screen.getByText("11:00")).toBeTruthy();
    act(() => vi.advanceTimersByTime(29_000));
    expect(screen.getByText("11:00")).toBeTruthy();
    act(() => vi.advanceTimersByTime(1000));
    expect(screen.getByText("11:01")).toBeTruthy();
  });

  it("the detail view shows seconds by default, ticking every second", () => {
    vi.setSystemTime(new Date("2026-11-12T10:00:00.500Z"));
    show({});
    expect(screen.getByText("11:00:00")).toBeTruthy();
    act(() => vi.advanceTimersByTime(500));
    expect(screen.getByText("11:00:01")).toBeTruthy();
  });

  it("the detail view shows the long date with year and the ISO week", () => {
    vi.setSystemTime(new Date("2026-11-14T10:00:00Z"));
    show({});
    expect(screen.getByText("Samstag, 14. November 2026")).toBeTruthy();
    expect(screen.getByText("KW 46")).toBeTruthy();
  });

  it("tile 1x1: time only in a glance, no seconds even when configured", () => {
    vi.setSystemTime(new Date("2026-11-14T10:00:05Z"));
    show({ show_seconds: true }, "1x1");
    expect(screen.getByText("11:00")).toBeTruthy();
    expect(screen.queryByText("11:00:05")).toBeNull();
    expect(screen.queryByText(/KW/)).toBeNull();
  });

  it.each(["2x1", "4x1", "2x2"] as const)(
    "tile %s: time, date and week, no seconds even when configured",
    (size) => {
      vi.setSystemTime(new Date("2026-11-14T10:00:05Z"));
      show({ show_seconds: true }, size);
      expect(screen.getByText("11:00")).toBeTruthy();
      expect(screen.queryByText("11:00:05")).toBeNull();
      expect(screen.getByText("Samstag, 14. November")).toBeTruthy();
      expect(screen.getByText("KW 46")).toBeTruthy();
    },
  );

  it("the tile ticks on the minute change", () => {
    vi.setSystemTime(new Date("2026-11-12T10:00:30Z"));
    show({}, "2x1");
    act(() => vi.advanceTimersByTime(30_000));
    expect(screen.getByText("11:01")).toBeTruthy();
  });
});

describe("isoWeek", () => {
  it.each([
    ["2026-01-01T12:00:00Z", "Europe/Berlin", 1],
    ["2026-12-31T12:00:00Z", "Europe/Berlin", 53],
    ["2027-01-03T12:00:00Z", "Europe/Berlin", 53],
    ["2027-01-04T12:00:00Z", "Europe/Berlin", 1],
    // Sunday night UTC is already Monday in Berlin.
    ["2026-11-15T23:30:00Z", "Europe/Berlin", 47],
  ])("%s in %s is week %i", (instant, zone, week) => {
    expect(isoWeek(new Date(instant), zone)).toBe(week);
  });
});
