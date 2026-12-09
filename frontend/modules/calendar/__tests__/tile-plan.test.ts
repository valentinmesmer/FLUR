// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { daysBetween } from "../days";
import type { Entry } from "../entries";
import { planTile } from "../tile-plan";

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

const shape = (entries: Entry[]) => {
  const { open, notes, done } = planTile(entries, TODAY);
  return [open, notes, done].map((list) => list.map((x) => x.id));
};

describe("planTile", () => {
  it("open todos: overdue ones oldest first, then today's", () => {
    const entries = [e("h", TODAY), e("o2", "2026-11-19"), e("o1", "2026-11-15")];
    expect(shape(entries)).toEqual([["o1", "o2", "h"], [], []]);
    expect(planTile(entries, TODAY).overdue).toBe(2);
  });

  it("birthdays and running absences are notes", () => {
    expect(
      shape([
        e("abs", "2026-11-18", "2026-11-22", { kind: "absence" }),
        e("b", TODAY, TODAY, { kind: "birthday" }),
      ]),
    ).toEqual([[], ["abs", "b"], []]);
  });

  it("todos ticked today are kept apart as done", () => {
    expect(
      shape([
        e("a", TODAY, TODAY, { done_on: TODAY }),
        e("o", "2026-11-18", "2026-11-18", { done_on: TODAY }),
      ]),
    ).toEqual([[], [], ["a", "o"]]);
  });

  it.each<[string, Entry]>([
    ["tomorrow's todo", e("m", "2026-11-21")],
    ["tomorrow's todo ticked early", e("m", "2026-11-21", "2026-11-21", { done_on: TODAY })],
    ["a todo done before", e("d", "2026-11-18", "2026-11-18", { done_on: "2026-11-19" })],
    ["a coming absence", e("a", "2026-11-21", "2026-11-23", { kind: "absence" })],
    ["an absence that is over", e("a", "2026-11-10", "2026-11-19", { kind: "absence" })],
  ])("leaves out %s", (_, entry) => {
    expect(shape([entry])).toEqual([[], [], []]);
  });

  it("a repeating todo is overdue once: its newest occurrence that has begun", () => {
    const s = (id: string, day: string, done_on: string | null = null) =>
      e(id, day, day, { series_id: "bio", done_on });
    expect(shape([s("a", "2026-11-14"), s("b", "2026-11-17"), s("c", "2026-11-23")])).toEqual([
      ["b"],
      [],
      [],
    ]);
    expect(shape([s("a", "2026-11-14"), s("b", "2026-11-17", TODAY)])).toEqual([[], [], ["b"]]);
    expect(shape([s("a", "2026-11-17"), s("b", TODAY)])).toEqual([["b"], [], []]);
  });
});

describe("daysBetween", () => {
  it.each([
    ["2026-11-19", "2026-11-20", 1],
    ["2026-10-24", "2026-11-20", 27],
    ["2026-12-31", "2027-01-02", 2],
  ])("from %s to %s", (from, to, days) => {
    expect(daysBetween(from, to)).toBe(days);
  });
});
