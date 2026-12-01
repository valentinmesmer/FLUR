// SPDX-License-Identifier: MIT

export const WEEKDAYS = [
  "monday",
  "tuesday",
  "wednesday",
  "thursday",
  "friday",
  "saturday",
  "sunday",
] as const;
type Weekday = (typeof WEEKDAYS)[number];

/** One task of the plan (backend `Task`). Omitted fields have the defaults of `withDefaults`. */
export interface ChoresTask extends Record<string, unknown> {
  key: string;
  name: string;
  description?: string | null;
  every_periods?: number;
}

/** Fields of the cleaning plan (backend `Config`); a stored config may omit any of them. */
export interface ChoresConfig extends Record<string, unknown> {
  start_weekday?: Weekday;
  length_days?: number;
  catch_up_days?: number;
  tasks_per_person?: number;
  tasks?: ChoresTask[];
}

/** A task with every default filled in. */
export type FullTask = {
  key: string;
  name: string;
  description: string | null;
  every_periods: number;
};

/** The plan with every default filled in, so the form never meets a missing field. */
export type FullConfig = {
  start_weekday: Weekday;
  length_days: number;
  catch_up_days: number;
  tasks_per_person: number;
  tasks: FullTask[];
};

export function fullTask(task: ChoresTask): FullTask {
  return {
    key: task.key,
    name: task.name,
    description: task.description ?? null,
    every_periods: task.every_periods ?? 1,
  };
}

export function withDefaults(config: ChoresConfig): FullConfig {
  return {
    start_weekday: config.start_weekday ?? "monday",
    length_days: config.length_days ?? 7,
    catch_up_days: config.catch_up_days ?? 2,
    tasks_per_person: config.tasks_per_person ?? 1,
    tasks: (config.tasks ?? []).map(fullTask),
  };
}

/** A new task: the name is filled in by the admin, the rest are the defaults (every round). */
export function newTask(name: string, taken: readonly string[]): FullTask {
  return {
    key: newTaskKey(name, taken),
    name,
    description: null,
    every_periods: 1,
  };
}

/** A key (`[a-z0-9-]{1,40}`) for a new task from its name, different from all `taken` keys. */
export function newTaskKey(name: string, taken: readonly string[]): string {
  const base =
    name
      .toLowerCase()
      .replace(/ä/g, "ae")
      .replace(/ö/g, "oe")
      .replace(/ü/g, "ue")
      .replace(/ß/g, "ss")
      .normalize("NFD")
      .replace(/[̀-ͯ]/g, "")
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 36)
      .replace(/-+$/g, "") || "task";
  if (!taken.includes(base)) return base;
  for (let n = 2; ; n += 1) {
    const candidate = `${base}-${n}`;
    if (!taken.includes(candidate)) return candidate;
  }
}
