// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { type Entry, planDetail, planSeries } from "../entries";

const TODAY = "2026-11-20";

function entry(over: Partial<Entry> & Pick<Entry, "id">): Entry {
  return {
    kind: "todo",
    title: over.id,
    starts_on: TODAY,
    ends_on: over.starts_on ?? TODAY,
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

const todo = (id: string, day: string, done_on: string | null = null) =>
  entry({ id, starts_on: day, ends_on: day, done_on });
const occurrence = (series: string, day: string, done_on: string | null = null) =>
  entry({
    id: `${series}-${day}`,
    series_id: series,
    starts_on: day,
    ends_on: day,
    done_on,
    recurrence: { frequency: "daily", interval: 3, until: null },
  });

describe("detail plan", () => {
  const ids = (entries: Entry[]) => entries.map((e) => e.id);
  const days = (groups: { day: string; entries: Entry[] }[]) =>
    groups.map((g) => [g.day, ids(g.entries)]);

  const cases: {
    name: string;
    entries: Entry[];
    today?: string[];
    ahead?: [string, string[]][];
  }[] = [
    { name: "nothing entered", entries: [] },
    {
      name: "overdue todos come first, oldest first, then today's entries",
      entries: [
        todo("now", TODAY),
        todo("late", "2026-11-18"),
        todo("older", "2026-09-02"),
        todo("later", "2026-11-22"),
      ],
      today: ["older", "late", "now"],
      ahead: [["2026-11-22", ["later"]]],
    },
    {
      name: "a missed occurrence of a series is overdue once, the newest",
      entries: [occurrence("bin", "2026-11-14"), occurrence("bin", "2026-11-17")],
      today: ["bin-2026-11-17"],
    },
    {
      name: "a todo ticked today stays in the section",
      entries: [todo("done", "2026-11-18", TODAY)],
      today: ["done"],
    },
    {
      name: "a series is listed once ahead, at its first day after today",
      entries: [
        occurrence("bin", TODAY),
        occurrence("bin", "2026-11-23"),
        occurrence("bin", "2026-11-26"),
        todo("other", "2026-11-26"),
      ],
      today: ["bin-2026-11-20"],
      ahead: [["2026-11-26", ["other"]]],
    },
    {
      name: "a series that is overdue is not listed ahead",
      entries: [occurrence("bin", "2026-11-18"), occurrence("bin", "2026-11-21")],
      today: ["bin-2026-11-18"],
    },
    {
      name: "ticking today's todo of a series brings up the next one, once",
      entries: [
        occurrence("bin", TODAY, TODAY),
        occurrence("bin", "2026-11-23"),
        occurrence("bin", "2026-11-26"),
      ],
      today: ["bin-2026-11-20"],
      ahead: [["2026-11-23", ["bin-2026-11-23"]]],
    },
    {
      name: "open todos first, then birthdays and absences, then what was ticked today",
      entries: [
        todo("ticked", TODAY, TODAY),
        entry({ id: "away", kind: "absence", starts_on: TODAY, ends_on: TODAY }),
        todo("open", TODAY),
        todo("late", "2026-11-18"),
      ],
      today: ["late", "open", "away", "ticked"],
    },
    {
      name: "nothing that is over is listed",
      entries: [todo("over", "2026-11-10", "2026-11-10")],
    },
    {
      name: "an entry running today counts for today, not ahead",
      entries: [
        entry({ id: "trip", kind: "absence", starts_on: "2026-11-18", ends_on: "2026-11-22" }),
      ],
      today: ["trip"],
    },
  ];

  it.each(cases)("$name", ({ entries, today, ahead }) => {
    const plan = planDetail(entries, TODAY, "2027-08-01");
    expect(ids(plan.today)).toEqual(today ?? []);
    expect(days(plan.ahead)).toEqual(ahead ?? []);
  });

  it("leaves out what lies beyond the last day", () => {
    const plan = planDetail([todo("far", "2026-12-30")], TODAY, "2026-12-01");
    expect(plan.ahead).toEqual([]);
  });
});

describe("series plan", () => {
  const cases: { name: string; entries: Entry[]; expected: string[] }[] = [
    { name: "no repeating entry, no series", entries: [todo("a", TODAY)], expected: [] },
    {
      name: "the first occurrence from today on, once per series",
      entries: [
        occurrence("bin", "2026-11-14"),
        occurrence("bin", "2026-11-23"),
        occurrence("bin", "2026-11-26"),
      ],
      expected: ["bin-2026-11-23"],
    },
    {
      name: "today counts, whether ticked or not",
      entries: [occurrence("bin", TODAY, TODAY), occurrence("bin", "2026-11-23")],
      expected: ["bin-2026-11-20"],
    },
    {
      name: "a series without an occurrence from today on is left out",
      entries: [occurrence("old", "2026-11-14"), occurrence("old", "2026-11-17")],
      expected: [],
    },
    {
      name: "sorted by the day, then by the text",
      entries: [
        { ...occurrence("b", "2026-11-25"), title: "Bad" },
        { ...occurrence("a", "2026-11-25"), title: "Altglas" },
        { ...occurrence("c", "2026-11-22"), title: "Zeitung" },
      ],
      expected: ["c-2026-11-22", "a-2026-11-25", "b-2026-11-25"],
    },
  ];

  it.each(cases)("$name", ({ entries, expected }) => {
    expect(planSeries(entries, TODAY).map((e) => e.id)).toEqual(expected);
  });
});
