// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import {
  fitLines,
  leadRepeatsGroup,
  type TileLine,
  type TileSlot,
  tileDetail,
  tileSceneShape,
} from "./tile";
import { TILE_SIZE_ORDER } from "./tile-sizes";

const flat = (count: number): TileLine[] =>
  Array.from({ length: count }, (_, index) => ({ key: `l${index + 1}`, primary: `L${index + 1}` }));

const grouped = (group: string, count: number): TileLine[] =>
  Array.from({ length: count }, (_, index) => ({
    key: `${group}${index + 1}`,
    primary: `${group}${index + 1}`,
    group,
  }));

/** Compact form: "#A" for a heading, the key for a line. */
const show = (columns: TileSlot[][]): string[][] =>
  columns.map((column) =>
    column.map((slot) => (slot.kind === "heading" ? `#${slot.group}` : slot.line.key)),
  );

describe("fitLines", () => {
  it("TLG6: flat lines fill the left column first, top to bottom", () => {
    const result = fitLines({ lines: flat(10), grouped: false, columns: 2, capacity: 4 });
    expect(show(result)).toEqual([
      ["l1", "l2", "l3", "l4"],
      ["l5", "l6", "l7", "l8"],
    ]);
  });

  it("flat lines that all fit are spread evenly over the columns", () => {
    const result = fitLines({ lines: flat(3), grouped: false, columns: 2, capacity: 4 });
    expect(show(result)).toEqual([["l1", "l2"], ["l3"]]);
  });

  it("TLG7: space is shared between groups", () => {
    const lines = [...grouped("A", 6), ...grouped("B", 1)];
    const result = fitLines({ lines, grouped: true, columns: 1, capacity: 6 });
    expect(show(result)).toEqual([["#A", "A1", "A2", "A3", "#B", "B1"]]);
  });

  it("TLG8: groups are dealt to the columns in turn", () => {
    const lines = [...grouped("A", 2), ...grouped("B", 2), ...grouped("C", 2)];
    const result = fitLines({ lines, grouped: true, columns: 2, capacity: 8 });
    expect(show(result)).toEqual([
      ["#A", "A1", "A2", "#C", "C1", "C2"],
      ["#B", "B1", "B2"],
    ]);
  });

  it("TLG9: a group that cannot show one line is left out", () => {
    const lines = [...grouped("A", 4), ...grouped("B", 1), ...grouped("C", 1)];
    const result = fitLines({ lines, grouped: true, columns: 1, capacity: 3 });
    expect(show(result)).toEqual([["#A", "A1", "A2"]]);
  });

  it("regroups lines by first appearance, keeping each group's order", () => {
    const lines = [
      { key: "a1", primary: "", group: "A" },
      { key: "b1", primary: "", group: "B" },
      { key: "a2", primary: "", group: "A" },
    ];
    const result = fitLines({ lines, grouped: true, columns: 1, capacity: 10 });
    expect(show(result)).toEqual([["#A", "a1", "a2", "#B", "b1"]]);
  });

  it("lines without a group get no heading in grouped mode", () => {
    const result = fitLines({ lines: flat(3), grouped: true, columns: 1, capacity: 10 });
    expect(show(result)).toEqual([["l1", "l2", "l3"]]);
  });

  it("capacity 0 yields empty columns", () => {
    expect(show(fitLines({ lines: flat(3), grouped: false, columns: 2, capacity: 0 }))).toEqual([
      [],
      [],
    ]);
    expect(
      show(fitLines({ lines: grouped("A", 3), grouped: true, columns: 1, capacity: 0 })),
    ).toEqual([[]]);
  });

  it("no lines yields empty columns", () => {
    expect(show(fitLines({ lines: [], grouped: true, columns: 2, capacity: 5 }))).toEqual([[], []]);
  });
});

describe("fitLines, ordered groups", () => {
  const day = [...grouped("H", 5), ...grouped("M", 3)];
  const fitTo = (columns: number, capacity: number, isGrouped = true, lines = day) =>
    show(fitLines({ lines, grouped: isGrouped, columns, capacity, groupFill: "order" }));

  it("TLG13: Heute fills the rows, Morgen is left out", () => {
    expect(fitTo(1, 6)).toEqual([["#H", "H1", "H2", "H3", "H4", "H5"]]);
  });

  it("TLG14: a later group gets the rows the earlier one leaves", () => {
    expect(fitTo(1, 8)).toEqual([["#H", "H1", "H2", "H3", "H4", "H5", "#M", "M1"]]);
  });

  it("a group that cannot show heading and one line is left out", () => {
    expect(fitTo(1, 7)).toEqual([["#H", "H1", "H2", "H3", "H4", "H5"]]);
  });

  it("TL12: a group that does not fit the rest of a column starts the next one", () => {
    expect(fitTo(2, 7)).toEqual([
      ["#H", "H1", "H2", "H3", "H4", "H5"],
      ["#M", "M1", "M2", "M3"],
    ]);
  });

  it("TL12: a group too big for an empty column is cut, the next flows on", () => {
    const lines = [...grouped("H", 9), ...grouped("M", 1)];
    expect(fitTo(2, 4, true, lines)).toEqual([
      ["#H", "H1", "H2", "H3"],
      ["#M", "M1"],
    ]);
  });

  it("TLG15: ungrouped sizes show the first group's lines only, without headings", () => {
    expect(fitTo(1, 3, false)).toEqual([["H1", "H2", "H3"]]);
    expect(fitTo(2, 4, false)).toEqual([
      ["H1", "H2", "H3"],
      ["H4", "H5"],
    ]);
    expect(fitTo(1, 9, false)).toEqual([["H1", "H2", "H3", "H4", "H5"]]);
  });

  it("share stays the default", () => {
    const shared = fitLines({ lines: day, grouped: true, columns: 1, capacity: 6 });
    expect(show(shared)).toEqual([["#H", "H1", "H2", "#M", "M1", "M2"]]);
  });
});

describe("tileDetail", () => {
  it("TLG5: what each size shows", () => {
    const table = Object.fromEntries(
      TILE_SIZE_ORDER.map((size) => {
        const d = tileDetail(size);
        return [size, [d.glance, d.secondary, d.grouped, d.maxColumns, d.fallbackRows]];
      }),
    );
    expect(table).toEqual({
      "1x1": [true, false, false, 1, 3],
      "2x1": [false, true, false, 1, 3],
      "3x1": [false, true, false, 2, 3],
      "4x1": [false, true, false, 3, 3],
      "1x2": [false, false, false, 1, 8],
      "2x2": [false, true, true, 1, 8],
      "3x2": [false, true, true, 2, 8],
      "4x2": [false, true, true, 3, 8],
    });
  });
});

describe("leadRepeatsGroup", () => {
  const line: TileLine = {
    key: "a",
    lead: "morgen",
    primary: "Glas wegbringen",
    group: "Morgen",
    leadIsGroup: true,
  };

  it("TLG17: hides a lead that repeats its heading only in grouped sizes", () => {
    expect(leadRepeatsGroup(line, true)).toBe(true);
    expect(leadRepeatsGroup(line, false)).toBe(false);
    expect(leadRepeatsGroup({ ...line, leadIsGroup: false }, true)).toBe(false);
    expect(leadRepeatsGroup({ ...line, group: undefined }, true)).toBe(false);
  });
});

describe("tileSceneShape", () => {
  it("TLG20: one high is a row, one wide and two high a column, the rest blocks; 1x1 has none", () => {
    expect(Object.fromEntries(TILE_SIZE_ORDER.map((size) => [size, tileSceneShape(size)]))).toEqual(
      {
        "1x1": null,
        "2x1": "row",
        "3x1": "row",
        "4x1": "row",
        "1x2": "column",
        "2x2": "block",
        "3x2": "block",
        "4x2": "block",
      },
    );
  });
});
