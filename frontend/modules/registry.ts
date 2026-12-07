// SPDX-License-Identifier: MIT
/**
 * The only frontend list of modules. A CI test compares it with `GET /module-types`
 * (`registry.test.ts`). Adding a module = one import and one array entry.
 */
import type { RegisteredModule } from "@/module-sdk";
import analytics from "./analytics";
import calendar from "./calendar";
import chores from "./chores";
import expenses from "./expenses";
import mvg from "./mvg";
import shopping from "./shopping";
import transit from "./transit";
import weather from "./weather";

export const modules: readonly RegisteredModule[] = [
  mvg,
  weather,
  transit,
  shopping,
  chores,
  calendar,
  expenses,
  analytics,
];

/** The module of a type, or `undefined` when the frontend does not know it. */
export function findModule(type: string): RegisteredModule | undefined {
  return modules.find((module) => module.type === type);
}
