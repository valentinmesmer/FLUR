// SPDX-License-Identifier: MIT
import { LineCounter, parseDocument, stringify } from "yaml";
import type { ModuleConfig } from "@/module-sdk";

export type YamlParseResult =
  | { ok: true; value: ModuleConfig }
  | { ok: false; message: string; line: number; column: number };

/**
 * YAML text -> configuration object. An empty document is `{}`; anything but a mapping at the
 * top level, syntax errors and duplicate keys are errors (with the 1-based position).
 */
export function parseConfigYaml(text: string): YamlParseResult {
  const lineCounter = new LineCounter();
  const doc = parseDocument(text, { lineCounter, uniqueKeys: true });
  const first = doc.errors[0];
  if (first) {
    const { line, col } = lineCounter.linePos(first.pos[0]);
    return { ok: false, message: first.message.split("\n")[0] ?? first.message, line, column: col };
  }
  const value: unknown = doc.toJS();
  if (value === null || value === undefined) return { ok: true, value: {} };
  if (typeof value !== "object" || Array.isArray(value)) {
    return { ok: false, message: "The configuration must be a mapping", line: 1, column: 1 };
  }
  return { ok: true, value: value as ModuleConfig };
}

/** Configuration object -> YAML text (2 spaces, no line folding). */
export function stringifyConfig(value: ModuleConfig): string {
  return stringify(value, { indent: 2, lineWidth: 0 });
}

/** One step of a JSON path: property name or array index. */
export type PathSegment = string | number;

/** `tasks[3].key` -> `["tasks", 3, "key"]`; `""` -> `[]`. */
export function parseJsonPath(path: string): PathSegment[] {
  const segments: PathSegment[] = [];
  for (const match of path.matchAll(/([^.[\]]+)|\[(\d+)\]/g)) {
    if (match[2] !== undefined) segments.push(Number(match[2]));
    else if (match[1] !== undefined) segments.push(match[1]);
  }
  return segments;
}
