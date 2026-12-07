// SPDX-License-Identifier: MIT
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ThemeProvider, useTileSize } from "@/components/ui";
import dashboard from "@/messages/de/dashboard.json";
import ui from "@/messages/de/ui.json";
import views from "@/messages/de/views.json";
import type { ModuleInstance, TileSize } from "@/module-sdk";
import { HomeScreen } from "./HomeScreen";
import type { ViewItem } from "./queries";
import {
  addableInstances,
  cellsOf,
  isNewlyAvailable,
  itemsAt,
  itemsOf,
  layoutOf,
  moveTo,
  resizeTo,
  sizeIn,
  sizesOf,
  startSize,
} from "./view-model";

// A stand-in module: four sizes, one tile that shows the size it is rendered in, and a detail view.
vi.mock("@/modules/registry", async () => {
  const { defineModule } = await import("@/module-sdk");
  const { Clock } = await import("lucide-react");
  const module = defineModule({
    type: "clock",
    icon: Clock,
    sizes: ["1x1", "2x1", "4x1", "4x2"],
    Tile: function SizeTile({ instance }) {
      return (
        <p>
          {useTileSize()} {instance.name}
        </p>
      );
    },
    Widget: ({ instance }) => <p>Detail {instance.name}</p>,
    messages: { de: async () => ({ default: {} }) },
  });
  return { findModule: (type: string) => (type === "clock" ? module : undefined) };
});

function inst(id: string, extra: Partial<ModuleInstance> = {}): ModuleInstance {
  return {
    id,
    module_type: "clock",
    name: `Uhr ${id}`,
    enabled: true,
    available: true,
    config: {},
    config_version: 1,
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:00Z",
    ...extra,
  };
}
const item = (id: string, size: ViewItem["size"] = "2x1", col = 0, row = 0): ViewItem => ({
  instance_id: id,
  size,
  col,
  row,
});

afterEach(cleanup);

describe("view model", () => {
  it("offers only enabled, available, known, unused instances; marks new ones (V3, V6)", () => {
    const all = [
      inst("a"),
      inst("b", { enabled: false }),
      inst("c", { available: false }),
      inst("d", { module_type: "zzz" }),
      inst("e"),
    ];
    expect(addableInstances(all, [item("a")]).map((entry) => entry.id)).toEqual(["e"]);
    expect(
      isNewlyAvailable(inst("n", { created_at: "2026-03-01T00:00:00Z" }), "2026-02-01T00:00:00Z"),
    ).toBe(true);
    expect(isNewlyAvailable(inst("o"), "2026-02-01T00:00:00Z")).toBe(false);
    expect(isNewlyAvailable(inst("n"), null)).toBe(false);
  });

  it("knows the sizes a module offers and falls back to one of them", () => {
    const module = { sizes: ["4x2", "1x1", "2x2"] satisfies TileSize[] };
    expect(sizesOf(module)).toEqual(["1x1", "2x2", "4x2"]);
    expect(sizeIn(["1x1", "2x2"], "2x1")).toBe("1x1");
    expect(sizeIn(["1x1", "2x2"], "2x2")).toBe("2x2");
    expect(sizesOf({ sizes: ["4x1", "2x1"] })).toEqual(["2x1", "4x1"]);
    expect(startSize(module, 4)).toBe("1x1");
    expect(startSize({ sizes: ["1x1", "2x1"] }, 4)).toBe("2x1");
  });

  it("offers only the sizes that fit the columns of the layout", () => {
    const module = { sizes: ["1x1", "2x1", "4x1", "4x2"] satisfies TileSize[] };
    expect(sizesOf(module, 2)).toEqual(["1x1", "2x1"]);
    expect(sizesOf(module, 4)).toEqual(["1x1", "2x1", "4x1", "4x2"]);
    expect(startSize({ sizes: ["4x1"] }, 2)).toBe("1x1");
  });
});

describe("layout", () => {
  const slot = (id: string, size: TileSize, col?: number, row?: number) => ({ id, size, col, row });
  const at = (placed: ReturnType<typeof layoutOf>, id: string) => {
    const widget = placed.find((entry) => entry.id === id);
    return [widget?.col, widget?.row];
  };

  it("without positions flows row by row, like before", () => {
    const placed = layoutOf(
      [slot("a", "1x1"), slot("b", "2x1"), slot("c", "4x1"), slot("d", "1x1")],
      4,
    );
    expect([at(placed, "a"), at(placed, "b"), at(placed, "c"), at(placed, "d")]).toEqual([
      [0, 0],
      [1, 0],
      [0, 1],
      [0, 2],
    ]);
  });

  it("keeps stored positions: small, medium and wide each on their own row, anywhere", () => {
    const placed = layoutOf(
      [slot("a", "1x1", 3, 0), slot("b", "2x1", 1, 1), slot("c", "4x1", 0, 2)],
      4,
    );
    expect([at(placed, "a"), at(placed, "b"), at(placed, "c")]).toEqual([
      [3, 0],
      [1, 1],
      [0, 2],
    ]);
  });

  it("puts widgets without a position after the others, and an overlapping one in the next free spot", () => {
    const placed = layoutOf([slot("a", "2x2", 0, 0), slot("b", "1x1", 1, 1), slot("c", "1x1")], 4);
    expect(at(placed, "b")).toEqual([2, 0]);
    expect(at(placed, "c")).toEqual([3, 0]);
  });

  it("a moved widget pushes the ones in its way down, in turn, and leaves the others", () => {
    const placed = layoutOf(
      [
        slot("a", "1x1", 0, 0),
        slot("b", "2x1", 0, 1),
        slot("c", "4x1", 0, 2),
        slot("d", "1x1", 3, 0),
      ],
      4,
    );
    const moved = moveTo(placed, 4, "a", 0, 1);
    expect([at(moved, "a"), at(moved, "b"), at(moved, "c"), at(moved, "d")]).toEqual([
      [0, 1],
      [0, 2],
      [0, 3],
      [3, 0],
    ]);
    const onto = moveTo(placed, 4, "d", 0, 0);
    expect([at(onto, "d"), at(onto, "a"), at(onto, "b"), at(onto, "c")]).toEqual([
      [0, 0],
      [0, 1],
      [0, 2],
      [0, 3],
    ]);
  });

  it("closes rows that are left empty", () => {
    const placed = layoutOf(
      [slot("a", "1x1", 0, 0), slot("b", "2x1", 0, 3), slot("c", "2x2", 2, 4)],
      4,
    );
    expect([at(placed, "a"), at(placed, "b"), at(placed, "c")]).toEqual([
      [0, 0],
      [0, 1],
      [2, 2],
    ]);
    const moved = moveTo(
      layoutOf([slot("a", "1x1", 0, 0), slot("b", "4x1", 0, 1)], 4),
      4,
      "a",
      0,
      1,
    );
    expect([at(moved, "a"), at(moved, "b")]).toEqual([
      [0, 0],
      [0, 1],
    ]);
  });

  it("clamps a moved widget to the grid", () => {
    const placed = layoutOf([slot("a", "2x1", 0, 0)], 4);
    expect(at(moveTo(placed, 4, "a", 9, 2), "a")).toEqual([2, 0]);
    expect(at(moveTo(placed, 4, "a", -3, -3), "a")).toEqual([0, 0]);
  });

  it("a resized widget grows in place and pushes what it now overlaps down", () => {
    const placed = layoutOf([slot("a", "1x1", 0, 0), slot("b", "1x1", 1, 0)], 4);
    expect([
      at(resizeTo(placed, 4, "a", "2x1"), "a"),
      at(resizeTo(placed, 4, "a", "2x1"), "b"),
    ]).toEqual([
      [0, 0],
      [1, 1],
    ]);
    expect(at(resizeTo(placed, 4, "b", "4x1"), "b")).toEqual([0, 0]);
    expect(at(resizeTo(placed, 4, "b", "4x1"), "a")).toEqual([0, 1]);
  });

  it("a phone grid has two columns: wide widgets are clamped and rows are filled in order", () => {
    const placed = layoutOf(
      [slot("a", "1x1"), slot("b", "2x1"), slot("c", "1x1"), slot("d", "1x1")],
      2,
    );
    expect([at(placed, "a"), at(placed, "b"), at(placed, "c"), at(placed, "d")]).toEqual([
      [0, 0],
      [0, 1],
      [0, 2],
      [1, 2],
    ]);
    expect(at(moveTo(placed, 2, "a", 9, 0), "a")).toEqual([1, 0]);
  });

  it("writes placed widgets into items, ordered by position", () => {
    const placed = moveTo(layoutOf([slot("a", "1x1"), slot("b", "2x1")], 4), 4, "a", 3, 1);
    expect(itemsOf(placed)).toEqual([
      { instance_id: "b", size: "2x1", col: 1, row: 0 },
      { instance_id: "a", size: "1x1", col: 3, row: 1 },
    ]);
  });
});

describe("itemsAt", () => {
  const instances = [inst("a"), inst("b"), inst("c")];

  it("keeps a view of a layout with as many columns", () => {
    const items = [item("a", "1x1", 3, 0), item("b", "2x1", 1, 1)];
    expect(itemsAt(items, "kiosk", 4, instances)).toEqual(items);
    expect(itemsAt(items, "desktop", 4, instances)).toEqual(items);
  });

  it("projects a four-column view on two columns in reading order, at most two wide", () => {
    const items = [item("c", "1x1", 3, 0), item("a", "4x1", 0, 1), item("b", "1x1", 0, 0)];
    expect(itemsAt(items, "kiosk", 2, instances)).toEqual([
      { instance_id: "b", size: "1x1", col: 0, row: 0 },
      { instance_id: "c", size: "1x1", col: 1, row: 0 },
      { instance_id: "a", size: "2x1", col: 0, row: 1 },
    ]);
  });
});

describe("cellsOf", () => {
  it("V4: skips disabled, unavailable, unknown and skipped instances but keeps the rest", () => {
    const cells = cellsOf(
      [item("a"), item("b"), item("c"), item("d"), item("x")],
      [inst("a"), inst("b", { enabled: false }), inst("c", { module_type: "zzz" }), inst("d")],
      ["d"],
    );
    expect(cells.map((cell) => cell.instance.id)).toEqual(["a"]);
  });

  it("shows a size the module does not offer in the first one it offers", () => {
    expect(cellsOf([item("a", "2x2")], [inst("a")])[0]?.size).toBe("1x1");
  });
});

describe("HomeScreen", () => {
  function show(
    items = [item("a", "1x1"), item("b", "2x1")],
    hrefFor?: (id: string) => string,
    columns = 4,
  ) {
    return render(
      <NextIntlClientProvider locale="de" messages={{ ui, dashboard, views }}>
        <ThemeProvider>
          <HomeScreen
            actorKind="user"
            tenantId="t1"
            timeZone="Europe/Berlin"
            items={items}
            columns={columns}
            instances={[inst("a"), inst("b")]}
            empty={<p>leer</p>}
            hrefFor={hrefFor}
          />
        </ThemeProvider>
      </NextIntlClientProvider>,
    );
  }

  it("shows each widget in its size at its place on the grid", () => {
    const { container } = show([
      { instance_id: "a", size: "1x1", col: 3, row: 0 },
      { instance_id: "b", size: "2x1", col: 1, row: 1 },
    ]);
    expect(screen.getByText("1x1 Uhr a")).toBeTruthy();
    expect(screen.getByText("2x1 Uhr b")).toBeTruthy();
    const cells = container.querySelectorAll("li");
    expect(cells[0]?.style.getPropertyValue("--c")).toBe("4");
    expect(cells[0]?.style.getPropertyValue("--w")).toBe("1");
    expect(cells[1]?.style.getPropertyValue("--c")).toBe("2");
    expect(cells[1]?.style.getPropertyValue("--r")).toBe("2");
    expect(cells[1]?.style.getPropertyValue("--w")).toBe("2");
  });

  it("a full-width widget spans the whole row, two rows high", () => {
    const { container } = show([item("a", "4x2")]);
    expect(screen.getByText("4x2 Uhr a")).toBeTruthy();
    const cell = container.querySelector("li");
    expect(cell?.style.getPropertyValue("--w")).toBe("4");
    expect(cell?.style.getPropertyValue("--h")).toBe("2");
    expect(cell?.className).toContain("row-span-2");
  });

  it("a tap opens the detail view and back returns to the grid", async () => {
    show();
    await userEvent.click(screen.getByRole("button", { name: "Uhr b öffnen" }));
    expect(screen.getByText("Detail Uhr b")).toBeTruthy();
    expect(screen.queryByText("1x1 Uhr a")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Zurück" }));
    expect(screen.getByText("1x1 Uhr a")).toBeTruthy();
  });

  it("a tile's content lies beside the opening control, not inside it (TL17)", () => {
    show();
    const open = screen.getByRole("button", { name: "Uhr b öffnen" });
    expect(open.childElementCount).toBe(0);
  });

  it("with hrefFor the widgets are links to the module's page and nothing opens in place", async () => {
    show(undefined, (id) => `/t/wg/m/${id}`);
    const link = screen.getByRole("link", { name: "Uhr b öffnen" });
    expect(link.getAttribute("href")).toBe("/t/wg/m/b");
    expect(screen.queryByRole("button", { name: "Uhr b öffnen" })).toBeNull();
    expect(screen.getByRole("link", { name: "Uhr a öffnen" }).getAttribute("href")).toBe(
      "/t/wg/m/a",
    );
  });

  it("a phone shows two columns", () => {
    const { container } = show([item("a", "1x1", 0, 0), item("b", "1x1", 1, 0)], undefined, 2);
    expect(container.querySelector("ul")?.className).toContain("grid-cols-2");
    expect(container.querySelector("ul")?.className).not.toContain("grid-cols-4");
  });

  it("shows the empty slot when nothing can be rendered", () => {
    const { container } = render(
      <NextIntlClientProvider locale="de" messages={{ views }}>
        <HomeScreen
          tenantId="t1"
          actorKind="user"
          items={[]}
          columns={4}
          instances={[]}
          empty={<p>leer</p>}
        />
      </NextIntlClientProvider>,
    );
    expect(container.textContent).toBe("leer");
  });
});
