// SPDX-License-Identifier: MIT
"use client";

import Editor, { loader } from "@monaco-editor/react";
import * as monaco from "monaco-editor/esm/vs/editor/edcore.main";
import "monaco-editor/esm/vs/basic-languages/yaml/yaml.contribution";
import { configureMonacoYaml, type MonacoYaml } from "monaco-yaml";
import { useEffect, useId, useRef, useState } from "react";
import type { CodeEditorProps } from "./CodeEditor";

// Local Monaco instead of the loader's default CDN (ADR-011: no third-party requests).
// Workers are bundled from relative entry modules: bare package specifiers in `new URL(...)`
// do not resolve to a bundled worker, so Monaco fell back to the main thread and YAML
// validation/hover/completion calls failed with "Missing requestHandler or method".
globalThis.MonacoEnvironment = {
  getWorker(_moduleId: string, label: string) {
    if (label === "yaml") {
      return new Worker(new URL("./monaco-workers/yaml.worker.ts", import.meta.url));
    }
    return new Worker(new URL("./monaco-workers/editor.worker.ts", import.meta.url));
  },
};
loader.config({ monaco });

const THEME = "flur";
const MARKER_OWNER = "flur";

/** One `monaco-yaml` configuration exists per page; every editor registers its schema in it. */
const schemas = new Map<string, Record<string, unknown>>();
let yamlHandle: MonacoYaml | undefined;

function syncSchemas() {
  const options = {
    validate: true,
    completion: true,
    hover: true,
    enableSchemaRequest: false,
    schemas: [...schemas].map(([path, schema]) => ({
      uri: `${path}.schema.json`,
      fileMatch: [path],
      schema,
    })),
  };
  if (yamlHandle) void yamlHandle.update(options);
  else yamlHandle = configureMonacoYaml(monaco, options);
}

function token(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

/** Builds the Monaco theme from the design tokens, so light, dark and any retheme follow. */
function applyTheme() {
  const bg = token("--color-surface-sunken");
  const text = token("--color-text");
  const muted = token("--color-text-muted");
  const border = token("--color-border");
  const accent = token("--color-accent");
  const accentSoft = token("--color-accent-soft");
  const dark =
    document.documentElement.getAttribute("data-theme") === "dark" ||
    (document.documentElement.getAttribute("data-theme") !== "light" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches);
  const strip = (value: string) => value.replace("#", "");
  monaco.editor.defineTheme(THEME, {
    base: dark ? "vs-dark" : "vs",
    inherit: true,
    rules: [
      { token: "", foreground: strip(text) },
      { token: "comment", foreground: strip(muted) },
      { token: "type", foreground: strip(accent) },
      { token: "string", foreground: strip(text) },
      { token: "number", foreground: strip(accent) },
      { token: "keyword", foreground: strip(accent) },
      { token: "operators", foreground: strip(muted) },
      { token: "delimiter", foreground: strip(muted) },
      { token: "tag", foreground: strip(text) },
    ],
    colors: {
      "editor.background": bg,
      "editor.foreground": text,
      "editorLineNumber.foreground": muted,
      "editorLineNumber.activeForeground": text,
      "editor.lineHighlightBackground": accentSoft,
      "editor.lineHighlightBorder": border,
      "editorCursor.foreground": accent,
      "editor.selectionBackground": accentSoft,
      "editorWidget.background": token("--color-surface"),
      "editorWidget.border": border,
    },
  });
  monaco.editor.setTheme(THEME);
}

export default function MonacoYamlEditor({
  value,
  onChange,
  label,
  schema,
  markers = [],
  readOnly = false,
}: Omit<CodeEditorProps, "className">) {
  const id = useId().replace(/:/g, "");
  const path = `flur://editor/${id}.yaml`;
  const editorRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    if (!schema) return;
    schemas.set(path, schema);
    syncSchemas();
    return () => {
      schemas.delete(path);
      syncSchemas();
    };
  }, [schema, path]);

  // Follow the theme: `data-theme` changes and the system preference.
  useEffect(() => {
    const observer = new MutationObserver(applyTheme);
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    query.addEventListener("change", applyTheme);
    return () => {
      observer.disconnect();
      query.removeEventListener("change", applyTheme);
    };
  }, []);

  useEffect(() => {
    const model = editorRef.current?.getModel();
    if (!ready || !model) return;
    monaco.editor.setModelMarkers(
      model,
      MARKER_OWNER,
      markers.map((marker) => ({
        severity: monaco.MarkerSeverity.Error,
        message: marker.message,
        startLineNumber: marker.line,
        startColumn: marker.column ?? 1,
        endLineNumber: marker.line,
        endColumn: model.getLineMaxColumn(Math.min(marker.line, model.getLineCount())),
      })),
    );
  }, [markers, ready]);

  return (
    <Editor
      language="yaml"
      path={path}
      value={value}
      theme={THEME}
      onChange={(next) => onChange(next ?? "")}
      beforeMount={() => applyTheme()}
      onMount={(editor) => {
        editorRef.current = editor;
        setReady(true);
      }}
      options={{
        ariaLabel: label,
        readOnly,
        minimap: { enabled: false },
        scrollBeyondLastLine: false,
        lineNumbersMinChars: 3,
        tabSize: 2,
        insertSpaces: true,
        fontFamily: token("--font-mono"),
        fontSize: 14,
        wordWrap: "on",
        automaticLayout: true,
        renderLineHighlight: "line",
        padding: { top: 8, bottom: 8 },
        fixedOverflowWidgets: true,
      }}
    />
  );
}
