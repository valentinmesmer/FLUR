// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { addDays, addMonths, firstOf, lastOf, laterOf, monthOf, todayIn } from "../days";
import {
  agendaPath,
  type Calendar,
  type Entry,
  markTicked,
  planAgenda,
  upcomingPath,
} from "../entries";

describe("day arithmetic", () => {
  it("moves days across month and year ends and leap days", () => {
    expect(addDays("2026-11-30", 1)).toBe("2026-12-01");
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2028-02-28", 1)).toBe("2028-02-29");
    expect(addDays("2026-03-01", -1)).toBe("2026-02-28");
  });

  it("is not moved by daylight saving time", () => {
    expect(addDays("2026-03-28", 2)).toBe("2026-03-30");
    expect(addDays("2026-10-24", 2)).toBe("2026-10-26");
  });

  it("moves months across the year", () => {
    expect(addMonths({ year: 2026, month: 12 }, 1)).toEqual({ year: 2027, month: 1 });
    expect(addMonths({ year: 2026, month: 1 }, -1)).toEqual({ year: 2025, month: 12 });
    expect(addMonths({ year: 2026, month: 11 }, -11)).toEqual({ year: 2025, month: 12 });
    expect(monthOf("2026-11-20")).toEqual({ year: 2026, month: 11 });
    expect(firstOf({ year: 2026, month: 2 })).toBe("2026-02-01");
  });

  it("ends a month on its last day", () => {
    expect(lastOf({ year: 2026, month: 11 })).toBe("2026-11-30");
    expect(lastOf({ year: 2026, month: 12 })).toBe("2026-12-31");
    expect(lastOf({ year: 2028, month: 2 })).toBe("2028-02-29");
  });

  it("reads today in the flat's time zone", () => {
    const late = new Date("2026-11-20T23:30:00Z");
    expect(todayIn("Europe/Berlin", late)).toBe("2026-11-21");
    expect(todayIn("UTC", late)).toBe("2026-11-20");
  });

  it("orders days", () => {
    expect(laterOf("2026-11-20", "2026-11-21")).toBe("2026-11-21");
    expect(laterOf("2026-12-01", "2026-11-21")).toBe("2026-12-01");
  });
});

function entry(over: Partial<Entry> & Pick<Entry, "kind">): Entry {
  return {
    id: "e",
    title: null,
    starts_on: "2026-11-20",
    ends_on: "2026-11-20",
    resident_id: null,
    resident_name: null,
    age: null,
    done_on: null,
    can_edit: true,
    can_complete: false,
    ...over,
  };
}

describe("entry helpers", () => {
  const entries = [
    entry({ id: "a", kind: "absence", starts_on: "2026-11-18", ends_on: "2026-11-22" }),
    entry({ id: "t", kind: "todo", starts_on: "2026-11-20" }),
  ];

  it("asks for a number of days from a day, both included", () => {
    expect(upcomingPath("2026-11-20", 14)).toBe("/entries?from=2026-08-01&to=2026-12-03");
  });

  it("ticks a todo with today's day and back", () => {
    const calendar: Calendar = { today: "2026-11-20", kinds: [], entries };
    const done = markTicked(calendar, "t", true);
    expect(done?.entries[1]?.done_on).toBe("2026-11-20");
    expect(markTicked(done, "t", false)?.entries[1]?.done_on).toBeNull();
    expect(markTicked(undefined, "t", true)).toBeUndefined();
  });
});

describe("agenda query", () => {
  it.each([
    [
      "the current month reaches three months back",
      2026,
      11,
      "2026-11-20",
      "2026-08-01&to=2026-11-30",
    ],
    ["also on the first and across the year", 2027, 1, "2027-01-01", "2026-10-01&to=2027-01-31"],
    ["a past month asks for itself", 2026, 10, "2026-11-20", "2026-10-01&to=2026-10-31"],
    ["a later month asks for itself", 2026, 12, "2026-11-20", "2026-12-01&to=2026-12-31"],
  ])("%s", (_, year, month, today, range) => {
    expect(agendaPath({ year, month }, today)).toBe(`/entries?from=${range}`);
  });
});

describe("agenda", () => {
  const todo = (id: string, day: string, done_on: string | null = null) =>
    entry({ id, kind: "todo", starts_on: day, ends_on: day, done_on });
  const absence = (id: string, starts_on: string, ends_on: string) =>
    entry({ id, kind: "absence", starts_on, ends_on });
  const TODAY = "2026-11-20";
  const NOVEMBER = ["2026-11-01", "2026-11-30"] as const;

  const cases: {
    name: string;
    entries: Entry[];
    month?: readonly [string, string];
    overdue?: string[];
    earlier?: [string, string[]][];
    days?: [string, string[]][];
  }[] = [
    { name: "nothing entered", entries: [] },
    {
      name: "days from today in date order, entries of a day in their order",
      entries: [todo("b", "2026-11-25"), todo("a", TODAY), todo("c", "2026-11-25")],
      days: [
        [TODAY, ["a"]],
        ["2026-11-25", ["b", "c"]],
      ],
    },
    {
      name: "an open todo from before today is overdue, a done one is earlier",
      entries: [todo("open", "2026-11-18"), todo("done", "2026-11-19", "2026-11-19")],
      overdue: ["open"],
      earlier: [["2026-11-19", ["done"]]],
    },
    {
      name: "overdue reaches back before the month; nothing else from there shows",
      entries: [
        todo("old", "2026-09-30"),
        todo("done-before", "2026-10-30", "2026-10-31"),
        absence("gone", "2026-10-01", "2026-10-31"),
      ],
      overdue: ["old"],
    },
    {
      name: "a todo of an earlier day ticked today stays in the overdue group",
      entries: [
        todo("old", "2026-10-30", TODAY),
        todo("late", "2026-11-18", TODAY),
        todo("yesterday", "2026-11-18", "2026-11-19"),
        todo("today", TODAY, TODAY),
      ],
      overdue: ["old", "late"],
      earlier: [["2026-11-18", ["yesterday"]]],
      days: [[TODAY, ["today"]]],
    },
    {
      name: "an entry running today is listed once, under today",
      entries: [
        absence("running", "2026-11-18", "2026-11-22"),
        absence("ends", "2026-11-02", TODAY),
      ],
      days: [[TODAY, ["running", "ends"]]],
    },
    {
      name: "an entry that is over counts on its first day, not before the month",
      entries: [absence("over", "2026-10-28", "2026-11-03")],
      earlier: [["2026-11-01", ["over"]]],
    },
    {
      name: "another past month shows every day and no overdue group",
      month: ["2026-10-01", "2026-10-31"],
      entries: [absence("a", "2026-09-28", "2026-10-02"), todo("open", "2026-10-05")],
      days: [
        ["2026-10-01", ["a"]],
        ["2026-10-05", ["open"]],
      ],
    },
    {
      name: "a later month shows every day; what does not touch it is left out",
      month: ["2026-12-01", "2026-12-31"],
      entries: [todo("in", "2026-12-09"), todo("out", "2026-11-30"), todo("after", "2027-01-01")],
      days: [["2026-12-09", ["in"]]],
    },
  ];

  it.each(cases)("$name", ({ entries, month = NOVEMBER, overdue, earlier, days }) => {
    const agenda = planAgenda(entries, month[0], month[1], TODAY);
    const ids = (groups: typeof agenda.days) =>
      groups.map((group) => [group.day, group.entries.map((e) => e.id)]);
    expect(agenda.overdue.map((e) => e.id)).toEqual(overdue ?? []);
    expect(ids(agenda.earlier)).toEqual(earlier ?? []);
    expect(ids(agenda.days)).toEqual(days ?? []);
  });
});

describe("agenda of a repeating todo", () => {
  const occurrence = (day: string, done_on: string | null = null) =>
    entry({ id: day, series_id: "bin", kind: "todo", starts_on: day, ends_on: day, done_on });
  const first = "2026-11-01";
  const last = "2026-11-30";

  it.each([
    [
      "missed occurrences are one overdue row, the newest",
      ["2026-11-12", "2026-11-15"],
      ["2026-11-15"],
    ],
    ["today's occurrence replaces the missed ones", ["2026-11-15", "2026-11-20"], []],
    ["a later one does not replace anything yet", ["2026-11-15", "2026-11-23"], ["2026-11-15"]],
  ])("%s", (_, days, overdue) => {
    const agenda = planAgenda(
      days.map((day) => occurrence(day)),
      first,
      last,
      "2026-11-20",
    );
    expect(agenda.overdue.map((e) => e.id)).toEqual(overdue);
    expect(agenda.earlier).toEqual([]);
  });

  it("does not bring older ones back once the newest is ticked", () => {
    const entries = [occurrence("2026-11-12"), occurrence("2026-11-15", "2026-11-20")];
    const agenda = planAgenda(entries, first, last, "2026-11-20");
    expect(agenda.overdue.map((e) => e.id)).toEqual(["2026-11-15"]);
    expect(agenda.earlier).toEqual([]);
  });
});
