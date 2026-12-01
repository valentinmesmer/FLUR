// SPDX-License-Identifier: MIT
/**
 * The only frontend list of modules. A CI test compares it with `GET /module-types`
 * (`registry.test.ts`). Adding a module = one import and one array entry.
 */
import type { RegisteredModule } from "@/module-sdk";
import analytics from "./analytics";
import bring from "./bring";
import calendar from "./calendar";
import chores from "./chores";
import clock from "./clock";
import expenses from "./expenses";
import mvg from "./mvg";
import transit from "./transit";

export const modules: readonly RegisteredModule[] = [
  clock,
  mvg,
  transit,
  bring,
  chores,
  calendar,
  expenses,
  analytics,
];

/** The module of a type, or `undefined` when the frontend does not know it. */
export function findModule(type: string): RegisteredModule | undefined {
  return modules.find((module) => module.type === type);
}
