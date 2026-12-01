// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import type { Entry } from "../entries";
import { horizonOf, planTile } from "../tile-plan";

const TODAY = "2026-11-20";

const e = (
  id: string,
  starts_on: string,
  ends_on = starts_on,
  over: Partial<Entry> = {},
): Entry => ({
  id,
  kind: "todo",
  title: id,
  starts_on,
  ends_on,
  resident_id: null,
  resident_name: null,
  age: null,
  done_on: null,
  series_id: null,
  recurrence: null,
  can_edit: false,
  can_complete: false,
  ...over,
});

const shape = (entries: Entry[]) =>
  planTile(entries, TODAY).groups.map((g) => [g.horizon, g.entries.map((x) => x.id)]);

describe("horizonOf", () => {
  it.each([
    ["2026-11-20", "today"],
    ["2026-11-18", "today"],
    ["2026-11-21", "tomorrow"],
    ["2026-11-22", "week"],
    ["2026-11-26", "week"],
    ["2026-11-27", "later"],
    ["2026-12-03", "later"],
  ])("%s is %s", (start, horizon) => {
    expect(horizonOf(e("x", start, "2026-12-31"), TODAY)).toBe(horizon);
  });
});

describe("planTile", () => {
  it("groups in time order, entries in date order", () => {
    expect(
      shape([
        e("w", "2026-11-24"),
        e("m", "2026-11-21"),
        e("h", "2026-11-20"),
        e("w2", "2026-11-23"),
      ]),
    ).toEqual([
      ["today", ["h"]],
      ["tomorrow", ["m"]],
      ["week", ["w2", "w"]],
    ]);
  });

  it("an entry that began earlier counts today", () => {
    const plan = planTile([e("abs", "2026-11-18", "2026-11-22")], TODAY);
    expect(plan.count).toBe(1);
  });

  it("TLG16: nothing today, one entry tomorrow", () => {
    const plan = planTile([e("m", "2026-11-21")], TODAY);
    expect(plan.count).toBe(0);
    expect(shape([e("m", "2026-11-21")])).toEqual([["tomorrow", ["m"]]]);
  });

  it("nothing at all gives no groups", () => {
    expect(planTile([], TODAY)).toEqual({ count: 0, overdue: 0, groups: [] });
  });

  it("only the week: groups start there", () => {
    expect(shape([e("w", "2026-11-25")])).toEqual([["week", ["w"]]]);
  });

  it("overdue todos open the today group, oldest first", () => {
    const plan = planTile(
      [e("h", "2026-11-20"), e("o2", "2026-11-19"), e("o1", "2026-11-15"), e("m", "2026-11-21")],
      TODAY,
    );
    expect(plan.count).toBe(3);
    expect(plan.overdue).toBe(2);
    expect(shape([e("h", "2026-11-20"), e("o2", "2026-11-19"), e("o1", "2026-11-15")])).toEqual([
      ["today", ["o1", "o2", "h"]],
    ]);
  });

  it("only overdue todos still make a today group", () => {
    const plan = planTile([e("o", "2026-11-18")], TODAY);
    expect(plan).toMatchObject({ count: 1, overdue: 1 });
  });

  it.each<[string, Entry]>([
    ["a done todo from before", e("d", "2026-11-18", "2026-11-18", { done_on: "2026-11-18" })],
    ["a done todo ahead", e("d", "2026-11-22", "2026-11-22", { done_on: "2026-11-19" })],
    ["an absence that is over", e("a", "2026-11-10", "2026-11-19", { kind: "absence" })],
    ["a birthday that is over", e("b", "2026-11-18", "2026-11-18", { kind: "birthday" })],
  ])("leaves out %s", (_, entry) => {
    expect(planTile([entry], TODAY)).toEqual({ count: 0, overdue: 0, groups: [] });
  });

  it("a repeating todo is overdue once: its newest occurrence that has begun", () => {
    const s = (id: string, day: string, done_on: string | null = null) =>
      e(id, day, day, { series_id: "bio", done_on });
    expect(shape([s("a", "2026-11-14"), s("b", "2026-11-17"), s("c", "2026-11-23")])).toEqual([
      ["today", ["b"]],
      ["week", ["c"]],
    ]);
  });

  it("a ticked newest occurrence keeps the missed ones before it hidden", () => {
    const s = (id: string, day: string, done_on: string | null = null) =>
      e(id, day, day, { series_id: "bio", done_on });
    expect(shape([s("a", "2026-11-14"), s("b", "2026-11-17", "2026-11-19")])).toEqual([]);
  });

  it("a repeating todo due today hides its missed occurrences", () => {
    const s = (id: string, day: string) => e(id, day, day, { series_id: "bio" });
    expect(shape([s("a", "2026-11-17"), s("b", "2026-11-20")])).toEqual([["today", ["b"]]]);
  });
});
