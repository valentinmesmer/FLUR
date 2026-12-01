// SPDX-License-Identifier: MIT
"use client";

import dynamic from "next/dynamic";
import { cn } from "./cn";
import { Skeleton } from "./skeleton";

/** A problem to underline in the editor (1-based line and column). */
export interface CodeEditorMarker {
  line: number;
  column?: number;
  message: string;
}

export interface CodeEditorProps {
  value: string;
  onChange: (value: string) => void;
  /** Accessible name of the editor (there is no visible label). */
  label: string;
  /**
   * JSON Schema (draft-07) for validation, hover and completion of the YAML. Editors with
   * different schemas can be on one page.
   */
  schema?: Record<string, unknown>;
  /** Problems from outside the editor (e.g. server validation), shown as underlines. */
  markers?: readonly CodeEditorMarker[];
  readOnly?: boolean;
  /** Height of the editing area (default `h-80`); use height utilities. */
  className?: string;
}

// Monaco and its workers are large: load them only when an editor is shown.
const MonacoYamlEditor = dynamic(() => import("./CodeEditor.monaco"), {
  ssr: false,
  loading: () => <Skeleton className="size-full" />,
});

/**
 * Monaco-based YAML editor in the FLUR theme (colours read from the design tokens, mono
 * typeface, no minimap). Bundled locally; makes no third-party requests.
 */
export function CodeEditor({ className, ...props }: CodeEditorProps) {
  const size = cn("h-80", className);
  return (
    <div
      className={cn(
        "overflow-hidden rounded-sm border border-border-strong bg-surface-sunken",
        size,
      )}
    >
      <MonacoYamlEditor {...props} />
    </div>
  );
}
